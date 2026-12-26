import { expect, test, type Page } from '@playwright/test';
import { analyze, sample as select } from '../modules/playstyle-analyzer/src/analysis';
import {
  measure,
  summarize,
  belongs,
  validate,
  compatible,
  type Period,
} from '../modules/playstyle-analyzer/src/aim';
import type { Loaded } from '../modules/replay-viewer/src/model';
import type { Score } from '../packages/score-queries/src/model';

function history() {
  const base = {
    status: 'Ready',
    hasArtwork: false,
    source: 'stable' as const,
    mode: 0,
    artist: 'Fiction',
    mapper: 'Cloud',
    n300: 499,
    n100: 0,
    n50: 0,
    combo: 430,
    maxCombo: 500,
    rawScore: 890000,
    fc: false,
    ss: false,
    fcPp: null,
    gameplayLazer: false,
  };
  const tags = ['jumps', 'streams', 'reading', 'precision', 'tech', 'stamina'];
  const names = [
    'Neon Tides',
    'Drift Lines',
    'Skyfold',
    'After Hours',
    'Snowfall',
    'Paper Moon',
    'Echo Valley',
    'Northern Glow',
  ];
  const scores = Array.from({ length: 72 }, (_, i) => ({
    ...base,
    id: 'run-' + i,
    player: 'Nova',
    mods: 0,
    sources: ['stable' as const],
    stars: 5.1 + (i % 7) * 0.04,
    pp: 180 + i,
    misses: [6, 1, 3, 2, 4, 1][i % 6]!,
    accuracy: [95.6, 98.4, 97.1, 97.6, 95.9, 98.5][i % 6]! + (i % 5) / 10,
    date: new Date(Date.UTC(2026, 4, 1 + (i % 20), 12, i % 60)).toISOString(),
    mapHash: (i + 1).toString(16).padStart(32, '0'),
    title: names[Math.floor(i / 6) % 8]!,
    difficulty: ['Arc', 'Hard', 'Echo', 'Rain'][Math.floor(i / 6) % 4]!,
  }));
  const items = scores.map((s, i) => ({
    revision: s.mapHash,
    mode: 0,
    source: i % 5 ? ('community' as const) : ('estimated' as const),
    tags: ['skillset/' + tags[i % 6]],
  }));
  return { scores, items };
}
function recording(score: Score, offset = 0.4, time = 0, side = 0) {
  const points = [
    [90, 70],
    [390, 70],
    [390, 310],
    [90, 310],
  ];
  const objects = Array.from({ length: 17 }, (_, i) => ({
    kind: 'circle',
    time: 1000 + i * 200,
    end: 1000 + i * 200,
    x: points[i % 4]![0]!,
    y: points[i % 4]![1]!,
  }));
  const frames = objects.flatMap((o, i) => {
    const p = objects[i - 1] ?? o;
    const dx = Math.sign(o.x - p.x),
      dy = Math.sign(o.y - p.y);
    const x = o.x + 32 * (offset * dx - side * dy),
      y = o.y + 32 * (offset * dy + side * dx);
    return [
      [o.time + time, x, y, 1],
      [o.time + time + 30, x, y, 0],
    ];
  });
  return {
    replay: {
      player: score.player,
      hash: score.mapHash,
      mode: 0,
      mods: 0,
      rate: 1,
      frames,
      date: score.date,
      version: 20200101,
    },
    beatmap: { mode: 0, ar: 9, cs: 5, od: 9, objects },
  } as unknown as Loaded;
}
test('local best deduplicates exact revisions and keeps unknown evidence separate', () => {
  const { scores, items } = history(),
    base = scores[0]!;
  const rows = Array.from({ length: 205 }, (_, i) => ({
    ...base,
    id: String(i),
    pp: i,
    mapHash: (i + 1).toString(16).padStart(32, '0'),
  }));
  const scope = { player: 'name:nova', mode: '0', sample: 'best' };
  const best = select(
    [
      ...rows,
      { ...base, pp: 999 },
      { ...base, id: 'unrated', mapHash: 'a'.repeat(32), pp: null },
      { ...base, player: 'Ion', pp: 1000 },
    ],
    scope,
  );
  expect(best).toHaveLength(200);
  expect(best[0]!.pp).toBe(999);
  expect(best.at(-1)!.pp).toBe(6);
  const report = analyze([...scores, { ...base, mode: 1 }], items.slice(1), scope);
  expect(report.unknown).toBe(1);
  expect(report.maps).toBe(72);
  expect(report.skills.find((s) => s.label === 'Streams')?.finding).toBe('Strength');
  expect(report.skills.find((s) => s.label === 'Jumps')?.finding).toBe('Practice');
});
test('press projection is signed, timing gated and robust to retries', () => {
  const scores = history().scores.slice(0, 6);
  const inspect = (d: number, t = 0, side = 0) =>
    scores.map((s) => measure(s, recording(s, d, t, side))!);
  expect(summarize(inspect(0.4)).direction).toBe(1);
  expect(summarize(inspect(-0.4)).direction).toBe(-1);
  expect(summarize(inspect(0.08)).direction).toBe(0);
  expect(summarize(inspect(0, 0, 0.6)).direction).toBe(0);
  expect(summarize(inspect(-0.5, -35)).on).toBe(0);
  expect(summarize([...inspect(0.4), ...inspect(-0.4)]).direction).toBe(0);
  expect(summarize(Array(90).fill(inspect(0.4)[0])).direction).toBe(0);
  const shifted = scores.map((s) => {
    const pair = recording(s, 0);
    for (const frame of pair.replay.frames) frame[1] += 13;
    return measure(s, pair)!;
  });
  expect(summarize(shifted).direction).toBe(0);
  const directional = inspect(0.4).map((r) => ({
    ...r,
    directions: [
      { count: 12, bias: 0.4 },
      { count: 2, bias: -0.4 },
      { count: 2, bias: 0 },
      { count: 0, bias: null },
    ],
  }));
  expect(summarize(directional).direction).toBe(0);
  const score = scores[0]!,
    pair = recording(score);
  expect(
    measure({ ...score, date: new Date(Date.parse(score.date) + 1).toISOString() }, pair),
  ).toBeNull();
  expect(measure({ ...score, player: 'Another' }, pair)).toBeNull();
  expect(measure({ ...score, mapHash: 'unknown' }, pair)).toBeNull();
  pair.replay.mods = 16;
  for (const f of pair.replay.frames) f[2] = 384 - f[2];
  expect(measure({ ...score, mods: 16 }, pair)?.bias).toBeGreaterThan(0.4);
  pair.replay.frames = [];
  expect(measure({ ...score, mods: 16 }, pair)).toBeNull();
});
test('tablet boundaries allow A B A and reject conflicts or backdating', () => {
  const score = history().scores[0]!,
    start = Date.parse(score.date);
  const a: Period = {
    client: 'stable',
    setup: 'One',
    start,
    end: start + 100,
    width: 80,
    height: 50,
    x: 60,
    y: 45,
    rotation: 0,
    observed: null,
    profile: null,
  };
  const b = { ...a, start: start + 100, end: start + 200, width: 88, height: 55 };
  expect(validate([a, b, { ...a, start: start + 200, end: null }])).toBeTruthy();
  expect(validate([a, { ...b, start }])).toBeFalsy();
  expect(validate([{ ...a, observed: start + 1, profile: 1 }])).toBeFalsy();
  expect(
    belongs({ ...score, source: 'lazer', gameplayLazer: false }, { ...a, client: 'lazer' }),
  ).toBeFalsy();
  expect(
    belongs({ ...score, source: 'lazer', gameplayLazer: true }, { ...a, client: 'lazer' }),
  ).toBeTruthy();
  expect(belongs({ ...score, date: new Date(a.end!).toISOString() }, a)).toBeFalsy();
  expect(belongs(score, a)).toBeTruthy();
  expect(belongs(score, b)).toBeFalsy();
  expect(compatible(a, b)).toBeTruthy();
  expect(compatible(a, { ...b, x: 10 })).toBeFalsy();
});
const button = (p: Page, name: string) => p.getByRole('button', { name, exact: true });
for (const [host, port] of [
  ['toolbox', 4420],
  ['standalone', 4432],
] as const) {
  test(host + ' · inspect skills, measure recordings and correct the setup', async ({ page }) => {
    const { scores, items } = history();
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.addInitScript(
      ({ scores, items, pair }) => {
        localStorage.setItem('osu-toolbox.home.v1', JSON.stringify({ layout: 'groups' }));
        let blockFirst = true,
          release: (() => void) | undefined;
        Object.assign(window, {
          isTauri: true,
          __TAURI_INTERNALS__: {
            transformCallback: () => 1,
            unregisterCallback: () => {},
            async invoke(cmd: string, args: { id: string }) {
              switch (cmd) {
                case 'update_startup':
                  return {
                    enabled: true,
                    installed: false,
                    version: '0.1.0',
                    mode: 'manual',
                    configured: true,
                  };
                case 'osu_api_status':
                  return {
                    saved: false,
                    connected: false,
                    enabled: false,
                    clientId: '',
                    message: '',
                  };
                case 'score_storage':
                  return { ready: true, choices: [] };
                case 'score_snapshot':
                  return new TextEncoder().encode(
                    JSON.stringify({
                      scores: [...scores, { ...scores[0], player: 'Zed', id: 'other' }],
                    }),
                  ).buffer;
                case 'score_patterns':
                  return { items, cancelled: false };
                case 'playstyle_cancel':
                  release?.();
                  return;
                case 'playstyle_pair': {
                  if (blockFirst) {
                    blockFirst = false;
                    await new Promise<void>((done) => (release = done));
                  }
                  const s = scores.find((s) => s.id === args.id)!;
                  if (Number(s.id.slice(4)) >= 18) throw Error('missing');
                  return { ...pair, replay: { ...pair.replay, hash: s.mapHash, date: s.date } };
                }
                case 'viewer_open':
                  Object.assign(window, { openedRecording: args });
                  throw Error('Recording unavailable');
                case 'viewer_installed_skins':
                  return { skins: [], unavailable: 0 };
                case 'playstyle_area':
                  return [null, { width: 80, height: 50, x: 60, y: 45, rotation: 0 }];
                case 'music_collections':
                  return [];
                default:
                  return {};
              }
            },
          },
        });
      },
      { scores, items, pair: recording(scores[0]!) },
    );
    await page.goto('http://127.0.0.1:' + port + '/');
    const open = () => page.getByRole('link', { name: 'Open Playstyle Analyzer' }).click();
    if (host === 'toolbox') await open();
    await expect(page.getByRole('table', { name: 'Supporting plays' })).toBeVisible();
    await button(page, 'Compare skills').click();
    await expect(button(page, 'Skill details')).toBeFocused();
    await button(page, 'Jumps').click();
    await expect(button(page, 'Compare skills')).toBeFocused();
    await expect(page.getByRole('heading', { name: 'Jumps' })).toBeVisible();
    if (host === 'toolbox') {
      await page.getByRole('link', { name: 'Back to Toolbox' }).click();
      await open();
      await expect(page.getByRole('heading', { name: 'Jumps' })).toBeVisible();
    }
    await button(page, 'Review aim').click();
    await button(page, 'Analyze local replays').click();
    await button(page, 'Cancel').click();
    await expect(page.getByText(/· Cancelled/)).toBeVisible();
    await button(page, 'Analyze local replays').click();
    await expect(page.getByText(/72 \/ 72 checked/)).toBeVisible();
    await expect(page.getByText('Overshoot tendency')).toBeVisible();
    await button(page, 'Tablet history').first().click();
    await button(page, 'Read current area').click();
    await page.getByLabel('OpenTabletDriver profile').selectOption('2');
    await page.getByLabel('Device, profile and display').fill('One');
    await page.getByRole('checkbox').check();
    await button(page, 'Save period').click();
    await expect(page.getByText(/0 recordings/)).toBeVisible();
    await button(page, 'Reset form').click();
    for (const [field, value] of [
      ['Device, profile and display', 'One'],
      ['From (UTC, inclusive)', '2026-05-01'],
      ['Until (UTC, exclusive)', '2026-06-01'],
      ['Width (mm)', '80'],
      ['Height (mm)', '50'],
      ['Centre X (mm)', '60'],
      ['Centre Y (mm)', '45'],
      ['Rotation (°)', '0'],
    ] as const)
      await page.getByLabel(field, { exact: true }).fill(value);
    await page.getByRole('checkbox').check();
    await button(page, 'Save period').click();
    await expect(page.getByText(/18 recordings/)).toBeVisible();
    await button(page, 'Review aim').last().click();
    await expect(page.getByText(/81.60 × 51.00/)).toBeVisible();
    await button(page, 'Analyze selected periods').click();
    await expect(page.getByText(/Selected period scan\s*72 \/ 72 checked/)).toBeVisible();
    if (host === 'toolbox') {
      await button(page, 'Next page').click();
      const watch = page.getByRole('button', { name: /^Watch / }).first();
      const name = await watch.getAttribute('aria-label');
      await watch.press('Enter');
      await expect
        .poll(() => page.evaluate(() => Reflect.get(window, 'openedRecording')))
        .toMatchObject({
          scoreId: 'run-11',
          client: 'stable',
        });
      await button(page, 'Search replays').click();
      await expect(button(page, 'Back to scores')).toHaveCount(0);
      await button(page, 'Back to Playstyle Analyzer').click();
      await expect(page.getByText(/Selected period scan\s*72 \/ 72 checked/)).toBeVisible();
      await expect(page.getByText('7–12 of 18 recordings', { exact: true })).toBeVisible();
      await expect(watch).toHaveAttribute('aria-label', name!);
    }
    await button(page, 'Skills').click();
    await expect(page.getByRole('heading', { name: 'Jumps' })).toBeVisible();
    await button(page, 'Tablet history').click();
    await button(page, 'Edit').last().click();
    await page.getByLabel('Device, profile and display').fill('Corrected');
    await button(page, 'Refresh').click();
    await expect(page.getByLabel('Device, profile and display')).toHaveValue('Corrected');
    await page.getByRole('checkbox').check();
    await button(page, 'Save changes').click();
    await expect(page.getByText(/Corrected · stable/)).toBeVisible();
    await button(page, 'Clear history').click();
    await page.getByRole('dialog').getByRole('button', { name: 'Clear history' }).click();
    await expect(page.getByText(/No confirmed periods/)).toBeVisible();
    await button(page, 'Skills').click();
    await page.getByLabel('Sample', { exact: true }).selectOption('best');
    await expect(page.getByText(/Highest saved PP/)).toBeVisible();
    await expect(page.getByLabel('Sample', { exact: true })).toBeFocused();
    await page.getByLabel('Ruleset', { exact: true }).selectOption('1');
    await expect(page.getByText('No plays in this sample')).toBeVisible();
    await page.getByLabel('Ruleset', { exact: true }).selectOption('0');
    await expect(page.getByRole('table', { name: 'Supporting plays' })).toBeVisible();
    await button(page, 'Player').click();
    await page.getByRole('button', { name: /Zed/ }).click();
    await expect(page.getByText('Limited', { exact: true }).last()).toBeVisible();
    await expect(page.getByText('1 play on 1 exact map')).toBeVisible();
    await page.setViewportSize({ width: 500, height: 750 });
    const region = page.getByRole('region', { name: 'Supporting plays' });
    await expect(region).toHaveAttribute('tabindex', '0');
    await region.focus();
    await region.press('ArrowRight');
    await expect.poll(() => region.evaluate((el) => el.scrollLeft)).toBeGreaterThan(0);
    await region.evaluate((el) => {
      el.scrollLeft = el.scrollWidth;
    });
    expect(
      await region.evaluate(
        (el) =>
          el.querySelector('th:last-child')!.getBoundingClientRect().right <=
          el.getBoundingClientRect().right + 1,
      ),
    ).toBeTruthy();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
      500,
    );
  });
}
