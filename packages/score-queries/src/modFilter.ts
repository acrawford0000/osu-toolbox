// Group only for filtering. Display, rate calculations and score identity keep NC.
const names: Record<string, string> = {
  NM: 'No Mod',
  HD: 'Hidden',
  HR: 'Hard Rock',
  DT: 'Double Time or Nightcore',
  EZ: 'Easy',
  HT: 'Half Time',
  FL: 'Flashlight',
  NF: 'No Fail',
  SD: 'Sudden Death',
  PF: 'Perfect',
  SO: 'Spun Out',
  DA: 'Difficulty Adjust',
  DC: 'Daycore',
  CL: 'Classic',
  MR: 'Mirror',
  FI: 'Fade In',
  RD: 'Random',
  TD: 'Touch Device',
  RX: 'Relax',
  AP: 'Autopilot',
  AT: 'Autoplay',
  V2: 'ScoreV2',
  WU: 'Wind Up',
  WD: 'Wind Down',
  AS: 'Adaptive Speed',
  BL: 'Blinds',
  TC: 'Traceable',
  AC: 'Accuracy Challenge',
  BR: 'Barrel Roll',
  AD: 'Approach Different',
  TR: 'Transform',
  WG: 'Wiggle',
  SI: 'Spin In',
  GR: 'Grow',
  DF: 'Deflate',
  NS: 'No Scope',
  MG: 'Magnetised',
  RP: 'Repel',
  BU: 'Bubbles',
  SY: 'Synesthesia',
  DP: 'Depth',
  BM: 'Bloom',
  FF: 'Floating Fruits',
  MF: 'Moving Fast',
  MU: 'Muted',
  ST: 'Strict Tracking',
  FR: 'Freeze Frame',
  TP: 'Target Practice',
  CN: 'Cinema',
  CO: 'Co-op',
  ...Object.fromEntries(Array.from({ length: 9 }, (_, i) => [i + 1 + 'K', i + 1 + ' keys'])),
};
export type ModSelection = { values: string[]; strict: boolean; anyFun?: boolean };

// Match the recorded ruleset, including converts, independently of the
// installation holding the replay. Membership sources are in docs/search.md.
const funByMode = [
  new Set('TR WG SI GR DF WU WD BR AD MU NS MG RP AS FR BU SY DP BM'.split(' ')),
  new Set(['WU', 'WD', 'MU', 'AS']),
  new Set(['WU', 'WD', 'FF', 'MU', 'NS', 'MF', 'SY']),
  new Set(['WU', 'WD', 'MU', 'AS']),
];

export function funModState(selection: ModSelection, mode: string) {
  if (selection.anyFun) return 'checked';
  const selected = selection.values.some((code) =>
    mode === '' ? funByMode.some((group) => group.has(code)) : funByMode[Number(mode)]?.has(code),
  );
  return selected ? 'mixed' : 'unchecked';
}

export function filterMod(name: string) {
  return name === 'NC' ? 'DT' : name.replace(/^K([1-9])$/, '$1K');
}

export function modOptions(extra: readonly string[] = [], clearFun?: () => void) {
  const codes = new Set([...Object.keys(names), ...extra.map(filterMod)]);
  return {
    label: 'Mods',
    modes: ['Includes mod', 'Strict match'] as const,
    exclusive: 'NM',
    more: 'More mods',
    activeCondition: clearFun
      ? {
          label: 'Any Fun mod',
          hint: 'Clear the group before choosing Strict match or No Mod. Individual selections stay required.',
          clearLabel: 'Clear Fun mods',
          clear: clearFun,
        }
      : undefined,
    options: [...codes]
      .filter((code) => /^[A-Z0-9]{2}$/.test(code))
      .map((value) => ({
        value,
        label: value === 'DT' ? 'DT / NC' : value === 'NM' ? 'No Mod' : value,
        title: names[value] ?? value,
      })),
  };
}

export function modSelection(mod: string, matching: string, anyFun = false): ModSelection {
  const values = [...new Set((mod.match(/.{1,2}/g) ?? []).map(filterMod))];
  return { values, strict: matching === 'exact', ...(anyFun ? { anyFun: true } : {}) };
}

export function modPatch({ values, strict, anyFun = false }: ModSelection) {
  if (anyFun && (strict || values.includes('NM')))
    throw Error('Choose individual mods or clear Fun mods before using Strict match or No Mod.');
  return {
    mod: values.join(''),
    modMatch: strict ? ('exact' as const) : ('contains' as const),
    anyFun,
  };
}

export function matchesModSelection(
  present: readonly string[],
  { values, strict, anyFun }: ModSelection,
  mode?: number,
) {
  if (
    anyFun &&
    (strict ||
      values.includes('NM') ||
      mode == null ||
      !present.some((m) => funByMode[mode]?.has(m)))
  )
    return false;
  if (!values.length) return true;
  if (values.includes('NM')) return !present.length;
  const actual = new Set(present.map(filterMod));
  return (!strict || actual.size === values.length) && values.every((value) => actual.has(value));
}

export function matchesRecordingMods(display: string, selection: ModSelection, mode?: number) {
  if (!selection.values.length && !selection.anyFun) return true;
  if (!display || display === 'Unknown' || display.length % 2) return false;
  return matchesModSelection(
    display === 'NM' ? [] : (display.match(/.{1,2}/g) ?? []),
    selection,
    mode,
  );
}
