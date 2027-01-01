// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import type { Score } from './model.ts';

export function modConfiguration(score: Score) {
  return JSON.stringify([score.mods, score.modsDisplay, score.modsJson]);
}

export function searchTerms(search: string) {
  return search.normalize('NFKC').toLocaleLowerCase().trim().split(/\s+/).filter(Boolean);
}

const expressionPattern = /^(<=|>=|!=|==|=|<|>)?(\d+(?:\.\d*)?|\.\d+)$/;

export function validNumericSearchValue(expression: string) {
  const value = expression.trim();
  if (!value) return true;
  const match = expressionPattern.exec(value);
  return !!match && Number.isFinite(Number(match[2]));
}

function numericTerm(term: string) {
  const match = /^([a-z]+\d*)([<>=!].*)$/i.exec(term.normalize('NFKC'));
  if (!match || !validNumericSearchValue(match[2]!)) return;
  const field = match[1]!.toLowerCase();
  const expression = match[2]!;
  const [, operator, raw] = expressionPattern.exec(expression)!;
  return {
    field: field === 'sr' || field === 'star' ? 'stars' : field,
    expression,
    operator: operator!,
    value: Number(raw),
  };
}

export function numericSearchValue(search: string, field: string) {
  for (const term of search.split(/\s+/)) {
    const parsed = numericTerm(term);
    if (parsed?.field === field) return parsed.expression;
  }
  return '';
}

export function setNumericSearchValue(search: string, field: string, expression: string) {
  const value = expression.trim();
  if (!validNumericSearchValue(value)) return search;
  const terms = search.split(/\s+/).filter((term) => term && numericTerm(term)?.field !== field);
  if (value) terms.push(field + (/^[<>=!]/.test(value) ? value : '=' + value));
  return terms.join(' ');
}

export const difficultyFields = [
  ['ar', 'Approach rate (AR)'],
  ['od', 'Overall difficulty (OD)'],
  ['cs', 'Circle size (CS)'],
  ['hp', 'HP drain (HP)'],
] as const;
export const recordingFields = [['stars', 'Stars'], ...difficultyFields] as const;
export const numericInput = {
  read: numericSearchValue,
  replace: setNumericSearchValue,
  valid: validNumericSearchValue,
};

type PlayedField = (typeof recordingFields)[number][0];
export type PlayedComparison = { field: PlayedField; operator: string; value: number };

export function parsePlayedSearch(search: string) {
  const comparisons: PlayedComparison[] = [];
  const words: string[] = [];
  for (const term of search.trim().split(/\s+/)) {
    const parsed = numericTerm(term);
    const field = parsed && recordingFields.find(([key]) => key === parsed.field)?.[0];
    if (parsed && field)
      comparisons.push({ field, operator: parsed.operator, value: parsed.value });
    else words.push(term);
  }
  return { query: comparisons.length ? words.join(' ') : search.trim(), comparisons };
}

function matchesNumber(actual: number | null | undefined, operator: string, target: number) {
  if (actual == null || !Number.isFinite(actual)) return false;
  switch (operator) {
    case '<':
      return actual < target;
    case '<=':
      return actual <= target;
    case '>':
      return actual > target;
    case '>=':
      return actual >= target;
    case '!=':
      return actual !== target;
    default:
      return actual === target;
  }
}

export type PlayedValues = {
  stars?: number | null;
  played?: Record<Exclude<PlayedField, 'stars'>, number>;
};

export function matchesPlayed(play: PlayedValues, comparisons: readonly PlayedComparison[]) {
  return comparisons.every(({ field, operator, value }) =>
    matchesNumber(field === 'stars' ? play.stars : play.played?.[field], operator, value),
  );
}

type Accessor = (score: Score) => number | null | undefined;

// Compile once per query so numeric-only searches never build a score's display text.
export function scoreSearch(search: string, fields: ReadonlyMap<string, Accessor>) {
  const terms: string[] = [];
  const numeric: ((score: Score) => boolean)[] = [];
  for (const term of searchTerms(search)) {
    const parsed = numericTerm(term);
    const read = parsed && fields.get(parsed.field);
    if (!read || !parsed) {
      terms.push(term);
      continue;
    }
    numeric.push((score) => matchesNumber(read(score), parsed.operator, parsed.value));
  }
  return { terms, numeric };
}

export function searchableScore(score: Score, names: readonly string[], mods: string) {
  return [
    score.artist,
    score.title,
    score.artistRomanized,
    score.titleRomanized,
    score.titleReading?.replace(/\s+/g, ''),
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
