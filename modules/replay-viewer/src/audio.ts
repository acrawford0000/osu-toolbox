import type { Beatmap, Replay, Skin } from './model.ts';
import { nearby, type Finding } from './review.ts';
import {
  bankName,
  before,
  drumClip,
  drumPresses,
  drumSampleKey,
  drumSampleNames,
  timingAt,
} from './drum.ts';

const voiceLimit = 24;

export class Soundtrack {
  private track?: HTMLAudioElement;
  private url?: string;
  private output?: AudioContext;
  private gain?: GainNode;
  private master = 1;
  private songSource?: MediaElementAudioSourceNode;
  private capture?: MediaStreamAudioDestinationNode;
  private sounds = new Map<AudioScheduledSourceNode, string>();
  private drumVoices = new Map<string, Set<AudioScheduledSourceNode>[]>();
  offset = 0;
  available = false;
  get audio() {
    if (!this.output) {
      this.output = new AudioContext();
      this.gain = this.output.createGain();
      this.gain.gain.value = this.master;
      this.gain.connect(this.output.destination);
    }
    return this.output;
  }
  record() {
    this.capture = this.audio.createMediaStreamDestination();
    this.gain?.connect(this.capture);
    return this.capture.stream.getAudioTracks()[0];
  }
  stopRecording() {
    if (this.capture) this.gain?.disconnect(this.capture);
    this.capture = undefined;
  }
  attach(bytes: ArrayBuffer, offset: number, onfail: () => void) {
    this.detach();
    this.offset = offset;
    this.url = URL.createObjectURL(new Blob([bytes]));
    this.track = new Audio(this.url);
    this.track.preload = 'auto';
    this.track.onerror = () => {
      this.available = false;
      onfail();
    };
    this.track.preservesPitch = true;
    this.songSource = this.audio.createMediaElementSource(this.track);
    this.songSource.connect(this.gain!);
    this.available = true;
  }
  volumes(master: number, music: number) {
    this.master = master;
    if (this.gain) this.gain.gain.value = master;
    if (this.track) this.track.volume = music;
  }
  async sync(time: number, rate: number, playing: boolean, force = false, shiftPitch = false) {
    const track = this.track;
    if (playing && this.audio.state === 'suspended') void this.audio.resume().catch(() => {});
    if (!track || !this.available) return;
    const desired = (time + this.offset) / 1000;
    if (!playing || desired < 0 || desired >= track.duration) {
      if (!track.paused) track.pause();
      return;
    }
    if (track.preservesPitch === shiftPitch) track.preservesPitch = !shiftPitch;
    if (track.playbackRate !== rate) track.playbackRate = rate;
    if (force || Math.abs(track.currentTime - desired) > 0.075) track.currentTime = desired;
    if (track.paused) await track.play();
  }
  private buses = new Map<string, GainNode>();
  private levels = new Map<string, number>();
  updateMix(mix: { bus: string; gain: number }[], effects: number) {
    this.levels = new Map(mix.map((item) => [item.bus, item.gain * effects]));
    for (const [id, node] of this.buses) node.gain.value = this.levels.get(id) ?? 0;
  }
  private bus(id: string) {
    let node = this.buses.get(id);
    if (!node) {
      node = this.audio.createGain();
      node.gain.value = this.levels.get(id) ?? 1;
      node.connect(this.gain!);
      this.buses.set(id, node);
    }
    return node;
  }
  menu(bus: string, buffer?: AudioBuffer) {
    if (!buffer || this.sounds.size >= voiceLimit) return;
    void this.audio.resume().catch(() => {});
    this.hit(bus, buffer, 1, 0);
  }
  previewSample(skin: Skin, mode: number, map: Beatmap) {
    const first = map.objects[0];
    const edge = first?.samples?.edges?.[0];
    const samples = edge?.node === 0 ? edge : first?.samples;
    const start = first?.kind === 'slider' ? first.time : (first?.end ?? 0);
    const bank = bankName(samples?.bank ?? timingAt(map, start + 5)?.bank);
    if (mode === 1) {
      const rim = !!((edge?.node === 0 ? edge.sound : (first?.sound ?? 0)) & 10);
      const name = drumSampleKey(skin, bank, rim ? 'hitclap' : 'hitnormal');
      return { name, clip: skin.sounds[name], frequency: rim ? 1140 : 150 };
    }
    const candidates = [bank + '-hitnormal', 'normal-hitnormal'];
    const name = candidates.find((key) => skin.sounds[key]) ?? candidates[0]!;
    return { name, clip: skin.sounds[name], frequency: 760 };
  }
  async previewHit(source: ReturnType<Soundtrack['previewSample']>) {
    await this.audio.resume();
    this.hit('main', source.clip, 1, source.frequency);
  }
  hits(
    hits: Finding[],
    from: number,
    to: number,
    skin: Skin,
    volume: number,
    replay: Replay,
    map: Beatmap,
    bus = 'main',
  ) {
    if (!volume || to - from > 160) return;
    if (replay.mode === 1) {
      const presses = drumPresses(replay);
      const first = before(presses, from);
      const end = Math.min(presses.length, first + voiceLimit);
      for (let i = first; i < end && presses[i]!.time <= to; i++) {
        const press = presses[i]!;
        let voices = this.drumVoices.get(bus);
        if (!voices) {
          voices = [new Set(), new Set()];
          this.drumVoices.set(bus, voices);
        }
        const group = voices[Number(press.rim)]!;
        if (press.strong) {
          for (const voice of group) {
            voice.stop();
            this.sounds.delete(voice);
          }
          group.clear();
        }
        const hit = hits[nearby(hits, press.time) - 1];
        const matched = hit?.time === press.time ? hit : undefined;
        const timing = timingAt(map, matched?.sampleTime ?? press.time);
        const bank = bankName(matched?.samples?.bank ?? timing?.bank);
        const clipVolume = volume * ((matched?.samples?.volume ?? timing?.volume ?? 100) / 100);
        for (const [layer, name] of drumSampleNames(press).entries()) {
          const clip = drumClip(skin, bank, name);
          this.hit(
            bus,
            clip,
            clipVolume,
            press.rim ? 1140 + 650 * layer : 150 + 105 * layer,
            press.strong ? 0 : press.right ? 0.2 : -0.2,
            group,
          );
        }
      }
      return;
    }
    let i = nearby(hits, from);
    for (; i < hits.length && hits[i]!.time <= to && this.sounds.size < voiceLimit; i++) {
      const { sound, time, sample, error, samples } = hits[i]!;
      // Select samples at object time even when the press is early or late.
      const timing = timingAt(map, hits[i]!.sampleTime ?? time - (error ?? 0));
      const bank = bankName(samples?.bank ?? timing?.bank);
      const level = volume * ((samples?.volume ?? timing?.volume ?? 100) / 100);
      if (sample === 'tick') {
        const tick = skin.sounds[bank + '-slidertick'] ?? skin.sounds['normal-slidertick'];
        this.hit(bus, tick, tick ? level : level * 0.4, 1420);
        continue;
      }
      const additions = ['whistle', 'finish', 'clap'].filter((_, bit) => sound & (2 << bit));
      const layers =
        (replay.mode === 3 || skin.legacy?.layeredSounds === false) &&
        additions.length &&
        !(sound & 1)
          ? additions
          : ['normal', ...additions];
      for (const layer of layers) {
        if (this.sounds.size >= voiceLimit) break;
        const name = '-hit' + layer;
        const source =
          layer !== 'normal' && samples?.additionBank ? bankName(samples.additionBank) : bank;
        const clip = skin.sounds[source + name] ?? skin.sounds['normal' + name];
        if (clip || layer === layers[0]) this.hit(bus, clip, level, sound & 10 ? 1160 : 760);
      }
    }
  }
  private hit(
    bus: string,
    clip: AudioBuffer | undefined,
    volume: number,
    frequency: number,
    balance = 0,
    group?: Set<AudioScheduledSourceNode>,
  ) {
    if (volume <= 0) return;
    if (group && this.sounds.size >= voiceLimit) {
      // Long drum samples can occupy every voice across the linked windows.
      // Reuse the oldest tail, keeping a preview from cutting off the main mix.
      for (const [source, owner] of this.sounds) {
        if (owner === 'main' && bus !== 'main' && this.levels.get(owner) !== 0) continue;
        source.stop();
        this.sounds.delete(source);
        break;
      }
    }
    if (this.sounds.size >= voiceLimit) return;
    const ctx = this.audio;
    const gain = ctx.createGain();
    const pan = balance ? ctx.createStereoPanner() : undefined;
    if (pan) {
      pan.pan.value = balance;
      gain.connect(pan);
      pan.connect(this.bus(bus));
    } else gain.connect(this.bus(bus));
    const src = clip ? ctx.createBufferSource() : ctx.createOscillator();
    if ('buffer' in src) {
      src.buffer = clip!;
      gain.gain.value = volume;
    } else {
      src.frequency.value = frequency;
      gain.gain.setValueAtTime(Math.max(0.002, volume * 0.5), ctx.currentTime);
      gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + 0.043);
    }
    src.connect(gain);
    this.sounds.set(src, bus);
    group?.add(src);
    src.onended = () => {
      this.sounds.delete(src);
      group?.delete(src);
      if (group)
        for (const [skin, groups] of this.drumVoices)
          if (groups.every((set) => set.size === 0)) this.drumVoices.delete(skin);
      src.disconnect();
      gain.disconnect();
      pan?.disconnect();
    };
    src.start();
    if (!clip) src.stop(ctx.currentTime + 0.05);
  }
  silence() {
    this.track?.pause();
    this.stopHits();
  }
  stopHits() {
    for (const src of this.sounds.keys()) src.stop();
    this.sounds.clear();
    this.drumVoices.clear();
  }
  detach() {
    this.silence();
    if (this.track) {
      this.track.onerror = null;
      this.track.removeAttribute('src');
      this.track.load();
    }
    this.songSource?.disconnect();
    this.songSource = undefined;
    this.track = undefined;
    if (this.url) URL.revokeObjectURL(this.url);
    this.url = undefined;
    this.available = false;
  }
  close() {
    this.detach();
    void this.output?.close();
  }
}
