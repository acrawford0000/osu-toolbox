import { api } from '@osu-toolbox/api-bridge';
import type { Desktop, Metric, Mode, Player, Projection } from './desktop';
import { examples, preview } from './preview';
import catalogue from './metrics.json';

export const modes = [
  { value: '0', label: 'osu!' },
  { value: '1', label: 'osu!taiko' },
  { value: '2', label: 'osu!catch' },
  { value: '3', label: 'osu!mania' },
];
export const metrics = catalogue as ((typeof catalogue)[number] & { key: Metric })[];
export const groups = Array.from(new Set(metrics.map((m) => m.group)), (label) => ({
  label,
  options: metrics.filter((m) => m.group === label).map((m) => ({ value: m.key, label: m.label })),
}));
export type Page = 'chart' | 'players' | 'settings';
function message(e: unknown) {
  return typeof e === 'string' ? e : 'Unable to load the player history. Please try again.';
}

export class Session {
  readonly desktop?: Desktop;
  tab = $state<Page>('players');
  players = $state.raw<Player[]>([]);
  metric = $state<Metric>('count_rank_ss');
  defaultMode = $state('0');
  sample = $state(false);
  pending = $state(0);
  error = $state('');
  apiStatus = $state('');
  range = $state<[number, number]>();
  data = $state.raw<Projection>([]);
  definition = $derived(metrics.find((m) => m.key === this.metric)!);
  total = $derived(this.players.reduce((n, p) => n + p.snapshots, 0));
  lines = $derived(
    this.players.map((p) => ({
      key: p.key,
      label: p.profile?.username ?? p.name,
      detail: modes[p.mode]!.label,
      visible: p.visible,
      points: this.data.find((s) => s.key === p.key)?.points ?? [],
    })),
  );
  private revision = 0;
  private statusId = 0;
  private poll?: ReturnType<typeof setTimeout>;
  private stopped = false;
  private started = false;
  constructor(desktop?: Desktop) {
    this.desktop = desktop;
  }
  start() {
    void this.status();
    if (!this.started) {
      this.started = true;
      void this.refresh();
    }
  }
  async status() {
    if (!api) return;
    const id = ++this.statusId;
    try {
      const state = await api.status();
      if (id === this.statusId)
        this.apiStatus = state.connected
          ? 'Connected to osu!'
          : state.enabled
            ? 'API configured'
            : 'API disconnected';
    } catch {
      if (id === this.statusId) this.apiStatus = 'API unavailable';
    }
  }
  dispose() {
    this.stopped = true;
    this.revision++;
    clearTimeout(this.poll);
  }
  async refresh() {
    const id = ++this.revision;
    const desktop = this.desktop;
    if (this.sample) {
      this.data = preview(this.players, this.metric);
      return;
    }
    if (!desktop || this.stopped) return;
    try {
      const roster = await desktop.players();
      if (id !== this.revision) return;
      this.players = roster;
      const lines = roster.some((p) => p.snapshots && p.visible)
        ? await desktop.comparison(this.metric)
        : [];
      if (id === this.revision) this.data = lines;
    } catch (e) {
      if (id === this.revision && !this.pending) this.error = message(e);
    }
  }
  private watch() {
    clearTimeout(this.poll);
    if (!this.pending || !this.desktop || this.stopped) return;
    this.poll = setTimeout(async () => {
      if (!this.pending || this.stopped) return;
      const id = this.revision;
      try {
        const people = await this.desktop!.players();
        if (this.pending && this.revision === id) this.players = people;
      } catch {
        /* The final refresh reports transport failure. */
      }
      this.watch();
    }, 200);
  }
  async run(action: (d: Desktop) => Promise<void>) {
    if (!this.desktop || this.sample || this.stopped) return;
    this.error = '';
    this.pending++;
    this.watch();
    try {
      await action(this.desktop);
    } catch (e) {
      this.error = message(e);
    } finally {
      this.pending--;
      if (!this.pending) clearTimeout(this.poll);
      await this.refresh();
      if (!this.pending) void this.status();
    }
  }
  chooseMetric = (key: string) => {
    this.metric = key as Metric;
    this.data = [];
    void this.refresh();
  };
  changeMode(p: Player, value: string) {
    const mode = Number(value) as Mode;
    if (this.sample) {
      this.players = this.players.map((a) => (a.key === p.key ? { ...a, mode } : a));
      void this.refresh();
    } else void this.run((d) => d.mode(p.key, mode));
  }
  toggle = (key: number) => {
    const p = this.players.find((v) => v.key === key);
    if (!p) return;
    this.players = this.players.map((v) => (v.key === key ? { ...v, visible: !v.visible } : v));
    if (!this.sample) void this.run((d) => d.visible(key, !p.visible));
  };
  remove(key: number) {
    if (this.sample) {
      this.players = this.players.filter((a) => a.key !== key);
      if (!this.players.length) this.exitSample();
      else void this.refresh();
    } else void this.run((d) => d.remove(key));
  }
  showSample() {
    if (this.pending || this.players.length) return;
    this.sample = true;
    this.error = '';
    this.range = undefined;
    this.players = examples();
    void this.refresh();
  }
  exitSample() {
    this.sample = false;
    this.range = undefined;
    this.players = [];
    this.data = [];
    void this.refresh();
  }
}
