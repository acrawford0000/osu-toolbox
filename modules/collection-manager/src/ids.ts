import type { IdMatch, Manager } from './desktop';

export const limit = 64 * 1024;
type Entry = { line: number; id: number; pin?: string };
export type Checked = Entry & { hash: string; matched: boolean; detail: string };

export type ImportList = {
  source: string;
  text: string;
  name: string;
  preview?: Checked[];
  page: number;
};

function parse(text: string): Entry[] {
  if (text.length > limit || new TextEncoder().encode(text).length > limit)
    throw Error('Choose a list up to 64 KiB.');
  const entries: Entry[] = [];
  for (const [i, raw] of text.split(/\r\n?|\n/).entries()) {
    const line = raw.trim();
    if (!line) continue;
    const pair = /^([1-9]\d{0,9})(?:(?:\s*,\s*|\s+)([a-f0-9]{32}))?$/i.exec(line);
    if (!pair || Number(pair[1]) > 0xffffffff)
      throw Error(
        'Line ' + (i + 1) + ' needs a positive difficulty ID and an optional 32-digit MD5.',
      );
    entries.push({ line: i + 1, id: Number(pair[1]), pin: pair[2]?.toLowerCase() });
    if (entries.length > 512) throw Error('Use up to 512 entries per list.');
  }
  if (!entries.length) throw Error('Enter at least one difficulty ID.');
  return entries;
}

// Read each distinct ID once per pass, then restore occurrences and their individual pins.
export async function checkList(
  api: Manager,
  source: string,
  text: string,
  advance: (progress: string) => boolean,
): Promise<Checked[]> {
  const entries = parse(text);
  const ids = Array.from(new Set(entries.map((e) => e.id)));
  const matches = new Map<number, IdMatch>();
  for (let offset = 0; offset < ids.length; offset += 32) {
    if (!advance(offset + ' / ' + ids.length + ' IDs'))
      throw Error('Check cancelled. The list is unchanged.');
    const batch = ids.slice(offset, offset + 32);
    const results = await api.checkIds(source, batch);
    if (results.length !== batch.length) throw Error('Incomplete ID check. Retry the list.');
    for (const [index, result] of results.entries()) {
      const matched = result.status === 'ready' || result.status === 'missingAudio';
      if (
        result.beatmapId !== batch[index] ||
        !(matched || result.status === 'missing' || result.status === 'ambiguous') ||
        (matched ? !/^[0-9a-f]{32}$/.test(result.revision) : result.revision !== '')
      )
        throw Error('Invalid ID check. Refresh the catalog and retry.');
      matches.set(result.beatmapId, result);
    }
  }
  return entries.map((entry) => {
    const map = matches.get(entry.id)!;
    const hash = entry.pin ?? map.revision;
    const matched = !!hash && map.revision === hash;
    const detail =
      map.status === 'ambiguous'
        ? 'Ambiguous ID'
        : map.status === 'missing'
          ? 'ID missing'
          : !matched
            ? 'Supplied revision unavailable'
            : (entry.pin ? 'Exact MD5 match' : 'Local ID match') +
              ' · ' +
              map.title +
              ' [' +
              map.difficulty +
              ']' +
              (map.status === 'missingAudio' ? ' · No audio' : '');
    return { ...entry, hash, matched, detail };
  });
}
