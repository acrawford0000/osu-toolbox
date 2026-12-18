// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import type { Score } from './model.ts';

export function modConfiguration(score: Score) {
  return JSON.stringify([score.mods, score.modsDisplay, score.modsJson]);
}

export function searchTerms(search: string) {
  return search.normalize('NFKC').toLocaleLowerCase().trim().split(/\s+/).filter(Boolean);
}

export function searchableScore(score: Score, names: readonly string[], mods: string) {
  return [
    score.artist,
    score.title,
    score.artistRomanized,
    score.titleRomanized,
    score.difficulty,
    score.mapper,
    score.mapHash,
    ...names,
    mods,
  ]
    .join(' ')
    .normalize('NFKC')
    .toLocaleLowerCase();
}
