import { monitorFrames, sampleView, type ViewSample } from './meters';

export const metrics = {
  fps: 'Frame callbacks per second',
  pacing: 'Frame interval · p95',
  draws: 'Canvas draws per second',
  paint: 'Draw time · p95',
  pixels: 'Largest canvas resolution',
  surfaces: 'Canvas and skin estimates',
  host: 'Host resident memory',
  cpu: 'Host CPU · one core = 100%',
  group: 'App private commit · Windows',
  windows: 'Active preview windows',
} as const;
type Metric = keyof typeof metrics;
export type DisplayPreferences = {
  enabled: boolean;
  metrics: Metric[];
  corner: string;
  size: number;
  interval: number;
  color: string | null;
  seconds: number;
};

export const compactMetrics: Metric[] = ['fps', 'pacing', 'draws'];
export const detailedMetrics = Object.keys(metrics) as Metric[];
const defaults: DisplayPreferences = {
  enabled: false,
  metrics: compactMetrics,
  corner: 'br',
  size: 13,
  interval: 1000,
  color: null,
  seconds: 30,
};
export type HostSample = {
  hostBytes: number;
  hostCpu: number | null;
  groupBytes: number | null;
  runtimeProcesses: number;
};
type Adapter = {
  load: () => Promise<DisplayPreferences | null>;
  save: (settings: DisplayPreferences) => Promise<void>;
  sample: (includeGroup: boolean) => Promise<HostSample>;
};

