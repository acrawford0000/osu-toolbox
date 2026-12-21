import type { Player } from './player.svelte';
import { flagCode, identity, updateFlag } from './flags';
import { adjacentIssue } from './review';
import type { ComparisonView, Skin, Viewer, Beatmap, Replay, InstalledSkin } from './model';
import { builtins, parseSkin } from './skin';
import { profileTask } from '@osu-toolbox/ui';
import { message } from './player.svelte';
import { untrack } from 'svelte';
type Visual = Omit<Skin, 'images' | 'sounds' | 'animations'> & {
  images: Record<string, string>;
  animations: Record<string, string[]>;
};
type Attempt = 'follow' | 'a' | 'b';
type Choice = { label: string; value: string; detail?: string };
export type Payload =
  | { type: 'roster'; attempt: Attempt; attempts: Choice[] }
  | { type: 'choices'; choices: Choice[] }
  | { type: 'selection'; source: string; busy: boolean; problem?: string }
  | { type: 'skin'; skin: Visual }
  | {
      type: 'map';
      map: Beatmap;
      secondMap?: Beatmap | null;
      replay: Replay;
      second: Replay | null;
      background: string;
      issues: import('./review').ReplayIssue[];
    }
  | {
      type: 'tick';
      chartOffset: number;
      secondOffset: number;
      flag: string;
      secondFlag: string;
      scene?: string;
      comparisonView: ComparisonView;
      division: number;
      grade?: string;
      mods: string;
      time: number;
      at: number;
      rate: number;
      end: number;
      ratio: number;
      quality: number;
      colors: [string, string];
      cursorSize: number;
      trails: boolean;
      showHidden: boolean;
      showFlashlight: boolean;
      dim?: number;
      gain: number;
    }
  | { type: 'stop' };
type Action = {
  session: string;
  text?: string;
  type:
    | 'choose'
    | 'attempt'
    | 'stage'
    | 'grade'
    | 'mods'
    | 'sample'
    | 'hello'
    | 'hidden'
    | 'resume'
    | 'bye'
    | 'toggle'
    | 'step'
    | 'event'
    | 'alive'
    | 'volume'
    | 'seek';
  sample?: string;
  value?: number;
};
function visual(skin: Skin, prior?: Skin): Visual {
  const { images, animations, sounds: _, ...rest } = skin;
  const keys = new Map(Object.entries(images).map(([name, img]) => [img, name]));
  return {
    ...rest,
    images: Object.fromEntries(
      Object.entries(images).map(([k, v]) => [k, prior?.images[k] === v ? '' : v.src]),
    ),
    animations: Object.fromEntries(
      Object.entries(animations ?? {}).map(([k, frames]) => [
        k,
        frames.map((img) => keys.get(img) ?? ''),
      ]),
    ),
  };
}
export const channelName = (id: string) => 'osu-toolbox.preview.' + id;

