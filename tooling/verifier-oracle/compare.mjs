// Run inside the disposable directory created by Oracle. No game files are opened.
import { readFileSync, writeFileSync } from 'node:fs';

const reference = JSON.parse(readFileSync('reference.json', 'utf8'));
const rust = JSON.parse(readFileSync('rust.json', 'utf8'));
const catalogue = new Map(reference.catalogue.map((check) => [check.id, check.scope]));
const cases = new Map(rust.map((row) => [row.name, row]));
if (catalogue.size !== 116 || cases.size !== reference.sets.length || cases.size !== rust.length)
  throw Error('Expected matching fixture sets and the 116 v2.2.0 checks');

const invocations = [];
const incomplete = [];
const sorted = (values, project) =>
  values
    .map(project)
    .map((entry) => JSON.stringify(entry))
    .sort();
const same = (a, b, project) =>
  JSON.stringify(sorted(a, project)) === JSON.stringify(sorted(b, project));
for (const set of reference.sets) {
  const row = cases.get(set.name);
  if (!row) throw Error('Missing synthetic set ' + set.name);
  const { report } = row;
  if (set.parseError || row.error || !set.maps.length) {
    incomplete.push({
      name: set.name,
      reference: set.parseError ?? 'empty',
      rust: row.error ?? report.warnings,
      attempted: set.runs?.length ?? 0,
      failures: set.runs?.filter((r) => r.failure) ?? [],
    });
    continue;
  }

  const scopes = new Map();
  function lookup(id, scope) {
    const key = JSON.stringify([id, scope]);
    if (!scopes.has(key)) scopes.set(key, { id, scope, states: [], actual: [] });
    return scopes.get(key);
  }
  for (const run of set.runs) lookup(run.id, run.scope).expected = run;
  const file = (index) => (index == null ? null : report.maps[index].file);
  function local(id, index) {
    return lookup(id, catalogue.get(id) === 'Beatmap' ? file(index) : null);
  }
  for (const [id, index, why] of report.states) local(id, index).states.push(why);
  for (const issue of report.issues)
    local(issue.check, issue.map).actual.push([
      issue.level,
      issue.file ?? file(issue.map),
      issue.time == null ? null : Math.trunc(issue.time),
    ]);

  for (const { id, scope, expected, actual, states } of scopes.values()) {
    const wanted = (expected?.issues ?? [])
      .filter((issue) => issue.visible)
      .map((issue) => [issue.level, issue.file, issue.time]);
    const reasons = [...new Set(states.filter(Boolean))];
    const localState = !states.length
      ? 'absent'
      : !reasons.length
        ? 'completed'
        : states.includes(null) || actual.length || reasons.some((s) => s.startsWith('Partial'))
          ? 'partial'
          : 'unavailable';
    const upstreamState = !expected ? 'absent' : expected.failure ? 'failed' : 'completed';
    const dispatched = Boolean(expected) === Boolean(states.length);
    const eligibility = Boolean(expected?.tierEligible ?? expected) === Boolean(states.length);
    const count = wanted.length === actual.length;
    const severity = same(wanted, actual, ([level]) => level);
    const location = same(wanted, actual, ([, file, time]) => [file, time]);
    const tuples = same(wanted, actual, (x) => x);
    const equalExceptFile = same(wanted, actual, ([level, , time]) => [level, time]);
    let status = 'different';
    if (upstreamState === 'failed') status = 'failed';
    else if (!dispatched && expected?.tierEligible === false && !wanted.length) status = 'excluded';
    else if (!dispatched || !eligibility) status = 'scope';
    else if (localState !== 'completed') status = localState;
    else if (tuples) status = 'agreed';
    else if (equalExceptFile) status = 'attribution';
    invocations.push({
      name: set.name,
      id,
      scope,
      status,
      dispatched,
      eligibility,
      count,
      severity,
      location,
      tuples,
      expectedCount: wanted.length,
      actualCount: actual.length,
      ...(status === 'agreed' ? {} : { upstreamState, localState, reasons, wanted, actual }),
    });
  }
}
const statuses = {};
for (const row of invocations) statuses[row.status] = (statuses[row.status] ?? 0) + 1;
const grouped = Object.groupBy(invocations, (row) => row.id);
const coverage = [...catalogue.keys()].map((id) => {
  const rows = grouped[id] ?? [];
  const agreed = rows.filter((row) => row.status === 'agreed');
  const examples = (matches) => ({ count: matches.length, first: matches[0]?.name ?? null });
  return {
    id,
    referenceFindings: examples(rows.filter((row) => row.expectedCount > 0)),
    agreedFindings: examples(agreed.filter((row) => row.expectedCount > 0)),
    agreedClear: examples(agreed.filter((row) => !row.expectedCount)),
  };
});
const differences = invocations.filter((r) => !['agreed', 'excluded'].includes(r.status));
const byCheck = Object.groupBy(differences, (row) => row.id);
const gaps = Object.entries(byCheck).map(([id, rows]) => ({
  id,
  counts: Object.fromEntries(
    Object.entries(Object.groupBy(rows, (row) => row.status)).map(([status, group]) => [
      status,
      group.length,
    ]),
  ),
  findingDifferences: rows.filter((row) => !row.tuples).length,
  example: rows.find((row) => !row.tuples)?.name ?? rows[0].name,
}));
const summary = {
  sets: reference.sets.length,
  incomplete: incomplete.length,
  invocations: invocations.length,
  differentChecks: gaps.length,
  distinctChecksWithReferenceFindings: coverage.filter((row) => row.referenceFindings.count).length,
  distinctChecksWithAgreedFindings: coverage.filter((row) => row.agreedFindings.count).length,
  distinctChecksWithBothCases: coverage.filter(
    (row) => row.agreedFindings.count && row.agreedClear.count,
  ).length,
  visibleFindingMismatches: differences.filter((r) => !r.tuples).length,
  agreedWithFindings: invocations.filter((r) => r.status === 'agreed' && r.expectedCount > 0)
    .length,
  statuses,
};
writeFileSync('comparison.json', JSON.stringify({ summary, incomplete, invocations }) + '\n');
writeFileSync('coverage.json', JSON.stringify(coverage, null, 2) + '\n');
writeFileSync('differences.json', JSON.stringify({ summary, incomplete, differences }) + '\n');
writeFileSync('summary.json', JSON.stringify({ summary, incomplete, gaps }, null, 2) + '\n');
// Keep the reviewable, versioned evidence small. Full input data and messages
// remain in the disposable probe directory.
const outcomes = [
  'excluded',
  'scope',
  'unavailable',
  'partial',
  'failed',
  'different',
  'attribution',
];
const csv = [
  [
    'check',
    'matched_findings',
    'example_finding',
    'matched_clear',
    'example_clear',
    ...outcomes,
    'example_gap',
  ],
];
for (const { id, agreedFindings: positive, agreedClear: negative } of coverage) {
  const gap = gaps.find((g) => g.id === id);
  const records = invocations.filter((row) => row.id === id);
  csv.push([
    id,
    positive.count,
    positive.first,
    negative.count,
    negative.first,
    ...outcomes.map((s) => records.filter((row) => row.status === s).length),
    gap?.example,
  ]);
}
const escapeCell = (value) => {
  const s = String(value ?? '');
  return /[,"\n\r]/.test(s) ? '"' + s.replaceAll('"', '""') + '"' : s;
};
writeFileSync('parity.csv', csv.map((row) => row.map(escapeCell).join(',')).join('\n') + '\n');
console.log(JSON.stringify(summary));
