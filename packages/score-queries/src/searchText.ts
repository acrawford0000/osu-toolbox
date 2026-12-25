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
  return { field: match[1]!.toLowerCase(), expression: match[2]! };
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
    const [, operator, raw] = expressionPattern.exec(parsed.expression)!;
    const target = Number(raw);
    numeric.push((score) => {
      const actual = read(score);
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
    });
  }
  return { terms, numeric };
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
