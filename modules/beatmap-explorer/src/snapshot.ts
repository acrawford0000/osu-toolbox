import { tagLabel } from '@osu-toolbox/score-queries';
import type { Scope } from './desktop';

export type Filters = Scope & { mode: string; tag: string };
export const defaults = (): Filters => ({
  search: '',
  installation: '',
  collection: '',
  mode: '',
  tag: '',
});
export const modes = ['osu!standard', 'osu!taiko', 'osu!catch', 'osu!mania'];
const hex = Array.from({ length: 256 }, (_, i) => i.toString(16).padStart(2, '0'));

/** One packed record per exact revision. Never keep a parallel array of title/hash strings. */
export class Snapshot {
  readonly token: string;
  readonly tags: string[][];
  readonly data: DataView;
  readonly count: number;
  readonly all: Uint32Array;
  private readonly words: string[];
  constructor(buffer: ArrayBuffer) {
    const start = new DataView(buffer).getUint32(0, true) + 4;
    if (start > buffer.byteLength || (buffer.byteLength - start) % 20)
      throw Error('Invalid beatmap catalog. Refresh the library.');
    const header = JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, 4, start - 4)));
    this.token = header.token;
    this.tags = header.tags;
    this.words = this.tags.map((list) =>
      list.length
        ? list
            .map((t) => t + ' ' + tagLabel(t))
            .join(' ')
            .toLowerCase()
        : 'untagged',
    );
    this.data = new DataView(buffer, start);
    this.count = this.data.byteLength / 20;
    this.all = Uint32Array.from({ length: this.count }, (_, i) => i);
  }
  mode(i: number) {
    return this.data.getUint8(i * 20 + 16);
  }
  estimated(i: number) {
    return this.data.getUint8(i * 20 + 17) === 2;
  }
  labelId(i: number) {
    return this.data.getUint16(i * 20 + 18, true);
  }
  labels(i: number, estimates: boolean) {
    return !estimates && this.estimated(i) ? [] : (this.tags[this.labelId(i)] ?? []);
  }
  id(i: number) {
    let key = '';
    for (let j = 0; j < 16; j++) key += hex[this.data.getUint8(i * 20 + j)];
    return key;
  }
  // Only the selected set needs reverse lookup. Limit temporary keys to
  // the page and scan the packed revision buffer once, even for a 100-map set.
  indices(ids: string[]) {
    const result = new Uint32Array(ids.length);
    const pending = new Map(ids.map((id, i) => [id, i]));
    const prefixes = new Set(ids.map((id) => Number.parseInt(id.slice(0, 8), 16)));
    for (let i = 0; i < this.count && pending.size; i++) {
      if (!prefixes.has(this.data.getUint32(i * 20))) continue;
      const id = this.id(i),
        at = pending.get(id);
      if (at === undefined) continue;
      result[at] = i;
      pending.delete(id);
    }
    if (pending.size) throw Error('The mapset changed. Reload the library.');
    return result;
  }
  // Sparse lookups use the first word as a cheap reject before comparing all 16 bytes.
  find(id: string) {
    if (!id) return -1;
    const key = Number.parseInt(id.slice(0, 8), 16);
    for (let i = 0; i < this.count; i++)
      if (this.data.getUint32(i * 20) === key && this.id(i) === id) return i;
    return -1;
  }
  filter(scope: Filters, estimates: boolean, masks?: DataView, numeric = false) {
    if (masks && masks.byteLength !== this.count * 4)
      throw Error('The library has changed. Reload the map.');
    const terms = scope.search.trim().toLowerCase().split(/\s+/).filter(Boolean);
    const want = 2 ** terms.length - 1;
    const tagBits = (words: string) =>
      terms.reduce((bits, t, j) => (words.includes(t) ? bits | (1 << j) : bits), 0);
    const byLabel = this.words.map(tagBits),
      hidden = tagBits('untagged');
    const allowed = this.tags.map(
      (tags) =>
        !scope.tag || (scope.tag === '__untagged' ? !tags.length : tags.includes(scope.tag)),
    );
    let unknown = 0;
    if (!masks && !scope.mode && !scope.tag) return { matches: this.all, unknown };
    const matches = this.all.filter((i) => {
      if (scope.mode && this.mode(i) !== Number(scope.mode)) return false;
      const skip = !estimates && this.estimated(i),
        idx = this.labelId(i);
      if (skip ? !!scope.tag && scope.tag !== '__untagged' : !allowed[idx]) return false;
      if (!masks) return true;
      const mask = masks.getUint32(i * 4, true);
      if (((mask | (skip ? hidden : (byLabel[idx] ?? 0))) & want) !== want) return false;
      // A comparison leaves at most 30 word bits. Count unknowns only
      // within the other filters, including words matched by a tag.
      if (numeric && (mask & 0x40000000) !== 0) unknown++;
      return !!(mask >>> 31);
    });
    return { matches, unknown };
  }
}
