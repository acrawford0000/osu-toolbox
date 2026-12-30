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
  MU: 'Muted',
  ST: 'Strict Tracking',
  FR: 'Freeze Frame',
  TP: 'Target Practice',
  CN: 'Cinema',
  CO: 'Co-op',
  ...Object.fromEntries(Array.from({ length: 9 }, (_, i) => [i + 1 + 'K', i + 1 + ' keys'])),
};
export type ModSelection = { values: string[]; strict: boolean };

export function filterMod(name: string) {
  return name === 'NC' ? 'DT' : name.replace(/^K([1-9])$/, '$1K');
}

export function modOptions(extra: readonly string[] = []) {
  const codes = new Set([...Object.keys(names), ...extra.map(filterMod)]);
  return {
    label: 'Mods',
    modes: ['Includes mod', 'Strict match'] as const,
    exclusive: 'NM',
    more: 'More mods',
    options: [...codes]
      .filter((code) => /^[A-Z0-9]{2}$/.test(code))
      .map((value) => ({
        value,
        label: value === 'DT' ? 'DT / NC' : value === 'NM' ? 'No Mod' : value,
        title: names[value] ?? value,
      })),
  };
}

export function modSelection(mod: string, matching: string): ModSelection {
  const values = [...new Set((mod.match(/.{1,2}/g) ?? []).map(filterMod))];
  return { values, strict: matching === 'exact' };
}

export function modPatch({ values, strict }: ModSelection) {
  return { mod: values.join(''), modMatch: strict ? ('exact' as const) : ('contains' as const) };
}

export function matchesModSelection(present: readonly string[], { values, strict }: ModSelection) {
  if (!values.length) return true;
  if (values.includes('NM')) return !present.length;
  const actual = new Set(present.map(filterMod));
  return (!strict || actual.size === values.length) && values.every((value) => actual.has(value));
}

export function matchesRecordingMods(display: string, selection: ModSelection) {
  if (!selection.values.length) return true;
  if (!display || display === 'Unknown') return false;
  return matchesModSelection(display === 'NM' ? [] : (display.match(/.{1,2}/g) ?? []), selection);
}
