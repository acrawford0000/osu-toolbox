import { groups, type MapCard } from './studio';

export type ResultMap = {
  beatmapId: number;
  status: 'ready' | 'missing' | 'ambiguous' | 'missingAudio';
  title: string;
  artist: string;
  difficulty: string;
  rulesetId: number;
  revision: string;
};
export type Source = { id: string; kind: 'stable' | 'lazer'; path: string; available: boolean };
export type Choice = { slot: string; card: MapCard };
export function slots(cards: MapCard[]): Choice[] {
  const taken = new Set(cards.map((c) => c.slot).filter(Boolean));
  return cards.map((card) => {
    let n = 1;
    while (taken.has(card.group + n)) n++;
    const slot = card.slot || card.group + n;
    taken.add(slot);
    return { slot, card };
  });
}
export function difficulty(text: string) {
  const value = text.trim();
  const ref =
    /^https:\/\/osu\.ppy\.sh\/(?:b\/|beatmaps\/|beatmapsets\/\d+#(osu|taiko|fruits|mania)\/)([1-9]\d{0,9})\/?(?:\?[^#\s]*)?$/i.exec(
      value,
    );
  const beatmapId = Number(ref?.[2] ?? (/^[1-9]\d{0,9}$/.test(value) ? value : 0));
  if (!beatmapId || beatmapId > 2147483647) return;
  return {
    beatmapId,
    rulesetId: ref?.[1]
      ? ['osu', 'taiko', 'fruits', 'mania'].indexOf(ref[1].toLowerCase())
      : undefined,
  };
}
export function sheet(text: string, existing: MapCard[], fallback: string) {
  const valid: Omit<MapCard, 'id'>[] = [];
  const errors: string[] = [];
  if (text.length > 64000) return { valid, errors: ['Paste up to 64,000 characters at once.'] };
  const used = new Set(slots(existing).map((s) => s.slot));
  let group = fallback;
  for (const [i, raw] of text.split(/\r?\n/).entries()) {
    const line = raw.trim();
    if (!line || /^(?:slot|mod|pick|group|pool)\b.*\b(?:map|link|id|beatmap|url)\b/i.test(line))
      continue;
    const prefix = /^(NM|HD|HR|DT|FM|TB)[ _-]*(\d{1,2})?(?=$|[\s:,;|])/i.exec(line);
    if (prefix) group = prefix[1]!.toUpperCase();
    if (prefix && !prefix[2] && prefix[0] === line) continue;
    const rest = line.slice(prefix?.[0].length ?? 0).trim();
    const links = rest.match(/https?:\/\/[^\s,;|"')]+/gi);
    const items = links ?? rest.split(/[\s,;|]+/).filter((v) => /^\d+$/.test(v));
    const map = items.length === 1 ? difficulty(items[0]!) : undefined;
    if (!map) {
      errors.push('Row ' + (i + 1) + ' · Provide one difficulty ID or difficulty link, not a set.');
      continue;
    }
    let n = Number(prefix?.[2] ?? 1);
    if (!prefix?.[2]) while (used.has(group + n)) n++;
    const slot = group + n;
    if (!n || used.has(slot)) {
      errors.push('Row ' + (i + 1) + ' · ' + slot + ' is invalid or already used.');
      continue;
    }
    if (used.size >= 32) {
      errors.push('Row ' + (i + 1) + ' · This round holds 32 slots.');
      break;
    }
    used.add(slot);
    const title = rest
      .replace(items[0]!, '')
      .replace(/^[\s,;:|]+|[\s,;:|]+$/g, '')
      .trim()
      .slice(0, 128);
    valid.push({
      ...map,
      slot,
      group,
      title: title || 'Beatmap #' + map.beatmapId,
      stats: '',
      state: 'Available',
    });
  }
  return { valid, errors };
}
export function append(cards: MapCard[], incoming: Omit<MapCard, 'id'>[]): MapCard[] {
  const pinned = slots(cards).map(({ slot, card }) => ({ ...card, slot }));
  return [...pinned, ...incoming.map((c) => ({ ...c, id: crypto.randomUUID() }))].sort(
    (a, b) => groups.indexOf(a.group) - groups.indexOf(b.group),
  );
}
export function readiness(c: MapCard, r?: ResultMap) {
  if (!c.beatmapId) return 'Needs ID';
  if (!r || r.beatmapId !== c.beatmapId) return 'Unchecked';
  if (r.status === 'missing') return 'Missing';
  if (r.status === 'ambiguous') return 'Multiple revisions';
  if (c.revision && c.revision !== r.revision) return 'Revision changed';
  return r.status === 'ready' ? 'Ready' : 'Missing audio';
}
export function savedMap(c: MapCard) {
  return {
    id: c.id,
    slot: c.slot,
    beatmapId: c.beatmapId,
    rulesetId: c.rulesetId,
    revision: c.revision,
    group: c.group,
    title: c.title,
    stats: c.stats,
    state: c.state,
  };
}
