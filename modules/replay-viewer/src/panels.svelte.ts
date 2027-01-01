import { untrack } from 'svelte';
import { channelName, capacity, type Linked } from './linked.svelte';
import { message, type Player } from './player.svelte';
import { mixer, mix, type MixerAction, type MixerState } from './mixer';
import { lights, lanes } from './input-display';
import { sample } from './model';

export const titles = {
  windows: 'Linked windows',
  inspector: 'Event inspector',
  timeline: 'Replay timeline',
};
export type Panel = keyof typeof titles;
export const panels = Object.keys(titles) as Panel[];
export const speeds = ['0.1', '0.25', '0.5', '0.75', '1', '1.25', '1.5', '1.75', '2'].map(
  (value) => ({ value, label: Number(value).toFixed(2) + '×' }),
);
export function eventData(p: Player) {
  const a = p.analysis;
  return {
    markers: p.markers,
    auto: !!p.replay?.auto,
    available: a?.available,
    ur: a?.ur,
    estimated: a?.misses.length ?? 0,
    misses: p.replay?.misses ?? 0,
    objects: p.replay?.auto ? (p.map?.objects.map(({ kind, time }) => ({ kind, time })) ?? []) : [],
    hits: a?.findings.map(({ time, label, error, miss }) => ({ time, label, error, miss })) ?? [],
  };
}
export type EventData = ReturnType<typeof eventData>;
export function inputRows(p: Player) {
  if (!p.replay || !p.map) return [];
  if (p.layout !== 'compare') {
    return p.showInputHistory
      ? lanes(p.replay, p.map, p.time, p.inputs.order, 'A', p.colors[0], false, p.inputs.taiko)
      : [];
  }
  const b = p.visibleSecond,
    separate = !!b && b.mode !== p.replay.mode;
  return [
    ...lanes(p.replay, p.map, p.time, p.inputs.order, 'A', p.colors[0], separate, p.inputs.taiko),
    ...(b
      ? lanes(
          b,
          p.secondMap ?? p.map,
          p.secondTime,
          p.inputs.order,
          p.secondId,
          p.colors[1],
          separate,
          p.inputs.taiko,
        )
      : []),
  ];
}
function inputs(p: Player) {
  return [p.replay, p.visibleSecond].flatMap((r, i) => {
    const map = i ? (p.secondMap ?? p.map) : p.map,
      time = i ? p.secondTime : p.time;
    if (!map || !r) return [];
    const f = sample(r, time);
    const hud = p.hudFor(r, time);
    return [
      {
        player: r.player,
        letter: i ? p.secondId : 'A',
        auto: r.auto,
        time,
        playback: hud.playback,
        recordedFinal: hud.recordedFinal,
        simulatedFinal: hud.simulatedFinal,
        pp: hud.pp,
        status: hud.status,
        ur: hud.ur,
        hp: f ? hud.hp : undefined,
        x: f && (r.mode === 0 || r.mode === 2) ? Math.round(f[1]) : undefined,
        y: f && r.mode === 0 ? Math.round(f[2]) : undefined,
        catch: r.mode === 2,
        paired: r.mode === 1 && p.inputs.layout === 'drums',
        items: lights(r, map, time, i ? (p.secondSkin ?? p.skin) : p.skin, p.inputs),
      },
    ];
  });
}
function transport(p: Player, active: number) {
  return {
    time: p.time,
    active,
    playing: p.playing,
    auto: !!p.replay?.auto,
    duration: p.end,
    volume: p.volume,
    rate: p.rate,
    loop: p.loop,
    a: p.a,
    b: p.b,
    compact: p.compactTimeline,
    rows: inputRows(p),
  };
}
function rail(p: Player, markers: Player['markers']) {
  return {
    markers,
    summary:
      markers === p.markers
        ? p.summary
        : markers.filter((m) => m.kind === 'miss').length + ' visible estimated misses',
    waveform: p.showWave,
    density: p.showWave && p.waveform ? p.waveform : p.density,
  };
}
export type PanelMessage = { type: 'panel'; panel: Panel } & (
  | { mix: MixerState; error?: string }
  | { rail: ReturnType<typeof rail> }
  | { transport: ReturnType<typeof transport> }
  | { events: EventData }
  | { time: number; selected: number; compare: boolean; inputs: ReturnType<typeof inputs> }
);
export type Cmd =
  | { type: 'dock' | 'manage' | 'toggle' | 'setA' | 'setB' | 'loop' | 'clear' }
  | { type: 'seek' | 'step' | 'move' | 'jump' | 'volume' | 'section'; value: number }
  | { type: 'compact' | 'scrub'; value: boolean }
  | { type: 'rate'; value: string }
  | { type: 'mix'; action: MixerAction };