const key = 'osu-toolbox.performance.v1';
function valid(v: DisplayPreferences | null): v is DisplayPreferences {
  return (
    !!v &&
    typeof v.enabled === 'boolean' &&
    Array.isArray(v.metrics) &&
    v.metrics.length > 0 &&
    v.metrics.length <= 10 &&
    v.metrics.every((m) => Object.hasOwn(metrics, m)) &&
    ['br', 'bl', 'tr', 'tl'].includes(v.corner) &&
    [11, 13, 16, 20].includes(v.size) &&
    [500, 1000, 2000].includes(v.interval) &&
    [10, 30, 60, 120].includes(v.seconds) &&
    (v.color === null || /^#[0-9a-f]{6}$/i.test(v.color))
  );
}
function stored() {
  try {
    const saved = JSON.parse(localStorage.getItem(key) ?? 'null');
    if (valid(saved)) return saved;
  } catch {
    /* restricted storage */
  }
  return defaults;
}

type Sample = { view: ViewSample; at: number; label: string };
type Point = { ms: number; views: Sample[]; host: HostSample | null };
type Message =
  | { type: 'hello' }
  | { type: 'settings'; settings: DisplayPreferences; until: number }
  | { type: 'sample'; id: string; data: Sample }
  | { type: 'gone'; id: string };

export function mib(bytes: number) {
  return (bytes / 1048576).toFixed(1) + ' MiB';
}

class Diagnostics {
  settings = $state.raw<DisplayPreferences>(defaults);
  current = $state.raw<ViewSample>();
  host = $state.raw<HostSample | null>(null);
  previews = $state(0);
  warning = $state('');
  remaining = $state(0);
  report = $state.raw<Point[]>([]);
  readonly child =
    typeof location === 'undefined' ? undefined : location.hash.match(/^#preview-(\d+)-/)?.[1];
  readonly label = this.child ? 'Preview ' + this.child : 'Main';
  #id = '';
  #peers = new Map<string, Sample>();
  #adapter?: Adapter;
  #channel?: BroadcastChannel;
  #clock?: number;
  #end?: number;
  #until = 0;
  #started = 0;
  #latest = 0;
  #nativeAt = -Infinity;
  #pending = false;
  #version = 0;
  #writes = Promise.resolve();
  #log: Point[] = [];

  start() {
    this.#id = crypto.randomUUID();
    this.settings = stored();
    if ('BroadcastChannel' in window) {
      this.#channel = new BroadcastChannel(key);
      this.#channel.onmessage = ({ data }: MessageEvent<Message>) => {
        if (this.child) {
          if (data.type === 'settings' && valid(data.settings)) {
            if (
              this.#until === data.until &&
              JSON.stringify(this.settings) === JSON.stringify(data.settings)
            )
              return;
            this.settings = data.settings;
            this.#until = data.until;
            this.#restart();
          }
        } else if (data.type === 'hello') this.#publish();
        else if (data.type === 'gone') {
          this.#peers.delete(data.id);
          this.previews = this.#peers.size;
        } else if (data.type === 'sample' && (this.settings.enabled || this.#until)) {
          this.#peers.set(data.id, data.data);
          this.previews = this.#peers.size;
        }
      };
    }
    if (this.child) this.#send({ type: 'hello' });
    const hide = () => this.#send({ type: 'gone', id: this.#id });
    const visible = () => {
      if (document.hidden) hide();
      else if (this.child) this.#send({ type: 'hello' });
      this.#restart();
    };
    document.addEventListener('visibilitychange', visible);
    window.addEventListener('pagehide', hide);
    this.#restart();
    return () => {
      hide();
      window.removeEventListener('pagehide', hide);
      document.removeEventListener('visibilitychange', visible);
      this.#channel?.close();
      clearInterval(this.#clock);
      clearTimeout(this.#end);
      monitorFrames(false, false, false);
    };
  }

  attach(adapter: Adapter) {
    this.#adapter = adapter;
    const refresh = async () => {
      const version = this.#version;
      await this.#writes;
      try {
        const value = await adapter.load();
        if (
          version === this.#version &&
          valid(value) &&
          JSON.stringify(value) !== JSON.stringify(this.settings)
        )
          this.#apply(value);
      } catch {
        /* retain this host's saved preference if shared storage is offline */
      }
    };
    void refresh();
    window.addEventListener('focus', refresh);
    return () => window.removeEventListener('focus', refresh);
  }

  #send(message: Message) {
    this.#channel?.postMessage(message);
  }
  #publish() {
    this.#send({ type: 'settings', settings: this.settings, until: this.#until });
  }
  #apply(settings: DisplayPreferences) {
    this.settings = settings;
    this.warning = '';
    try {
      localStorage.setItem(key, JSON.stringify(settings));
    } catch {
      this.warning = 'Preferences are available for this session.';
    }
    this.#publish();
    this.#restart();
  }
  change(patch: Partial<DisplayPreferences>) {
    const settings = { ...this.settings, ...patch };
    if (!valid(settings)) return;
    const version = ++this.#version;
    this.#apply(settings);
    this.#writes = this.#writes.then(async () => {
      if (this.#version !== version) return;
      try {
        await this.#adapter?.save(settings);
      } catch {
        this.warning = 'This window has the change. Shared preferences could not be saved.';
      }
    });
  }

  #native() {
    if (this.child || !this.#adapter || this.#pending || performance.now() - this.#nativeAt < 1950)
      return;
    if (!this.#until && !this.settings.metrics.some((m) => ['host', 'cpu', 'group'].includes(m)))
      return;
    this.#pending = true;
    this.#nativeAt = performance.now();
    void this.#adapter
      .sample(!!this.#until || this.settings.metrics.includes('group'))
      .then((sample) => {
        if (this.#until || this.settings.enabled) this.host = sample;
      })
      .catch(() => {
        this.host = null;
      })
      .finally(() => {
        this.#pending = false;
      });
  }
  #restart() {
    clearInterval(this.#clock);
    const config = this.settings;
    const capture = this.#until > Date.now();
    const active = config.enabled || capture;
    const cadence = capture || config.metrics.includes('fps') || config.metrics.includes('pacing');
    monitorFrames(active && !document.hidden, capture, cadence);
    this.current = undefined;
    if (!active) {
      this.#peers.clear();
      this.host = null;
      this.previews = 0;
      return;
    }
    this.#latest = performance.now();
    if (!document.hidden) this.#native();
    this.#clock = window.setInterval(() => this.#tick(), capture ? 1000 : config.interval);
  }
  #tick() {
    const now = performance.now(),
      at = Date.now();
    if (this.child && this.#until && this.#until <= at) {
      this.#until = 0;
      this.#restart();
      return;
    }
    if (!document.hidden && now - this.#latest >= 50) {
      this.current = sampleView(
        now - this.#latest,
        !!this.#until || this.settings.metrics.some((m) => m === 'pixels' || m === 'surfaces'),
      );
      if (this.child)
        this.#send({
          type: 'sample',
          id: this.#id,
          data: { view: this.current, at, label: this.label },
        });
    }
    this.#latest = now;
    if (this.child) return;
    for (const [id, peer] of this.#peers)
      if (at - peer.at > Math.max(3500, this.settings.interval * 3)) this.#peers.delete(id);
    this.previews = this.#peers.size;
    if (!document.hidden || this.previews) this.#native();
    if (this.#until) {
      this.remaining = Math.max(1, Math.ceil((this.#until - at) / 1000));
      const views =
        this.current && !document.hidden ? [{ view: this.current, at, label: this.label }] : [];
      for (const [id, peer] of this.#peers) {
        if (peer.at >= this.#started)
          views.push({ ...peer, label: peer.label + ' · ' + id.slice(0, 4) });
      }
      if (this.#log.length < 122)
        this.#log.push({ ms: at - this.#started, views, host: this.host });
    }
  }
  record() {
    if (this.child || this.#until) return;
    this.report = [];
    this.#log = [];
    this.#started = Date.now();
    this.remaining = this.settings.seconds;
    this.#until = this.#started + this.remaining * 1000;
    this.#end = window.setTimeout(() => this.stop(), this.remaining * 1000);
    this.#publish();
    this.#restart();
  }
  stop() {
    if (!this.#until || this.child) return;
    clearTimeout(this.#end);
    if (!this.#log.length || performance.now() - this.#latest >= 100) this.#tick();
    this.#until = 0;
    this.remaining = 0;
    this.report = this.#log;
    this.#log = [];
    this.#publish();
    this.#restart();
  }
}
export const diagnostics = new Diagnostics();
