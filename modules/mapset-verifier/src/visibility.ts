import type { Result } from './desktop';
import { rule } from './report';

const storageKey = 'mapset-verifier.visibility.v1';
export type Visibility = { showMinor: boolean; hidden: string[] };

export function minorCounts(result: Result | null) {
  const counts = new Map<string, number>();
  for (const issue of result?.report.issues ?? []) {
    if (issue.level === 'Minor') counts.set(issue.check, (counts.get(issue.check) ?? 0) + 1);
  }
  return counts;
}

export function loadVisibility(): Visibility {
  try {
    const stored = JSON.parse(localStorage.getItem(storageKey) ?? 'null');
    if (typeof stored?.showMinor === 'boolean' && Array.isArray(stored.hidden)) {
      const hidden = stored.hidden.filter(
        (id: unknown): id is string => typeof id === 'string' && !!rule(id),
      );
      return { showMinor: stored.showMinor, hidden: [...new Set<string>(hidden)] };
    }
  } catch {
    // Private storage or a damaged preference should never block a report.
  }
  return { showMinor: false, hidden: [] };
}

export function saveVisibility(value: Visibility) {
  try {
    localStorage.setItem(storageKey, JSON.stringify(value));
    return true;
  } catch {
    return false;
  }
}

// Keep the original issue references. Editor links use the index in the saved
// native report, including issues hidden by display preferences.
export function visibleResult(input: Result, { showMinor, hidden }: Visibility): Result {
  if (showMinor && !hidden.length) return input;
  const excluded = new Set(hidden);
  const issues = input.report.issues.filter(
    (i) => i.level !== 'Minor' || (showMinor && !excluded.has(i.check)),
  );
  return { ...input, report: { ...input.report, issues } };
}
