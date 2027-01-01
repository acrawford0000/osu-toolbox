export type Client = 'stable' | 'lazer';
export type Estimate = { accuracy: number; pp: number };
export type Candidate = {
  id: number;
  set: number;
  mode: number;
  revision: string;
  title: string;
  titleReading?: string;
  titleRomanized?: string;
  artist: string;
  difficulty: string;
  tags: string[];
  origin: 'community' | 'estimated';
  clients: Client[];
  stars: number;
  maxCombo: number;
  estimates: (Estimate | null)[];
  support?: number;
  cover?: string;
};
export type Player = {
  name: string;
  plays: { id: number; stars: number | null; pp: number | null; mods: string[] }[];
};
export type Pool = {
  version: string;
  date: string;
  mode: number;
  players: number;
  maps: Candidate[];
};
export interface Recommender {
  player(username: string, mode: number): Promise<Player>;
  pool(mode: number, revisions: string[]): Promise<Candidate[]>;
  cancel(): Promise<void>;
  open(id: number, set: number, revision: string | null, client: string): Promise<void>;
  cover(id: string): Promise<ArrayBuffer>;
}
export const modes = ['osu!standard', 'osu!taiko', 'osu!catch', 'osu!mania'];
export const scenarios = [
  { label: '98% FC', accuracy: 98, misses: 0, mods: 'NM' },
  { label: '99% FC', accuracy: 99, misses: 0, mods: 'NM' },
  { label: '100% FC', accuracy: 100, misses: 0, mods: 'NM' },
  { label: '98% FC · HD', accuracy: 98, misses: 0, mods: 'HD' },
  { label: '98% · 1 miss', accuracy: 98, misses: 1, mods: 'NM' },
];
export const poolVersion = 'gemini-ba174151-stable-v1';
const integer = (v: unknown, max = 4294967295) =>
  typeof v === 'number' && Number.isInteger(v) && v > 0 && v <= max;
const text = (v: unknown) =>
  typeof v === 'string' && v.trim() && v.length <= 512 && !/\p{Cc}/u.test(v);
export async function readPool(file: File): Promise<Pool> {
  if (file.size > 2 << 20) throw new Error('Choose a pool smaller than 2 MiB.');
  const p = JSON.parse(await file.text());
  if (
    p?.version !== poolVersion ||
    !Number.isInteger(p.mode) ||
    !modes[p.mode] ||
    !integer(p.players) ||
    p.players < 3 ||
    !/^\d{4}-\d\d-\d\d$/.test(p.date) ||
    !Number.isFinite(Date.parse(p.date)) ||
    new Date(p.date).toISOString().slice(0, 10) !== p.date ||
    Date.parse(p.date) > Date.now() ||
    !Array.isArray(p.maps) ||
    !integer(p.maps.length, 256)
  )
    throw new Error('Invalid pool header, date or calculator version.');
  const seen = new Set<number>(),
    revisions = new Set<string>();
  const maps: Candidate[] = p.maps.map((m: Candidate) => {
    if (
      !m ||
      m.mode !== p.mode ||
      !integer(m.id) ||
      !integer(m.set) ||
      seen.has(m.id) ||
      !integer(m.support, p.players) ||
      (m.support ?? 0) < 3 ||
      typeof m.revision !== 'string' ||
      !/^[a-f0-9]{32}$/.test(m.revision) ||
      revisions.has(m.revision) ||
      ![m.title, m.artist, m.difficulty].every(text) ||
      !Number.isFinite(m.stars) ||
      m.stars <= 0 ||
      m.stars > 100 ||
      !integer(m.maxCombo, 1000000) ||
      !['community', 'estimated'].includes(m.origin) ||
      !Array.isArray(m.tags) ||
      m.tags.length > 64 ||
      !m.tags.every((t) => text(t) && t.length <= 128) ||
      !Array.isArray(m.estimates) ||
      m.estimates.length !== scenarios.length ||
      !m.estimates.some(Boolean) ||
      !m.estimates.every(
        (e, i) =>
          e === null ||
          (Number.isFinite(e?.pp) &&
            e.pp >= 0 &&
            e.pp <= 1000000 &&
            Number.isFinite(e?.accuracy) &&
            e.accuracy >= 0 &&
            e.accuracy <= 100 &&
            (i !== 2 || e.accuracy === 100) &&
            (i !== 4 || (m.maxCombo > 1 && e.accuracy < 100))),
      )
    )
      throw new Error('Check difficulty IDs, scenario values and duplicate revisions.');
    seen.add(m.id);
    revisions.add(m.revision);
    // Never accept an installation, artwork URL or launch target from a file.
    return {
      id: m.id,
      set: m.set,
      mode: m.mode,
      revision: m.revision,
      title: m.title,
      artist: m.artist,
      difficulty: m.difficulty,
      stars: m.stars,
      maxCombo: m.maxCombo,
      origin: m.origin,
      tags: m.tags,
      clients: [],
      support: m.support,
      estimates: m.estimates,
    };
  });
  return { version: p.version, date: p.date, mode: p.mode, players: p.players, maps };
}

