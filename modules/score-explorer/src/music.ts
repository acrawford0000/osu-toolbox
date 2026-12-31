import type { MusicLibrary, Song } from '@osu-toolbox/ui';
import fictional from './fictional.json';
export type { MusicLibrary } from '@osu-toolbox/ui';

// The offline demo uses the same revision IDs as the fictional scores.
// Nightfall has never been played. It must remain available to the player.
const key = (n: number) => 'sample:' + n.toString(16).padStart(32, '0');
const songs: Song[] = [
  ...fictional.map(({ i, title, artist }) => ({ id: key(i + 1), title, artist })),
  { id: key(9), title: 'Nightfall', artist: 'Kinu' },
];
const lists = [
  {
    id: 'sample-practice',
    name: 'Practice',
    source: 'osu!stable · Sample',
    client: 'stable' as const,
    members: [1, 2],
  },
  {
    id: 'sample-practice-lazer',
    name: 'Practice',
    source: 'osu!lazer · Sample',
    client: 'lazer' as const,
    members: [3, 9],
  },
  {
    id: 'sample-night',
    name: 'Night drives',
    source: 'osu!lazer · Sample',
    client: 'lazer' as const,
    members: [3, 9],
  },
];
export const sampleMusic: MusicLibrary = {
  demo: true,
  async collections() {
    return lists.map(({ members, ...item }) => ({
      ...item,
      count: members.length,
      revision: 'sample-1',
    }));
  },
  async members(id, revision) {
    const list = lists.find((c) => c.id === id);
    if (!list || revision !== 'sample-1') throw new Error('Unknown sample collection.');
    const bytes = new Uint8Array(list.members.length * 16);
    list.members.forEach((v, i) => {
      bytes[i * 16 + 15] = v;
    });
    return bytes.buffer;
  },
  async songs({ search, collection, offset, limit, seed }) {
    const members = lists.find((c) => c.id === collection)?.members;
    const terms = search.toLowerCase().trim().split(/\s+/);
    const rows = songs.filter(
      ({ title, artist }, i) =>
        (!collection || members?.includes(i + 1)) &&
        terms.every((t) => (title + ' ' + artist).toLowerCase().includes(t)),
    );
    if (seed) {
      let state = seed >>> 0;
      for (let i = rows.length - 1; i > 0; i--) {
        state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
        const j = state % (i + 1);
        [rows[i], rows[j]] = [rows[j]!, rows[i]!];
      }
    } else if (!collection) rows.sort((a, b) => a.title.localeCompare(b.title));
    return { total: rows.length, tracks: rows.slice(offset, offset + limit) };
  },
  async track(id) {
    return (await import('./sampleAudio')).sampleAudio(id.replace(/^sample:/, ''));
  },
  async refresh() {
    return { warnings: 0 };
  },
  async add() {
    return false;
  },
};
