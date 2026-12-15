import type { Score } from './model.ts';

// A saved filter identifies a collection revision. Its display name is never
// used to infer membership or choose between installations with the same name.
export type CollectionFilter = {
  id: string;
  revision: string;
  label: string;
  exclude: boolean;
};

const hashSize = 16;
const maxMembers = 2_000_000;

function compare(a: DataView, offset: number, b: DataView, other: number) {
  // Big-endian unsigned words preserve the native lexicographic byte ordering.
  for (let i = 0; i < hashSize; i += 4) {
    const diff = a.getUint32(offset + i) - b.getUint32(other + i);
    if (diff) return diff;
  }
  return 0;
}

// One worker-owned membership index. Avoid expanding millions of MD5s into
// strings or rechecking every digest on each keystroke and sort.
export class CollectionIndex {
  readonly id: string;
  readonly revision: string;
  readonly included: Uint8Array;
  private readonly members: DataView;
  private readonly key = new DataView(new ArrayBuffer(hashSize));

  constructor(bytes: ArrayBuffer, id: string, revision: string, count: number, scores: Score[]) {
    if (
      !id ||
      !revision ||
      !(bytes instanceof ArrayBuffer) ||
      !Number.isInteger(count) ||
      count < 0 ||
      count > maxMembers ||
      bytes.byteLength !== count * hashSize
    )
      throw new Error('Invalid collection membership.');
    const members = new DataView(bytes);
    for (let offset = hashSize; offset < bytes.byteLength; offset += hashSize) {
      if (compare(members, offset - hashSize, members, offset) >= 0)
        throw new Error('Expected sorted, distinct collection members.');
    }
    this.members = members;
    this.id = id;
    this.revision = revision;
    this.included = new Uint8Array(scores.length);
    for (let i = 0; i < scores.length; i++) this.update(i, scores[i]!.mapHash);
  }

  update(index: number, hash: string) {
    this.included[index] = Number(this.contains(hash));
  }

  private contains(hash: string) {
    if (hash.length !== 32 || !/^[0-9a-f]+$/i.test(hash)) return false;
    for (let i = 0; i < hashSize; i += 4)
      this.key.setUint32(i, Number.parseInt(hash.slice(2 * i, 2 * i + 8), 16));
    let low = 0;
    let high = this.members.byteLength / hashSize;
    while (low < high) {
      const mid = (low + high) >>> 1;
      const diff = compare(this.members, mid * hashSize, this.key, 0);
      if (!diff) return true;
      if (diff < 0) low = mid + 1;
      else high = mid;
    }
    return false;
  }
}

export function collectionMatch(filter?: CollectionFilter | null, index?: CollectionIndex) {
  if (!filter) return;
  if (
    !index ||
    index.id !== filter.id ||
    index.revision !== filter.revision ||
    typeof filter.exclude !== 'boolean'
  )
    throw new Error('This collection revision is unavailable.');
  return (position: number) => !!index.included[position] !== filter.exclude;
}
