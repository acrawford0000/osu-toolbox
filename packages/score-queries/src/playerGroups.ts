import { importedPlayerKey, type PlayerChoice, type Score } from './model.ts';

// Both sides are exact imported player keys. A reused name is never enough to
// transfer a link to a newly discovered account.
export type NameLink = { from: string; to: string };

export function validNameLink(link: NameLink): boolean {
  const valid = (key: string) => typeof key === 'string' && /^(name:.+|id:[1-9]\d*)$/.test(key);
  return valid(link?.from) && valid(link.to) && link.from !== link.to;
}

// Preserve the existing key so links created before shared replay search are
// immediately available to every picker in the same Toolbox profile.
const nameLinksKey = 'osu-toolbox.explorer.v1.nameLinks';
export function readNameLinks(storage?: Pick<Storage, 'getItem'>): NameLink[] {
  try {
    const raw: unknown = JSON.parse((storage ?? localStorage).getItem(nameLinksKey) ?? '[]');
    return Array.isArray(raw)
      ? raw.filter(validNameLink).map(({ from, to }) => ({ from, to }))
      : [];
  } catch {
    return [];
  }
}
export function writeNameLinks(links: NameLink[], storage?: Pick<Storage, 'setItem'>) {
  try {
    (storage ?? localStorage).setItem(nameLinksKey, JSON.stringify(links));
    return true;
  } catch {
    return false;
  }
}

export function nameConflict(from: string, to: string, links: NameLink[]) {
  if (from === to) return 'Choose two different players.';
  if (links.some((link) => link.from === from || link.to === from || link.from === to))
    return 'Unlink this name before moving it to another player.';
  // A former username may now be held by another account. Explicit
  // groups affect only the local display, never the source player IDs.
  return '';
}

export function groupPlayers(importedPlayers: PlayerChoice[], requested: NameLink[]) {
  const choices = new Map(importedPlayers.map((player) => [player.value, player]));
  const nameLinks: (NameLink & { problem: string })[] = [];
  const active: NameLink[] = [];
  const seen = new Set<string>();
  for (const link of requested) {
    if (!validNameLink(link) || seen.has(link.from)) continue;
    const { from, to } = link;
    seen.add(from);
    const older = choices.get(from);
    const display = choices.get(to);
    const problem = nameConflict(from, to, active);
    if (!older || !display || problem) {
      nameLinks.push({
        from,
        to,
        problem: problem || 'A name is no longer in the imported scores.',
      });
      continue;
    }
    active.push({ from, to });
    nameLinks.push({ from, to, problem: '' });
    choices.delete(from);
    choices.set(to, {
      ...display,
      count: display.count + older.count,
      names: [...new Set([...display.names, display.label, ...older.names, older.label])],
    });
  }
  return { players: [...choices.values()], importedPlayers, nameLinks };
}

export function projectPlayers(scores: Score[], summary: ReturnType<typeof groupPlayers>) {
  const players = new Map(summary.players.map((p) => [p.value, p]));
  const groups = new Map<string, PlayerChoice>();
  for (const { from, to, problem } of summary.nameLinks) {
    if (problem) continue;
    const display = players.get(to)!;
    groups.set(from, display);
    groups.set(to, display);
  }
  return scores.map((score) => {
    const playerGroup = groups.get(importedPlayerKey(score));
    if (playerGroup) return { ...score, playerGroup };
    if (!score.playerGroup) return score;
    const { playerGroup: _, ...original } = score;
    return original;
  });
}
