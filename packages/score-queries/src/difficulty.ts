// Display and search attributes only. Never feed wall-clock values back into gameplay
// or store them in the shared revision cache.
type Mod = { acronym: string; settings?: Record<string, unknown> };
type Play = {
  mode: number;
  mods: number;
  rate?: number | null;
  modsJson?: string;
  difficultyAdjust?: Record<string, number> | null;
  lazer?: { mods?: Mod[] } | null;
};
type Base = { mode: number; cs: number; ar: number; od: number; hp?: number };

const acronymBytes = new TextEncoder();
const clockMods = new Set(['DT', 'NC', 'HT', 'DC']);

// Keep recorded settings in step with osu_replay::fixed_rate. A malformed
// lazer list must not silently fall back to the legacy bit mask.
function recordedMods(data: unknown): data is Mod[] {
  if (!Array.isArray(data) || data.length > 64) return false;
  let hasRate = false;
  for (const mod of data) {
    if (
      typeof mod?.acronym !== 'string' ||
      !mod.acronym ||
      mod.acronym.length > 32 ||
      (mod.acronym.length > 10 && acronymBytes.encode(mod.acronym).length > 32) ||
      (mod.settings != null && (typeof mod.settings !== 'object' || Array.isArray(mod.settings)))
    )
      return false;
    if (clockMods.has(mod.acronym)) {
      if (hasRate) return false;
      hasRate = true;
    }
  }
  return true;
}

export function playedDifficulty(map: Base, play: Play) {
  let list = play.lazer?.mods;
  if (play.modsJson) {
    try {
      const data: unknown = JSON.parse(play.modsJson);
      if (!recordedMods(data)) return null;
      list = data;
    } catch {
      return null;
    }
  }
  if (play.rate === null || list?.some((m) => ['WU', 'WD', 'AS'].includes(m.acronym))) return null;
  const has = (acronym: string, bit: number) =>
    list ? list.some((m) => m.acronym === acronym) : !!(play.mods & bit);
  const speed = list?.find((m) => clockMods.has(m.acronym))?.settings?.speed_change;
  const rate =
    play.rate ??
    speed ??
    (has('DT', 64) || has('NC', 512) ? 1.5 : has('HT', 256) || has('DC', 0) ? 0.75 : 1);
  if (typeof rate !== 'number' || !Number.isFinite(rate) || rate < 0.1 || rate > 4) return null;
  const hard = has('HR', 16),
    easy = has('EZ', 2);
  const da = play.difficultyAdjust ?? list?.find((m) => m.acronym === 'DA')?.settings;
  const value = (key: string, base: number, hr = 1.4) => {
    const override = da?.[key];
    if (typeof override === 'number' && Number.isFinite(override)) return override;
    return hard ? Math.min(10, base * hr) : easy ? base / 2 : base;
  };
  const mode = play.mode;
  // A converted mania chart needs the converter's actual key count.
  if (mode === 3 && map.mode !== 3) return null;
  const cs = mode === 3 ? map.cs : value('circle_size', map.cs, 1.3);
  const hp = map.hp === undefined ? undefined : value('drain_rate', map.hp);
  const approach = value('approach_rate', map.ar);
  const ms = (1200 + (5 - approach) * (approach > 5 ? 150 : 120)) / rate;
  const ar = rate === 1 ? approach : 5 + (1200 - ms) / (ms < 1200 ? 150 : 120);
  // Invert the Great window after clock scaling. Catch has no timing grade.
  // Mania compensates for rate and scales its individual windows instead.
  const overall = value('overall_difficulty', map.od);
  const od =
    (mode === 0 || mode === 1) && rate === 1
      ? overall
      : mode === 0
        ? (80 - (80 - 6 * overall) / rate) / 6
        : mode === 1
          ? (50 - (50 - 3 * overall) / rate) / 3
          : mode === 3
            ? typeof da?.overall_difficulty === 'number'
              ? da.overall_difficulty
              : map.od
            : overall;
  return { mode, ar, cs, od, hp, rate };
}