type Port = {
  id: string;
  token: string;
  channel: BroadcastChannel;
  session?: string;
  seen: number;
  hidden?: boolean;
  scrubbing?: boolean;
};

// Only the owner can issue native commands. Panel windows receive presentation
// data and return bounded transport actions. They never receive replay frames.
export class Panels {
  private ports = $state.raw<Partial<Record<Panel, Port>>>({});
  private busy = $state(false);
  private error = $state('');
  readonly open = $derived(panels.filter((k) => this.ports[k]?.session));
  private mixer = $derived.by(() => mixer(this.links, this.busy));
  constructor(readonly links: Linked) {
    const p = links.p;
    $effect(() => {
      const port = this.ready('windows');
      if (port)
        this.post(port, { type: 'panel', panel: 'windows', mix: this.mixer, error: this.error });
    });
    $effect(() => {
      const port = this.ready('timeline');
      if (port)
        this.post(port, {
          type: 'panel',
          panel: 'timeline',
          rail: rail(p, links.session.timeline),
        });
    });
    $effect(() => {
      const port = this.ready('inspector');
      if (port) this.post(port, { type: 'panel', panel: 'inspector', events: eventData(p) });
    });
    $effect(() => {
      const i = this.ready('inspector'),
        t = this.ready('timeline');
      if (!i && !t) return;
      // Sample live indicators at most 30 times per second. A pending update
      // reads the latest playhead, including a final pause or scrub.
      let timer: number | undefined;
      const render = () => {
        timer = undefined;
        if (i)
          this.post(i, {
            type: 'panel',
            panel: 'inspector',
            time: p.time,
            selected: p.active,
            inputs: inputs(p),
            compare: p.layout === 'compare',
          });
        if (t)
          this.post(t, {
            type: 'panel',
            panel: 'timeline',
            transport: transport(p, links.session.timelineIndex),
          });
      };
      const stop = $effect.root(() => {
        $effect(() => {
          void [
            p.replay,
            p.secondary,
            p.time,
            p.active,
            p.rate,
            p.volume,
            p.playing,
            p.a,
            p.b,
            p.loop,
            p.layout,
            p.hideSecond,
            p.compactTimeline,
            p.showInputHistory,
            links.session.timelineIndex,
            p.hudRevision,
            p.skin,
            p.inputs.order,
            p.inputs.layout,
            p.inputs.taiko,
            p.inputs.mania,
            p.secondOffset,
            p.colors[0],
            p.colors[1],
          ];
          if (timer === undefined) timer = window.setTimeout(render, 33);
        });
      });
      return () => {
        clearTimeout(timer);
        stop();
      };
    });
    $effect(() => {
      if (!Object.keys(this.ports).length) return;
      const sweep = setInterval(() => {
        for (const k of panels) {
          const port = this.ports[k];
          if (port && Date.now() - port.seen > (port.hidden ? 125000 : 18000)) this.dock(k);
        }
      }, 3000);
      return () => clearInterval(sweep);
    });
    $effect(() => {
      if (!p.replay || p.page !== 'viewer') untrack(() => this.close());
    });
  }
  private ready(k: Panel) {
    const port = this.ports[k];
    return port?.session && !port.hidden ? port : undefined;
  }
  private post(port: Port, msg: PanelMessage) {
    port.channel.postMessage(msg);
  }
  close() {
    for (const k of panels) this.dock(k);
  }
  dock(k: Panel) {
    const port = this.ports[k];
    if (!port) return;
    const next = { ...this.ports };
    delete next[k];
    this.ports = next;
    capacity.used--;
    if (port.scrubbing) this.links.p.scrub(false);
    port.channel.postMessage({ type: 'stop' });
    port.channel.close();
    void this.links.viewer.closePopout?.(port.id, port.token).catch(() => {});
  }
  async detach(k: Panel) {
    const { p, viewer } = this.links;
    if (!viewer.popout || this.ports[k]) return;
    if (this.links.full) {
      p.problem = 'Close a preview first. Toolbox supports up to ten popouts.';
      return;
    }
    const token = crypto.randomUUID(),
      id = String(10 - panels.indexOf(k));
    const channel = new BroadcastChannel(channelName(id + '-' + token));
    const port: Port = { id, token, channel, seen: Date.now() };
    capacity.used++;
    this.ports = { ...this.ports, [k]: port };
    channel.onmessage = ({ data }) => {
      if (!data || this.ports[k] !== port || typeof data.session !== 'string') return;
      if (data.type === 'hello') {
        port.session = data.session;
        port.hidden = false;
        this.ports = { ...this.ports };
      }
      if (port.session !== data.session) return;
      port.seen = Date.now();
      if (data.type === 'bye') this.dock(k);
      if (data.type === 'hidden' || data.type === 'resume') {
        port.hidden = data.type === 'hidden';
        this.ports = { ...this.ports };
      }
      if (data.type === 'control' && data.command) this.act(k, port, data.command);
    };
    try {
      await viewer.popout(id, token);
    } catch (e) {
      if (this.ports[k] === port) {
        this.dock(k);
        p.problem = message(e);
      }
    }
  }
  private act(k: Panel, port: Port, a: Cmd) {
    const p = this.links.p;
    if (!a || typeof a !== 'object') return;
    if (a.type === 'dock' || a.type === 'manage') {
      this.dock(k);
      if (a.type === 'manage') p.layout = 'compare';
      return;
    }
    if (k === 'windows') {
      if (a.type === 'mix' && a.action && typeof a.action === 'object') {
        this.error = '';
        const slow = a.action.type === 'open' || a.action.type === 'change';
        if (this.busy && slow) return;
        if (slow) this.busy = true;
        void mix(this.links, a.action)
          .catch((e) => (this.error = message(e)))
          .finally(() => {
            if (slow) this.busy = false;
          });
      }
      return;
    }
    if ('value' in a && typeof a.value === 'number' && !Number.isFinite(a.value)) return;
    switch (a.type) {
      case 'toggle':
        p.toggle();
        break;
      case 'seek':
        if (Number.isFinite(a.value)) p.seek(a.value);
        break;
      case 'section':
        if (Number.isFinite(a.value)) p.section(Math.min(p.end, Math.max(0, a.value)));
        break;
      case 'jump':
        if (Number.isInteger(a.value)) {
          if (k === 'timeline') this.links.session.jumpTimeline(a.value);
          else p.jump(a.value);
        }
        break;
      case 'scrub':
        if (typeof a.value === 'boolean') {
          port.scrubbing = a.value;
          p.scrub(a.value);
        }
        break;
      case 'move':
        if (Math.abs(a.value) === 1) {
          if (k === 'timeline') this.links.session.moveTimeline(a.value);
          else p.moveEvent(a.value);
        }
        break;
      case 'step':
        if (Math.abs(a.value) === 1) p.step(Math.sign(a.value));
        break;
      case 'volume':
        if (Number.isFinite(a.value)) p.volume = Math.min(1, Math.max(0, a.value));
        break;
      case 'compact':
        if (typeof a.value === 'boolean') p.compactTimeline = a.value;
        break;
      case 'rate':
        if (speeds.some((s) => s.value === a.value)) p.rate = a.value;
        break;
      case 'setA':
        p.a = p.time;
        p.loop = false;
        if (p.b !== undefined && p.b <= p.a) p.b = undefined;
        break;
      case 'setB':
        if (p.time > (p.a ?? 0)) {
          p.a ??= 0;
          p.b = p.time;
          p.loop = false;
        }
        break;
      case 'loop':
        p.toggleLoop();
        break;
      case 'clear':
        p.clearLoop();
        break;
    }
  }
}