type Slot = {
  token: string;
  busy?: boolean;
  session?: string;
  request?: number;
  hidden?: boolean;
  id: string;
  skin?: Skin;
  source: string;
  gain: number;
  channel: BroadcastChannel;
  alive: number;
  ready: boolean;
  attempt: Attempt;
  sentAttempt?: Attempt;
  sentRoster?: Choice[];
  sentMap?: Beatmap;
  sentReplay?: Replay;
  sentSecond?: Replay | null;
  sentSkin?: Skin;
  sentBackground?: string;
  offset?: number;
  last?: number;
  time?: number;
  rate?: number;
};
// Studio and Viewer live in the same host. Only capacity is shared.
export const capacity = $state({ used: 0 });
const maximumPreviews = 10;
export class Linked {
  full = $derived(capacity.used >= maximumPreviews);
  slots = $state.raw<Slot[]>([]);
  destination = $state('main');
  target = $state('follow');
  attempts = $derived.by<Choice[]>(() => {
    const { replay, secondary } = this.p;
    return replay && secondary
      ? [
          { value: 'follow', label: 'Follow viewer' },
          { value: 'a', label: 'A · ' + replay.player },
          { value: 'b', label: 'B · ' + secondary.player },
        ]
      : [];
  });
  main = $state(1);
  other = $state(1);
  windowsOnly = $state(false);
  comparing = $state(false);
  listenTo = $state('current');
  get source() {
    if (this.windowsOnly && this.slots.length) return 'mute';
    return this.comparing && this.p.reference ? this.listenTo : 'current';
  }
  ratio = $state(16 / 9);
  scene = $state<string>();
  grade = $state<string>();
  mods = $state('');
  onStage?: (scene: string) => void;
  onGrade?: (grade: string) => void;
  installed = $state.raw<InstalledSkin[]>([]);
  choices = $derived.by(() => [
    { label: 'Follow current skin', value: 'main' },
    ...(this.p.reference ? [{ label: 'Comparison skin', value: 'reference' }] : []),
    ...builtins.map((s, i) => ({ label: s.name, value: 'builtin:' + i })),
    ...this.installed.map((s) => ({
      label: s.name + ' · osu!' + s.source,
      value: s.id,
      detail: s.author || undefined,
    })),
  ]);
  private loading = new Map<string, Promise<Skin>>();
  private timer?: number;
  constructor(
    readonly p: Player,
    readonly viewer: Viewer,
  ) {
    $effect(() => {
      const players = [p.replay, p.secondary];
      untrack(() => {
        for (const replay of players) {
          if (replay) void updateFlag(viewer, identity(replay), 'read').catch(() => {});
        }
      });
    });
    $effect(() => {
      const choices = this.choices;
      untrack(() => {
        for (const slot of this.slots)
          if (slot.ready) slot.channel.postMessage({ type: 'choices', choices });
      });
    });
    $effect(() => {
      const base = p.skin,
        reference = p.reference;
      const mix: NonNullable<Player['mix']> = [
        {
          bus: 'main',
          skin: base,
          gain:
            this.source === 'comparison' || this.source === 'mute'
              ? 0
              : this.comparing || this.slots.length
                ? this.main
                : 1,
        },
      ];
      if (reference && this.comparing)
        mix.push({
          bus: 'compare',
          skin: reference,
          gain: this.source === 'comparison' || this.source === 'both' ? this.other : 0,
        });
      for (const slot of this.slots)
        mix.push({
          bus: slot.id,
          second: slot.attempt === 'b' && !!p.secondary,
          skin:
            slot.source === 'reference' ? (reference ?? slot.skin ?? base) : (slot.skin ?? base),
          gain: slot.gain,
        });
      p.mix = mix;
      p.audio.updateMix(mix, p.effects);
    });
    $effect(() => {
      const values = [
        p.map,
        p.secondMap,
        p.secondOffset,
        p.reference,
        p.replay,
        flagCode(p.replay),
        flagCode(p.secondary),
        p.time,
        p.speed,
        p.playing,
        p.secondary,
        p.layout,
        p.comparisonView,
        p.division,
        p.hideSecond,
        p.skin,
        p.background,
        p.dim,
        p.quality,
        p.trails,
        p.showHidden,
        p.showFlashlight,
        p.cursorSize,
        p.colors[0],
        p.colors[1],
        this.ratio,
        this.scene,
        this.grade,
        this.mods,
        this.slots,
      ];
      if (values[0] && this.slots.length) untrack(() => this.sync());
    });
    $effect(() => () => {
      for (const slot of this.slots) this.close(slot.id);
    });
  }
  private sync(force = false) {
    const p = this.p,
      now = performance.timeOrigin + performance.now();
    if (!p.map || !p.replay) return;
    for (const slot of this.slots) {
      if (!slot.ready || slot.hidden) continue;
      const send = (data: Payload) => slot.channel.postMessage(data);
      if (!p.secondary) slot.attempt = 'follow';
      if (slot.sentRoster !== this.attempts || slot.sentAttempt !== slot.attempt) {
        send({ type: 'roster', attempt: slot.attempt, attempts: this.attempts });
        slot.sentRoster = this.attempts;
        slot.sentAttempt = slot.attempt;
      }
      const soloB = slot.attempt === 'b' && !!p.secondary;
      const replay = soloB ? p.secondary! : p.replay;
      const second = slot.attempt === 'follow' ? p.visibleSecond : null;
      const map = soloB && p.secondMap ? p.secondMap : p.map;
      const changed =
        slot.sentReplay !== replay ||
        slot.sentMap !== map ||
        slot.sentSecond !== second ||
        slot.sentBackground !== p.background;
      if (changed) {
        send({
          type: 'map',
          map,
          secondMap: second ? p.secondMap : null,
          replay,
          second,
          background: p.background,
          issues: this.scene ? [] : soloB ? p.chartMarkers : p.markers,
        });
        slot.sentReplay = replay;
        slot.sentMap = map;
        slot.sentSecond = second;

        slot.sentBackground = p.background;
      }
      const skin =
        slot.source === 'reference' ? (p.reference ?? slot.skin ?? p.skin) : (slot.skin ?? p.skin);
      if (slot.sentSkin !== skin) {
        send({ type: 'skin', skin: visual(skin, slot.sentSkin) });
        slot.sentSkin = skin;
      }
      const rate = p.playing ? p.speed : 0;
      if (
        !force &&
        !changed &&
        slot.offset === p.secondOffset &&
        rate &&
        slot.rate === rate &&
        slot.last &&
        now - slot.last < 80 &&
        Math.abs((slot.time ?? 0) + rate * (now - slot.last) - p.time) < 20
      )
        continue;
      slot.offset = p.secondOffset;
      slot.last = now;
      slot.time = p.time;
      slot.rate = rate;
      send({
        type: 'tick',
        chartOffset: soloB ? p.secondOffset : 0,
        secondOffset: second ? p.secondOffset : 0,
        flag: flagCode(replay),
        secondFlag: flagCode(second),
        scene: this.scene,
        grade: this.grade,
        mods: this.mods,
        time: p.time,
        at: now,
        rate,
        end: p.end,
        ratio: this.ratio,
        quality: p.quality,
        comparisonView: p.comparisonView,
        division: p.division,
        colors: soloB ? [p.colors[1], p.colors[0]] : [p.colors[0], p.colors[1]],
        cursorSize: p.cursorSize,
        trails: p.trails,
        showHidden: p.showHidden,
        showFlashlight: p.showFlashlight,
        dim: this.scene ? undefined : p.dim,
        gain: slot.gain,
      });
    }
  }
  selectAttempt(id: string, value: string) {
    const slot = this.slots.find((s) => s.id === id);
    if (!slot || !this.p.secondary || (value !== 'a' && value !== 'b' && value !== 'follow'))
      return;
    slot.attempt = value;
    this.slots = [...this.slots];
    this.p.audio.stopHits();
    this.sync(true);
  }
  volume(id: string, value: number) {
    const slot = this.slots.find((x) => x.id === id);
    if (slot) {
      slot.gain = Math.min(1, Math.max(0, value));
      this.slots = [...this.slots];
      this.sync(true);
    }
  }
  close(id: string) {
    const slot = this.slots.find((x) => x.id === id);
    if (!slot) return;
    slot.channel.postMessage({ type: 'stop' });
    slot.channel.close();
    void Promise.resolve(this.viewer.closePopout?.(id, slot.token)).catch(() => {
      this.p.problem = 'Close the disconnected preview window manually.';
    });
    this.slots = this.slots.filter((x) => x !== slot);
    capacity.used--;
    if (!this.slots.length) {
      this.windowsOnly = false;
      clearInterval(this.timer);
      this.timer = undefined;
    }
  }
  async open(source: string) {
    if (this.full) throw Error('Close a preview first. Toolbox supports up to ten popouts.');
    if (!this.viewer.popout) throw Error('This host cannot open preview windows.');
    // Numbers are for display only. The channel and native label include a
    // random token, so a late close cannot affect another session's window.
    const used = new Set(this.slots.map((x) => x.id));
    let number = 1;
    while (used.has(String(number))) number++;
    const id = String(number);
    const token = crypto.randomUUID();
    const slot: Slot = {
      id,
      token,
      attempt:
        this.p.secondary && (this.target === 'a' || this.target === 'b') ? this.target : 'follow',
      source,
      channel: new BroadcastChannel(channelName(id + '-' + token)),
      alive: Date.now(),
      gain: 0,
      ready: false,
    };
    capacity.used++;
    this.slots = [...this.slots, slot];
    slot.channel.onmessage = ({ data }: MessageEvent<Action>) => {
      if (!this.slots.includes(slot) || !data.session) return;
      if (data.type === 'hello') slot.session = data.session;
      if (slot.session !== data.session) return;
      slot.alive = Date.now();
      switch (data.type) {
        case 'hello':
          slot.hidden = false;
          slot.ready = true;
          slot.channel.postMessage({ type: 'choices', choices: this.choices });
          this.selection(slot);
          slot.sentRoster = undefined;
          slot.sentMap = undefined;
          slot.sentSkin = undefined;
          this.sync(true);
          break;
        case 'hidden':
          slot.hidden = true;
          break;
        case 'resume':
          slot.hidden = false;
          this.sync(true);
          break;
        case 'bye':
          this.close(id);
          break;
        case 'sample': {
          if (
            slot.gain &&
            typeof data.sample === 'string' &&
            /^[a-z0-9-]{1,80}$/i.test(data.sample)
          ) {
            const skin =
              slot.source === 'reference'
                ? (this.p.reference ?? slot.skin ?? this.p.skin)
                : (slot.skin ?? this.p.skin);
            this.p.audio.menu(slot.id, skin.sounds[data.sample]);
          }
          break;
        }
        case 'attempt':
          if (typeof data.text === 'string') this.selectAttempt(id, data.text);
          break;
        case 'choose':
          if (typeof data.text === 'string' && this.choices.some((c) => c.value === data.text)) {
            void this.change(slot.id, data.text).catch(() => {}); // change reports failures to the originating window.
          } else this.selection(slot, 'That skin is no longer available.');
          break;
        case 'stage':
          if (typeof data.text === 'string') this.onStage?.(data.text);
          break;
        case 'grade':
          if (typeof data.text === 'string') this.onGrade?.(data.text);
          break;
        case 'mods':
          if (typeof data.text === 'string' && /^[a-z0-9,-]{0,320}$/.test(data.text))
            this.mods = data.text;
          break;
        case 'toggle':
          this.p.toggle();
          break;
        case 'step':
          if (data.value === 1 || data.value === -1) this.p.step(data.value, slot.attempt);
          break;
        case 'event':
          if (data.value !== 1 && data.value !== -1) break;
          if (slot.attempt === 'b' && this.p.secondary) {
            const event = adjacentIssue(this.p.secondMarkers, this.p.time, data.value);
            if (event) this.p.seek(event.time);
          } else this.p.moveEvent(data.value);
          break;
        case 'seek':
          if (Number.isFinite(data.value)) this.p.seek(data.value!);
          break;
        case 'volume':
          if (Number.isFinite(data.value)) this.volume(id, data.value!);
          break;
      }
    };
    try {
      await this.viewer.popout(id, token);
      if (!this.slots.includes(slot)) return;
      if (!this.timer)
        this.timer = window.setInterval(() => {
          for (const x of this.slots)
            if (!x.hidden && Date.now() - x.alive > (x.ready ? 120000 : 15000)) {
              if (!x.ready) this.p.problem = 'The preview window could not connect.';
              this.close(x.id);
            }
        }, 3000);
      await this.change(id, source);
    } catch (error) {
      if (this.slots.includes(slot)) this.close(id);
      throw error;
    }
  }
  private selection(slot: Slot, problem?: string) {
    if (slot.ready && this.slots.includes(slot))
      slot.channel.postMessage({
        type: 'selection',
        source: slot.source,
        busy: !!slot.busy,
        problem,
      });
  }
  private async resolveSkin(source: string) {
    if (source === 'main') return undefined;
    if (source === 'reference' && this.p.reference) return this.p.reference;
    if (source.startsWith('builtin:')) {
      const skin = builtins[Number(source.slice(8))];
      if (skin) return { ...skin, client: 'stable' as const };
    }
    // Only resolve installation IDs from the host's current approved catalog.
    const installed = this.installed.find((s) => s.id === source);
    if (!installed) throw Error('That skin is no longer available.');
    const cached = this.slots.find((s) => s.source === source && s.skin)?.skin;
    if (cached) return cached;
    let task = this.loading.get(source);
    if (!task) {
      task = this.viewer
        .installedSkin(installed.id)
        .then((files) => profileTask('Skin decode', () => parseSkin(files, this.p.audio.audio)))
        .then((skin) => {
          skin.client = installed.source;
          return skin;
        })
        .finally(() => this.loading.delete(source));
      this.loading.set(source, task);
    }
    return task;
  }
  async change(id: string, source: string) {
    const slot = this.slots.find((x) => x.id === id);
    if (!slot) return;
    const request = (slot.request = (slot.request ?? 0) + 1);
    slot.busy = true;
    this.selection(slot);
    try {
      const skin = await this.resolveSkin(source);
      if (!this.slots.includes(slot) || request !== slot.request) return;
      slot.source = source;
      slot.skin = skin;
      this.slots = [...this.slots];
      this.sync(true);
      slot.busy = false;
      this.selection(slot);
    } catch (error) {
      if (!this.slots.includes(slot) || request !== slot.request) return;
      slot.busy = false;
      this.selection(slot, message(error));
      throw error;
    }
  }
}