export function combine(local: Candidate[], pool?: Pool) {
  const byHash = new Map(local.map((m) => [m.revision, m]));
  for (const m of pool?.maps ?? []) {
    const localMap = byHash.get(m.revision);
    if (!localMap) byHash.set(m.revision, m);
    else if (localMap.id === m.id && localMap.set === m.set && localMap.mode === m.mode)
      byHash.set(m.revision, { ...localMap, support: m.support });
    // Conflicting metadata cannot relabel a verified copy or supply support for it.
  }
  return [...byHash.values()];
}
export function pattern(m: Candidate) {
  return (
    m.tags
      .map((t) => {
        const name = t.replaceAll('/', ' / ');
        return name.slice(0, 1).toUpperCase() + name.slice(1);
      })
      .join(' · ') + (m.tags.length && m.origin === 'estimated' ? ' (est.)' : '') || 'Untagged'
  );
}
export const installed = (m: Candidate) => m.clients.join(' + ') || 'Not indexed';
export const combo = (m: Candidate, i: number) =>
  m.mode === 3
    ? 'N/A'
    : (i === 4 ? Math.floor(m.maxCombo * 0.8) : m.maxCombo) + ' / ' + m.maxCombo + '×';
export const pp = (m: Candidate, i: number) =>
  m.estimates[i] ? Math.round(m.estimates[i].pp) + ' pp' : 'Unavailable';
export const difficultyLink = (m: Candidate) => 'https://osu.ppy.sh/beatmaps/' + m.id;
export function rank(maps: Candidate[], player: Player | undefined, players: number) {
  const best = player?.plays.filter((p) => p.pp !== null && p.pp > 0) ?? [];
  const known = new Set(best.map((p) => p.id));
  const top = best.slice(0, 10);
  const target = top.length ? top.reduce((sum, p) => sum + (p.pp ?? 0), 0) / top.length : 0;
  const nm = top.filter((p) => p.mods.length === 0 || p.mods.join('') === 'NM');
  return maps
    .map((map) => {
      const low = Math.max(0, Math.round(map.stars * 10) / 10 - 0.3),
        high = low + 0.6;
      const matches = nm.filter(
        (p) => p.stars !== null && p.stars >= low && p.stars <= high,
      ).length;
      const value = map.estimates[0]?.pp;
      const proximity =
        target && value !== undefined
          ? 1 / (1 + Math.abs(value - target) / Math.max(1, target * 0.1))
          : 0;
      const support = (map.support ?? 0) / Math.max(1, players);
      const fit =
        proximity +
        (matches / Math.max(1, top.length)) * 0.3 +
        Math.min(0.5, Math.sqrt(support)) -
        (known.has(map.id) ? 1.5 : 0);
      const why = matches
        ? matches +
          ' of ' +
          player?.name +
          '’s top ' +
          top.length +
          ' plays were No Mod at ' +
          low.toFixed(2) +
          '–' +
          high.toFixed(2) +
          '★.'
        : target && value !== undefined
          ? 'At 98% NM, ' +
            Math.round(value) +
            ' pp compares with ' +
            Math.round(target) +
            ' pp across your top ' +
            top.length +
            ' plays on average.'
          : 'Browse the pool without a usable PP sample.';
      return {
        map,
        fit,
        reason:
          why +
          (known.has(map.id) ? ' Already in public bests.' : '') +
          (map.support
            ? ' ' +
              map.support +
              ' of ' +
              players +
              ' pool players have this difficulty in their bests.'
            : ''),
      };
    })
    .sort(
      (a, b) =>
        b.fit - a.fit || a.map.id - b.map.id || a.map.revision.localeCompare(b.map.revision),
    );
}
export type Picked = ReturnType<typeof rank>[number];
