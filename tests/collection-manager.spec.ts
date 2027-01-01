import { expect, test, type Page } from '@playwright/test';
import type { Copy, Version } from '../modules/collection-manager/src/desktop';
import { recording } from './replay-recording';

const url =
  'http://127.0.0.1:' + (process.env.COLLECTION_TOOLBOX_PORT || 4420) + '/#collection-manager';
const captures = process.env.COLLECTION_CAPTURE;
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const guard = (page: Page) => page.evaluate(() => sessionStorage.dirty);
const blue = '1'.repeat(32);
const paper = '2'.repeat(32);
const missing = '7f2a91' + '0'.repeat(22) + '3bc8';
const west = '3'.repeat(32);
const hard = '4'.repeat(32);
const kite = '5'.repeat(32);
const saved = [blue, paper, missing, west, hard, blue];
const edited = [blue, blue, paper, missing, west, hard, kite];

async function open(page: Page, hashes = saved, japanese = false) {
  await page.setViewportSize({ width: 1440, height: 960 });
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.addInitScript(
    ({ beatmap, saved, kite, japanese }) => {
      const sources = ['stable', 'lazer'].map((kind, i) => ({
        id: kind + ' ' + (i + 1),
        kind,
        available: true,
      }));
      const source = {
        id: 'stable-3',
        client: 'stable',
        source: 'osu!stable 1 · collection 3',
        revision: 'r1',
        name: 'Night drive',
        count: saved.length,
      };
      const maps = [
        ['Blue Hour', 'Mira Sol', 'Insane', 'Yuna'],
        ['Paper Planets', 'Faint Signal', 'Extra', 'Lumen'],
        ['Westbound', 'Tomo Vale', 'Hard', 'Mocha'],
        ['Paper Planets', 'Faint Signal', 'Hard', 'Lumen'],
        ['Kitefall', 'Rin North', 'Expert', 'Sera'],
        ['Amber Sky', 'June Lake', 'Another', 'Niko'],
        ['Breakwater', 'Haru', 'Rain', 'Mei'],
        ['City Lights', 'Yumi', 'Expert', 'Toru'],
        ['Daylight', 'Kiri & Day', 'Skyline', 'Nora'],
        ['Frostline', 'Noon', 'Insane', 'Kite'],
        ['Glass Ocean', 'Cirrus', 'Normal', 'Ren'],
        ['Horizons', 'Sea Line', 'Insane', 'Lumen'],
        ['Icebound', 'Signal Fire', 'Extra', 'Moss'],
        ['Jigsaw', 'Moonbird', 'Hard', 'Ryu'],
      ].map(([title, artist, difficulty, mapper]: string[], i) => ({
        title: title!,
        ...(japanese && i === 2
          ? { title: '夜の歌', titleReading: 'yoru no uta', titleRomanized: 'Night song' }
          : {}),
        artist: artist!,
        difficulty: difficulty!,
        mapper,
        mode: 0,
        revision: (i + 1).toString(16).repeat(32),
        installations: [i === 4 ? 'lazer 2' : 'stable 1'],
        setKey: 'set-' + (i === 3 ? 1 : i === 6 ? 5 : i),
        hasAudio: true,
        hasBackground: true,
      }));
      const first: Copy = {
        version: {
          id: 'night',
          version: 1,
          name: 'Night drive',
          count: saved.length,
          savedAt: Date.UTC(2026, 11, 24, 18, 42),
          source: 'stable 1',
          origin: 'stable 01, collection #3',
          collection: source.id,
          revision: source.revision,
        },
        hashes: saved,
      };
      const readHistory = (): Copy[] =>
        JSON.parse(sessionStorage.history || JSON.stringify([first]));
      window.addEventListener('toolbox-copies-changed', () => {
        sessionStorage.changes = String(Number(sessionStorage.changes || 0) + 1);
      });
      // Use a silent, unsigned 8-bit PCM stream to exercise the real shared player.
      function silence() {
        const bytes = new Uint8Array(44 + 8000 * 180).fill(128, 44);
        const data = new DataView(bytes.buffer);
        const write = (offset: number, text: string) =>
          bytes.set(new TextEncoder().encode(text), offset);
        write(0, 'RIFF');
        data.setUint32(4, bytes.length - 8, true);
        write(8, 'WAVEfmt ');
        data.setUint32(16, 16, true);
        data.setUint16(20, 1, true);
        data.setUint16(22, 1, true);
        data.setUint32(24, 8000, true);
        data.setUint32(28, 8000, true);
        data.setUint16(32, 1, true);
        data.setUint16(34, 8, true);
        write(36, 'data');
        data.setUint32(40, bytes.length - 44, true);
        return bytes.buffer;
      }

      // Deterministic dusk landscapes. Both Paper Planets difficulties share artwork.
      async function cover(revision: string) {
        const canvas = document.createElement('canvas');
        canvas.width = 640;
        canvas.height = 360;
        const ctx = canvas.getContext('2d')!;
        const index = maps.findIndex((row) => row.revision === revision);
        const hue =
          [232, 332, 194, 332, 283, 22, 208, 250, 185, 222, 177, 18, 235, 298][index] ?? 260;
        const sky = ctx.createLinearGradient(0, 0, 0, 260);
        sky.addColorStop(0, 'hsl(' + hue + ' 52% 29%)');
        sky.addColorStop(1, 'hsl(' + (hue + 50) + ' 94% 80%)');
        ctx.fillStyle = sky;
        ctx.fillRect(0, 0, 640, 360);
        ctx.fillStyle = '#fff8d8';
        for (let i = 0; i < 90; i++) ctx.fillRect((i * 167) % 638, (i * i * 37) % 154, 3, 3);
        ctx.beginPath();
        ctx.arc(295 + 85 * Math.sin(hue), 154, 70, 0, Math.PI * 2);
        ctx.fill();
        for (let layer = 0; layer < 3; layer++) {
          ctx.fillStyle = 'hsl(' + hue + ' 44% ' + (43 - layer * 13) + '%)';
          ctx.beginPath();
          ctx.moveTo(0, 360);
          for (let x = 0; x <= 640; x += 40) {
            ctx.lineTo(
              x,
              178 + layer * 51 + 45 * Math.sin(x / 70 + hue + layer * 5) + 12 * Math.cos(x / 13),
            );
          }
          ctx.lineTo(640, 360);
          ctx.fill();
        }
        const blob = await new Promise<Blob>((done) => canvas.toBlob((b) => done(b!)));
        return blob.arrayBuffer();
      }

      Object.assign(window, {
        isTauri: true,
        __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
        __TAURI_INTERNALS__: {
          transformCallback: () => 1,
          unregisterCallback() {},
          async invoke(
            command: string,
            args: {
              source: string;
              ids: number[];
              request: {
                op: string;
                hashes: string[];
                id: string;
                expected: number;
                offset: number;
                version: number;
                name: string;
                dirty: boolean;
                revision: string;
              };
              query: {
                sort: 'artist' | 'title' | 'difficulty';
                descending: boolean;
                search: string;
                comparisons?: { field: string; operator: string; value: number }[];
                offset: number;
                limit: number;
                installation: string;
                revision?: string;
              };
              id: string;
              hash: string;
              kind: string;
            },
          ) {
            switch (command) {
              case 'tournament_check': {
                const { source, ids } = args;
                if (ids.length > 32 || new Set(ids).size !== ids.length)
                  throw Error('Invalid batch');
                if (sessionStorage.pauseAt) {
                  sessionStorage.batches = String(Number(sessionStorage.batches || 0) + 1);
                  if (sessionStorage.batches === sessionStorage.pauseAt) {
                    while (!sessionStorage.resume)
                      await new Promise((resolve) => setTimeout(resolve, 10));
                    if (sessionStorage.resume === 'error') throw Error('Late lookup error');
                  }
                }
                if (ids.includes(33) && sessionStorage.failBatch)
                  throw Error('Installation offline');
                return ids.map((beatmapId) => {
                  const status =
                    beatmapId === 2
                      ? 'missingAudio'
                      : beatmapId === 3
                        ? 'missing'
                        : beatmapId === 4
                          ? 'ambiguous'
                          : 'ready';
                  const local =
                    maps[
                      beatmapId === 2
                        ? 1
                        : sessionStorage.newRevision || source === 'lazer 2'
                          ? 4
                          : 0
                    ]!;
                  return {
                    ...local,
                    beatmapId,
                    status,
                    revision: status === 'missing' || status === 'ambiguous' ? '' : local.revision,
                  };
                });
              }
              case 'beatmap_refresh':
                if (sessionStorage.installed)
                  maps.push({
                    ...maps[0]!,
                    revision: sessionStorage.installed,
                    title: 'Found again',
                  });
                return { warnings: 0 };
              case 'score_sources':
                return sources;
              case 'music_collections':
                return [source];
              case 'beatmap_cover':
                return cover(args.id);
              case 'beatmap_search': {
                if (args.query.comparisons) {
                  sessionStorage.basePicker = JSON.stringify(args.query);
                  if (args.query.search === 'Glass')
                    return {
                      total: 1,
                      unknown: 2,
                      items: maps.filter((m) => m.title === 'Glass Ocean'),
                    };
                  return { total: 0, unknown: 1, items: [] };
                }
                const {
                  search = '',
                  offset = 0,
                  limit = 24,
                  installation,
                  revision,
                  sort = 'title',
                  descending,
                } = args.query;
                const items = maps
                  .filter(
                    (m) =>
                      (!revision || m.revision === revision) &&
                      (!installation || m.installations.includes(installation)) &&
                      [m.title, m.artist, m.mapper, m.difficulty]
                        .join(' ')
                        .toLowerCase()
                        .includes(search.toLowerCase()),
                  )
                  .sort((a, b) => (descending ? -1 : 1) * a[sort].localeCompare(b[sort]));
                return { total: items.length, items: items.slice(offset, offset + limit) };
              }
              case 'music_track':
                sessionStorage.track = args.id;
                return silence();
              case 'viewer_beatmap': {
                const map = maps.find((row) => row.revision === args.hash);
                if (!map) throw Error('Unexpected revision');
                sessionStorage.preview = args.hash;
                return {
                  ...beatmap,
                  title: map.title,
                  artist: map.artist,
                  version: map.difficulty,
                  creator: map.mapper,
                };
              }
              case 'viewer_media':
                return args.kind === 'audio' ? silence() : cover(args.hash);
              case 'viewer_installed_skins':
                return { skins: [], unavailable: 0 };
              case 'viewer_attempts':
              case 'viewer_waveform':
                return [];
              case 'viewer_search':
                return { rows: [], next: null, unavailable: false };
              case 'viewer_health_curve':
                return { initial: 1, points: [] };
              case 'viewer_ranked_status':
                return null;
              case 'collection_manager': {
                const r = args.request;
                const versions = readHistory();
                const current = versions[0]!;
                switch (r.op) {
                  case 'guard':
                    if (r.dirty && sessionStorage.delay) {
                      sessionStorage.requested = 'yes';
                      while (sessionStorage.delay)
                        await new Promise((resolve) => setTimeout(resolve, 10));
                    }
                    sessionStorage.dirty = String(r.dirty);
                    return;
                  case 'downloadMaps': {
                    const hashes = r.hashes;
                    if (hashes.length > 32 || new Set(hashes).size !== hashes.length)
                      throw Error('Expected distinct revisions in a bounded batch.');
                    sessionStorage.requestedMaps = JSON.stringify(hashes);
                    if (sessionStorage.noMirrors) throw Error('No beatmap mirrors enabled.');
                    if (sessionStorage.dismissFolder) return null;
                    while (sessionStorage.delayDownload && !sessionStorage.stopDownload)
                      await new Promise((resolve) => setTimeout(resolve, 10));
                    return hashes.map((hash) => ({
                      hash,
                      set: 55,
                      phase: hash.startsWith('7f2a91')
                        ? 'saved'
                        : sessionStorage.stopDownload
                          ? 'stopped'
                          : 'failed',
                      detail: hash.startsWith('7f2a91')
                        ? 'mapset-55-test.osz'
                        : 'Exact revision unavailable.',
                    }));
                  }
                  case 'downloadProgress':
                    return (JSON.parse(sessionStorage.requestedMaps) as string[]).map((hash) => ({
                      hash,
                      set: 55,
                      phase: 'verifying',
                      detail: '',
                    }));
                  case 'cancelDownload':
                    sessionStorage.stopDownload = 'yes';
                    return;
                  case 'exportOsdb':
                    sessionStorage.exported = JSON.stringify([r.id, r.version]);
                    return 'collection-test.osdb';
                  case 'previewOsdb':
                    if (sessionStorage.waitForCancel) {
                      while (sessionStorage.waitForCancel)
                        await new Promise((resolve) => setTimeout(resolve, 10));
                      return null;
                    }
                    if (sessionStorage.corrupt) throw Error('Damaged .osdb file.');
                    return [
                      { name: 'Night drive', hashes: saved },
                      { name: 'Night drive', hashes: [] },
                    ];
                  case 'cancelOsdb':
                    sessionStorage.removeItem('waitForCancel');
                    return;
                  case 'createFromHashes':
                    if (sessionStorage.failSave) throw Error('Check free space.');
                    sessionStorage.imported = JSON.stringify(r);
                    return {
                      version: {
                        ...first.version,
                        id: 'portable',
                        name: r.name,
                        count: r.hashes.length,
                        origin: 'Toolbox',
                        source: '',
                      },
                      hashes: r.hashes,
                    };
                  case 'maps':
                    while (sessionStorage.delayDetails && sessionStorage.imported)
                      await new Promise((resolve) => setTimeout(resolve, 10));
                    if (sessionStorage.reappeared && r.hashes.includes(sessionStorage.reappeared)) {
                      maps.push({
                        ...maps[0]!,
                        revision: sessionStorage.reappeared,
                        title: 'Found again',
                      });
                      delete sessionStorage.reappeared;
                    }
                    return maps.filter((m) => r.hashes.includes(m.revision));
                  case 'list':
                    if (sessionStorage.noCopies) return [];
                    return sessionStorage.extra
                      ? [current.version, JSON.parse(sessionStorage.extra).version]
                      : [current.version];
                  case 'history':
                    return versions.map((c) => c.version);
                  case 'read':
                    if (r.id === 'extra') return JSON.parse(sessionStorage.extra);
                    return versions.find((c) => c.version.version === r.version);
                  case 'page':
                  case 'create':
                    if (r.id !== source.id || r.revision !== source.revision)
                      throw Error('Source changed');
                    if (r.op === 'page')
                      return {
                        source: first.version.source,
                        name: source.name,
                        origin: first.version.origin,
                        hashes: saved.slice(r.offset, r.offset + 500),
                        total: saved.length,
                      };
                    if (sessionStorage.stale)
                      throw Error('Source changed. Preview the collection again.');
                    sessionStorage.created = r.name;
                    return { ...first, version: { ...first.version, id: 'copy', name: r.name } };
                  case 'save':
                  case 'restore': {
                    if (r.id !== current.version.id || r.expected !== current.version.version)
                      throw Error('Stale version');
                    if (sessionStorage.failSave) throw Error('Backup failed. Check free space.');
                    const old = versions.find((c) => c.version.version === r.version);
                    const hashes = r.op === 'restore' ? old!.hashes : r.hashes;
                    const version: Version = {
                      ...current.version,
                      version: r.expected + 1,
                      name: old?.version.name ?? r.name,
                      count: hashes.length,
                      savedAt: Date.now(),
                    };
                    const next = { version, hashes };
                    sessionStorage.history = JSON.stringify([next, ...versions]);
                    return next;
                  }
                  default:
                    throw Error('Unexpected copy operation ' + r.op);
                }
              }
              default:
                return null;
            }
          },
        },
      });
    },
    { beatmap: recording().beatmap, saved: hashes, kite, japanese },
  );
  await page.goto(url);
  await expect(button(page, 'Select 6 · Blue Hour')).toBeVisible();
}

async function capture(page: Page, name: string) {
  if (!captures) return;
  await page.evaluate(async () => {
    await document.fonts.ready;
    await Promise.all(Array.from(document.images, (img) => img.decode().catch(() => {})));
  });
  await page.screenshot({
    path: captures + '/toolbox-' + name + '.png',
    animations: 'disabled',
  });
}

test('Japanese titles filter original collection positions without editing entries', async ({
  page,
}) => {
  await open(page, saved, true);
  const search = page.getByLabel('Find an entry', { exact: true });
  for (const term of ['夜の歌', 'yorunouta', '夜 uta', 'night song']) {
    await search.fill(term);
    await expect(button(page, 'Select 4 · 夜の歌')).toBeVisible();
    await expect(button(page, 'Select 1 · Blue Hour')).toHaveCount(0);
  }
  await page.evaluate(() =>
    window.dispatchEvent(
      new StorageEvent('storage', {
        key: 'osu-toolbox.japanese-song-titles',
        newValue: 'estimated',
      }),
    ),
  );
  await expect(button(page, 'Select 4 · yoru no uta')).toBeVisible();
  await expect(search).toHaveValue('night song');
  await expect(button(page, 'Play song · Entry 4 · yoru no uta · Hard')).toBeVisible();
  expect(await guard(page)).not.toBe('true');
});

test('toolbox · return to new copies and keep edits when another app saves', async ({ page }) => {
  await open(page);
  const leave = page.getByRole('link', { name: 'Back to Toolbox' });
  const enter = page.getByRole('link', { name: 'Open Collection Manager' });
  const extra = page.getByRole('button', { name: /^Warmup/ });
  await leave.click();
  await page.evaluate(
    ({ saved, kite }) => {
      const version = {
        id: 'night',
        version: 2,
        name: 'Night drive',
        count: 7,
        savedAt: Date.now(),
        origin: 'Toolbox',
        source: '',
        collection: '',
        revision: '',
      };
      sessionStorage.history = JSON.stringify([{ version, hashes: [...saved, kite] }]);
      sessionStorage.extra = JSON.stringify({
        version: { ...version, id: 'extra', name: 'Warmup', version: 1, count: 1 },
        hashes: [kite],
      });
    },
    { saved, kite },
  );
  await enter.click();
  await expect(extra).toBeVisible();
  await expect(button(page, 'Select 7 · Kitefall')).toBeVisible();
  await button(page, 'Select 7 · Kitefall').click();
  await button(page, 'Remove').click();
  await expect.poll(() => guard(page)).toBe('true');
  await leave.click();
  await page.evaluate(
    ({ edited }) => {
      const [current] = JSON.parse(sessionStorage.history) as Copy[];
      sessionStorage.history = JSON.stringify([
        { version: { ...current!.version, version: 3 }, hashes: edited },
        current,
      ]);
    },
    { edited },
  );
  await enter.click();
  await expect(page.getByText(/Version 3 is available/)).toBeVisible();
  await expect(button(page, 'Select 7 · Kitefall')).toHaveCount(0);
  await extra.click();
  await expect(button(page, 'Select 1 · Kitefall')).toBeVisible();
  await page.getByRole('button', { name: /^Night drive/ }).click();
  await expect(button(page, 'Undo')).toBeEnabled();
  await button(page, 'Discard and reload…').click();
  await button(page, 'Discard changes').click();
  await expect(button(page, 'Select 7 · Kitefall')).toBeVisible();
  await expect.poll(() => guard(page)).toBe('false');
  await expect(page.getByText(/Version 3 is available/)).toHaveCount(0);
  expect(await page.evaluate(() => sessionStorage.changes)).toBeUndefined();
  await page.evaluate(() => {
    sessionStorage.removeItem('extra');
    window.dispatchEvent(new Event('toolbox-copies-changed'));
  });
  await expect(extra).toHaveCount(0);
  await page.evaluate(() => {
    sessionStorage.noCopies = 'yes';
    window.dispatchEvent(new Event('focus'));
  });
  await expect(page.getByText('This copy is no longer available.')).toBeVisible();
  await expect(page.getByRole('button', { name: /^Night drive/ })).toHaveCount(0);
});

test('replace one filtered missing occurrence and recheck the draft', async ({ page }) => {
  const other = '0'.repeat(32);
  await open(page, [...saved, missing, other]);
  const sort = page.getByLabel('Sort collection', { exact: true });
  await sort.selectOption('order');
  await button(page, 'Select 1 · Blue Hour').click();
  await button(page, 'Down').click();
  await button(page, 'Ascending').click();
  const filter = button(page, 'Missing only · 3');
  await filter.press('Space');
  const find = page.getByLabel('Find an entry', { exact: true });
  await find.fill('7f2a91');
  const target = button(page, 'Select 7 · Missing difficulty');
  await target.click();
  await expect(button(page, 'Up')).toBeDisabled();
  await expect(button(page, 'Select 8 · Missing difficulty')).toHaveCount(0);
  await capture(page, 'filtered');
  const replace = button(page, 'Replace…');
  await replace.click();
  const choose = button(page, 'Choose Kitefall');
  await choose.click();
  const dialog = page.getByRole('dialog', { name: 'Replace entry 7?' });
  await expect(dialog).toContainText(missing);
  await expect(dialog).toContainText(kite);
  await capture(page, 'confirm');
  await page.keyboard.press('Escape');
  await expect(choose).toBeFocused();
  await button(page, 'Back to copy').click();
  await expect(target).toBeFocused();
  await expect(find).toHaveValue('7f2a91');
  await expect(filter).toHaveAttribute('aria-pressed', 'true');
  async function confirm() {
    await replace.click();
    await choose.click();
    await button(page, 'Replace entry').click();
    await expect(button(page, 'Missing only · 2')).toBeVisible();
    await expect(target).toHaveCount(0);
    await expect(button(page, 'Select 3 · Missing difficulty')).toBeVisible();
  }
  await confirm();
  await capture(page, 'replaced');
  await button(page, 'Undo').click();
  await expect(target).toBeFocused();
  await expect(page.getByText(/Replaced entry 7 with/)).toHaveCount(0);
  await expect(find).toHaveValue('7f2a91');
  await expect(button(page, 'Descending')).toBeVisible();
  await confirm();
  await button(page, 'Game collections').click();
  await page.evaluate((hash) => (sessionStorage.installed = hash), missing);
  await button(page, 'Refresh all sources').click();
  await expect(page.getByText('Library refreshed.')).toBeVisible();
  await page
    .getByRole('button', { name: /Night drive/ })
    .first()
    .click();
  await expect(button(page, 'Missing only · 1')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByText('No entries match')).toBeVisible();
  await find.fill('');
  await expect(button(page, 'Select 8 · Missing difficulty')).toBeVisible();
  await button(page, 'Missing only · 1').click();
  await expect(button(page, 'Select 3 · Found again')).toBeVisible();
  await expect(button(page, 'Select 7 · Kitefall')).toBeVisible();
  await capture(page, 'rechecked');
  await button(page, 'Save local copy').click();
  await expect
    .poll(() => page.evaluate(() => JSON.parse(sessionStorage.history || '[]')[0]?.hashes))
    .toEqual([paper, blue, missing, west, hard, blue, kite, other]);
});

test('stop replacement when the original reappears', async ({ page }) => {
  await open(page);
  await button(page, 'Missing only · 1').click();
  await button(page, 'Select 3 · Missing difficulty').click();
  await button(page, 'Replace…').click();
  await button(page, 'Choose Kitefall').click();
  await button(page, 'Cancel').click();
  await expect(button(page, 'Choose Kitefall')).toBeFocused();
  await button(page, 'Choose Kitefall').click();
  await page.evaluate((hash) => (sessionStorage.reappeared = hash), missing);
  await button(page, 'Replace entry').click();
  await expect(page.getByText(/original revision is now installed/)).toBeVisible();
  await button(page, 'Back to copy').click();
  await expect(button(page, 'Missing only · 0')).toBeFocused();
  await expect(page.getByText('No missing difficulties')).toBeVisible();
  await button(page, 'Missing only · 0').click();
  await expect(button(page, 'Select 3 · Found again')).toBeVisible();
  await expect(button(page, 'Undo')).toBeDisabled();
  await expect(button(page, 'Collapse Paper Planets')).toBeVisible();
});
test('ID list keeps pinned revisions, repeats and missing rows through a recheck', async ({
  page,
}) => {
  await open(page);
  await button(page, 'Backups & restore').click();
  const trigger = button(page, 'Import ID list');
  await trigger.press('Enter');
  const editor = page.getByLabel('Difficulty IDs', { exact: true });
  await expect(editor).toBeFocused();
  const check = button(page, 'Check installation');
  const create = button(page, 'Create new Toolbox copy');
  const text = ['1', '2 ' + paper, '3', '4', '1,' + missing.toUpperCase(), '1'].join('\n');
  await page
    .locator('input[accept=".txt,.csv,.tsv"]')
    .setInputFiles({ name: 'list.csv', mimeType: 'text/csv', buffer: Buffer.from(text) });
  await expect(editor).toHaveValue(text);
  await check.click();
  await expect(page.getByText('6 entries · 2 repeated IDs · 3 unresolved')).toBeVisible();
  await expect(page.getByText('2 entries need an MD5, starting at line 3')).toBeVisible();
  await expect(page.getByText(/Exact MD5 match .*No audio/)).toBeVisible();
  await expect(page.getByText(/Line 3 · ID 3 · ID missing/)).toBeVisible();
  await expect(page.getByText(/Line 4 · ID 4 · Ambiguous ID/)).toBeVisible();
  await expect(page.getByText(/Supplied revision unavailable/)).toBeVisible();
  await expect(create).toBeDisabled();
  await capture(page, 'id-preview');
  await button(page, 'Edit list').press('Enter');
  await expect(editor).toBeFocused();
  const pinned = text.replace('\n3\n4\n', '\n3 ' + missing + '\n4 ' + west + '\n');
  await editor.fill(pinned);
  await check.click();
  await page.getByLabel('Check against').selectOption('lazer 2');
  await expect(create).toHaveCount(0);
  await check.click();
  await expect(page.getByText(/Line 1 · ID 1 · Local ID match · Kitefall/)).toBeVisible();
  await page.getByLabel('Check against').selectOption('stable 1');
  await check.click();
  const field = page.getByLabel('New copy name');
  await field.fill('Pinned');
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Collection Manager' }).click();
  await expect(field).toHaveValue('Pinned');
  await page.evaluate(() => {
    sessionStorage.newRevision = 'true';
  });
  await create.click();
  await expect(page.getByText(/Matches changed/)).toBeVisible();
  expect(await page.evaluate(() => sessionStorage.imported)).toBeUndefined();
  await create.click();
  await expect(page.getByText(/New Toolbox copy created/)).toBeVisible();
  expect(await page.evaluate(() => JSON.parse(sessionStorage.imported))).toMatchObject({
    name: 'Pinned',
    hashes: [kite, paper, missing, west, missing, kite],
  });
});

test('ID list cancels pending batches and the final recheck before saving', async ({ page }) => {
  await open(page);
  await button(page, 'Backups & restore').click();
  await button(page, 'Import ID list').click();
  const editor = page.getByLabel('Difficulty IDs', { exact: true });
  const check = button(page, 'Check installation');
  const create = button(page, 'Create new Toolbox copy');
  const cancel = button(page, 'Cancel');
  const hashes = Array.from({ length: 101 }, (_, i) => (i + 1).toString(16).padStart(32, '0'));
  const text = hashes.map((hash, i) => i + 10 + ' ' + hash).join('\n');
  await editor.fill(text);

  const stop = async (batch: number, response: string) => {
    await page.evaluate((n) => {
      sessionStorage.pauseAt = String(n);
      sessionStorage.batches = '0';
      delete sessionStorage.resume;
    }, batch);
    await (batch === 2 ? check : create).click();
    const calls = () => page.evaluate(() => Number(sessionStorage.batches));
    await expect.poll(calls).toBe(batch);
    await cancel.press('Enter');
    await page.evaluate((value) => {
      sessionStorage.resume = value;
    }, response);
    await expect(page.getByText(/ID check cancelled/)).toBeVisible();
    expect(await calls()).toBe(batch);
    expect(await page.evaluate(() => sessionStorage.imported)).toBeUndefined();
    await page.evaluate(() => {
      delete sessionStorage.pauseAt;
    });
  };
  await stop(2, 'error');
  await expect(editor).toHaveValue(text);
  await expect(editor).toBeFocused();
  await check.click();
  const field = page.getByLabel('New copy name');
  await field.fill('After retry');
  await button(page, 'Next page').click();
  await stop(4, 'success');
  await expect(field).toBeFocused();
  await expect(field).toHaveValue('After retry');
  await expect(page.getByText(/Line 21 · ID 30 ·/)).toBeVisible();

  await page.evaluate(() => {
    sessionStorage.delayDetails = 'yes';
  });
  await create.click();
  await expect(page.getByText(/Copy saved. Loading map details/)).toBeVisible();
  await cancel.click();
  await page.evaluate(() => {
    delete sessionStorage.delayDetails;
  });
  await expect(page.getByText(/New Toolbox copy created. Map details stopped/)).toBeVisible();
  expect(await page.evaluate(() => JSON.parse(sessionStorage.imported))).toMatchObject({
    name: 'After retry',
    hashes,
  });
});

test('ID list rejects invalid and incomplete batches without saving partial copies', async ({
  page,
}) => {
  await open(page);
  await button(page, 'Backups & restore').click();
  const trigger = button(page, 'Import ID list');
  await trigger.click();
  const editor = page.getByLabel('Difficulty IDs', { exact: true });
  const check = button(page, 'Check installation');
  await editor.fill('1\n4294967296');
  await check.click();
  await expect(page.getByText(/Line 2 needs/)).toBeVisible();
  const text = [...Array.from({ length: 33 }, (_, i) => i + 1), 1].join('\n');
  await editor.fill(text);
  await page.evaluate(() => {
    sessionStorage.failBatch = 'yes';
  });
  await check.click();
  await expect(page.getByText(/Installation offline/)).toBeVisible();
  await expect(editor).toHaveValue(text);
  expect(await page.evaluate(() => sessionStorage.imported)).toBeUndefined();
  await page.evaluate(() => sessionStorage.removeItem('failBatch'));
  await check.click();
  await expect(page.getByText('34 entries · 1 repeated ID · 2 unresolved')).toBeVisible();
  await button(page, 'Cancel import').click();
  await expect(trigger).toBeFocused();
});

test('missing downloads preserve filtered dirty copies and require an installed exact match', async ({
  page,
}) => {
  const old = 'f'.repeat(32);
  await open(page, [...saved, missing, old]);
  await page.getByLabel('Sort collection', { exact: true }).selectOption('order');
  await button(page, 'Select 1 · Blue Hour').click();
  await button(page, 'Down').click();
  const filter = button(page, 'Missing only · 3');
  await filter.click();
  const search = page.getByLabel('Find an entry', { exact: true });
  await search.fill('7f2a91');
  const trigger = button(page, 'Download missing maps');
  const start = button(page, 'Choose folder & download · 2');
  await trigger.press('Enter');
  await expect(page.getByText('3 missing entries · 2 distinct revisions')).toBeVisible();
  await expect(page.getByText(/Unknown MD5s go to the shared osu!/)).toBeVisible();
  await capture(page, 'download');
  await page.evaluate(() => {
    sessionStorage.noMirrors = '1';
  });
  await start.click();
  await expect(page.getByText(/No beatmap mirrors enabled/)).toBeVisible();
  await expect(button(page, 'Undo')).toBeEnabled();
  await button(page, 'Dismiss').click();
  await page.evaluate(() => {
    delete sessionStorage.noMirrors;
    sessionStorage.dismissFolder = 'yes';
  });
  await trigger.click();
  await start.click();
  await expect(page.getByText(/Download cancelled/)).toBeVisible();
  await expect(trigger).toBeFocused();
  await page.evaluate(() => {
    delete sessionStorage.dismissFolder;
    sessionStorage.delayDownload = 'yes';
  });
  await trigger.click();
  await start.click();
  await expect(page.getByText('Checking exact revision · Set 55')).toHaveCount(2);
  expect(await page.evaluate(() => JSON.parse(sessionStorage.requestedMaps))).toEqual([
    missing,
    old,
  ]);
  await button(page, 'Cancel').press('Enter');
  await expect(page.getByText(/Download stopped/)).toBeVisible();
  await expect(page.getByText(/Saved · Awaiting import/)).toHaveCount(2);
  await expect(filter).toBeVisible();
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Collection Manager' }).click();
  await expect(search).toHaveValue('7f2a91');
  await page.evaluate(() => {
    delete sessionStorage.stopDownload;
    delete sessionStorage.delayDownload;
  });
  await trigger.click();
  await button(page, 'Retry failed or stopped · 1').click();
  await expect(page.getByText(/Inspect a missing entry for details/)).toBeVisible();
  expect(await page.evaluate(() => JSON.parse(sessionStorage.requestedMaps))).toEqual([old]);
  await expect(button(page, 'Undo')).toBeEnabled();
  await button(page, 'Save local copy').click();
  await expect(page.getByText(/Saved local copy/)).toBeVisible();
  await expect(page.getByText(/Saved · Awaiting import/)).toHaveCount(2);
  await button(page, 'Refresh & recheck').click();
  await expect(page.getByText(/0 recovered · 3 missing/)).toBeVisible();
  await button(page, 'Inspect entry 3').click();
  await expect(page.getByText('mapset-55-test.osz')).toBeVisible();
  await expect(button(page, 'Choose folder & retry this map')).toBeEnabled();
  await page.keyboard.press('Escape');
  await page.evaluate((hash) => {
    sessionStorage.installed = hash;
  }, missing);
  await button(page, 'Refresh & recheck').click();
  await expect(page.getByText(/2 recovered · 1 missing in this copy/)).toBeVisible();
  await search.fill('');
  await button(page, 'Inspect entry 8').click();
  await expect(page.getByText('Exact revision unavailable.')).toBeVisible();
  await button(page, 'Choose folder & retry this map').click();
  await expect(page.getByText(/Inspect a missing entry for details/)).toBeVisible();
  await expect(button(page, 'Missing only · 1')).toBeVisible();
  expect(await guard(page)).toBe('false');
});

test('Refresh & recheck counts each recovered occurrence in a filtered draft and keeps Undo', async ({
  page,
}) => {
  await open(page, [...saved, missing]);
  await page.getByLabel('Sort collection', { exact: true }).selectOption('order');
  await button(page, 'Select 1 · Blue Hour').click();
  await button(page, 'Down').click();
  await button(page, 'Missing only · 2').click();
  await page.getByLabel('Find an entry', { exact: true }).fill('7f2a91');
  await page.evaluate((hash) => {
    sessionStorage.installed = hash;
  }, missing);
  await button(page, 'Refresh & recheck').click();
  await expect(page.getByText(/2 recovered · 0 missing in this copy/)).toBeVisible();
  await expect(page.getByText('No missing difficulties')).toBeVisible();
  await expect(button(page, 'Undo')).toBeEnabled();
  await button(page, 'Undo').click();
  await expect(button(page, 'Missing only · 0')).toBeVisible();
});

test('first backup can create an empty copy', async ({ page }) => {
  await open(page);
  await page.evaluate(() => {
    sessionStorage.noCopies = 'yes';
    sessionStorage.corrupt = 'yes';
  });
  await page.reload();
  await button(page, 'Backups & restore').click();
  await button(page, 'Import backup').click();
  await button(page, 'Dismiss').click();
  await page.evaluate(() => sessionStorage.removeItem('corrupt'));
  await button(page, 'Import backup').click();
  await button(page, 'Collection in backup').click();
  await page.getByRole('button', { name: /2 · Night drive/ }).click();
  await expect(page.getByText('This collection has no entries.')).toBeVisible();
  await button(page, 'Create new Toolbox copy').click();
  await expect(page.getByText(/New Toolbox copy created/)).toBeVisible();
  expect(await page.evaluate(() => sessionStorage.changes)).toBe('1');
  expect(await page.evaluate(() => JSON.parse(sessionStorage.imported).hashes)).toEqual([]);
});
for (const colorScheme of ['light', 'dark'] as const) {
  test(colorScheme + ' · portable backups preserve ordered occurrences', async ({ page }) => {
    await open(page);
    await page.emulateMedia({ colorScheme });
    await button(page, 'Select 6 · Blue Hour').click();
    await button(page, 'Remove').click();
    await button(page, 'Save local copy').click();
    await button(page, 'Copy history').click();
    const exportOld = button(page, 'Export .osdb · Version 1');
    await exportOld.press('Enter');
    await expect(page.getByRole('dialog')).toContainText('6 MD5 hashes');
    await expect(page.getByRole('dialog')).toContainText('remove repeats');
    await capture(page, colorScheme + '-export');
    await page.keyboard.press('Escape');
    await expect(exportOld).toBeFocused();
    expect(await page.evaluate(() => sessionStorage.exported)).toBeUndefined();
    await page.setViewportSize({ width: 510, height: 780 });
    await exportOld.click();
    await expect(button(page, 'Choose folder')).toBeInViewport();
    await capture(page, colorScheme + '-export-compact');
    await page.setViewportSize({ width: 1440, height: 960 });
    await button(page, 'Choose folder').click();
    await expect(page.getByText(/Backup saved as/)).toBeVisible();
    expect(await page.evaluate(() => JSON.parse(sessionStorage.exported))).toEqual(['night', 1]);
    const pick = button(page, 'Import backup');
    await page.evaluate(() => {
      sessionStorage.waitForCancel = 'yes';
    });
    await pick.click();
    await button(page, 'Cancel').click();
    await expect(pick).toBeEnabled();
    await page.evaluate(() => {
      sessionStorage.corrupt = 'yes';
    });
    await pick.click();
    await expect(page.getByText('Damaged .osdb file.')).toBeVisible();
    await page.evaluate(() => sessionStorage.removeItem('corrupt'));
    await pick.press('Enter');
    const field = page.getByLabel('New copy name');
    await expect(field).toBeFocused();
    await expect(
      page.getByText('6 entries · 1 repeat · 1 unresolved', { exact: true }),
    ).toBeVisible();
    await expect(page.getByText(/5 installed · 1 missing/)).toBeVisible();
    await capture(page, colorScheme + '-import');
    await button(page, 'Collection in backup').click();
    await page.getByRole('button', { name: /2 · Night drive/ }).click();
    await expect(page.getByText('This collection has no entries.')).toBeVisible();
    await button(page, 'Cancel import').click();
    await expect(pick).toBeFocused();
    expect(await page.evaluate(() => sessionStorage.imported)).toBeUndefined();
    await page.setViewportSize({ width: 510, height: 780 });
    await pick.click();
    await expect(field).toBeFocused();
    await capture(page, colorScheme + '-import-compact');
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
      510,
    );
    const create = button(page, 'Create new Toolbox copy');
    await field.fill(' ');
    await expect(create).toBeDisabled();
    await field.fill('Night drive');
    await page.evaluate(() => {
      sessionStorage.failSave = 'yes';
    });
    await create.click();
    await expect(page.getByText('Check free space.')).toBeVisible();
    await expect(field).toHaveValue('Night drive');
    await page.evaluate(() => sessionStorage.removeItem('failSave'));
    await create.click();
    await expect(page.getByText(/New Toolbox copy created/)).toBeVisible();
    expect(await page.evaluate(() => JSON.parse(sessionStorage.imported))).toEqual({
      op: 'createFromHashes',
      name: 'Night drive',
      hashes: saved,
    });
    await expect(button(page, 'Select 6 · Blue Hour')).toBeVisible();
  });
}
test('toolbox · installed map picker scopes base comparisons without changing the draft', async ({
  page,
}) => {
  await open(page);
  await button(page, 'Add beatmap').click();
  const query = page.getByLabel('Search beatmaps', { exact: true });
  await query.fill('Glass sr>=5 ar<10');
  await expect(page.getByText(/2 skipped for missing base/)).toBeVisible();
  await expect(button(page, 'Add Glass Ocean')).toBeVisible();
  await page.getByLabel('Sort beatmaps', { exact: true }).selectOption('artist');
  await expect
    .poll(() => page.evaluate(() => JSON.parse(sessionStorage.basePicker)))
    .toMatchObject({
      search: 'Glass',
      comparisons: [
        { field: 'stars', operator: '>=', value: 5 },
        { field: 'ar', operator: '<', value: 10 },
      ],
      sort: 'artist',
      offset: 0,
    });
  await query.fill('stars!=5');
  await expect(page.getByText(/1 skipped for missing base/)).toBeVisible();
  await expect(button(page, 'Add Glass Ocean')).toHaveCount(0);
  await query.clear();
  await expect(button(page, 'Add Glass Ocean')).toBeEnabled();
  await expect(page.getByText(/skipped for missing base/)).toHaveCount(0);
  await expect(button(page, 'Select 6 · Blue Hour')).toBeVisible();
});

test('collect, play, preview and recover exact revisions', async ({ page }) => {
  await open(page);
  const select = (position: number, title: string) =>
    button(page, 'Select ' + position + ' · ' + title);
  const paperToggle = button(page, 'Collapse Paper Planets');
  const paperExpand = button(page, 'Expand Paper Planets');
  const sort = page.getByLabel('Sort collection', { exact: true });
  const versions = () =>
    page.evaluate(() =>
      (JSON.parse(sessionStorage.history || '[]') as Copy[]).map((copy) => copy.hashes),
    );
  await expect(button(page, 'Collapse Blue Hour')).toHaveCount(0);
  await expect(select(2, 'Paper Planets')).toBeVisible();
  await expect(select(5, 'Paper Planets')).toBeVisible();
  await paperToggle.press('Space');
  await expect(paperExpand).toBeFocused();
  await expect(paperExpand).toHaveAttribute('aria-expanded', 'false');
  await expect(select(5, 'Paper Planets')).toHaveCount(0);
  await paperExpand.press('Enter');
  await expect(select(5, 'Paper Planets')).toBeVisible();

  await expect(sort).toHaveValue('grouped');
  await expect(page.getByRole('button', { name: /^Select / }).nth(2)).toHaveAccessibleName(
    'Select 5 · Paper Planets',
  );
  await capture(page, 'first-open');
  await sort.selectOption('order');
  await expect(page.getByRole('button', { name: /^Select / }).nth(2)).toHaveAccessibleName(
    'Select 3 · Missing difficulty',
  );
  await select(6, 'Blue Hour').click();
  await button(page, 'Move to…').click();
  await page.getByLabel('New position').fill('2');
  await button(page, 'Move entry').click();
  await expect(select(2, 'Blue Hour')).toBeVisible();
  await expect(select(3, 'Paper Planets')).toBeVisible();
  expect(await guard(page)).toBe('true');
  await capture(page, 'order');
  await sort.selectOption('title');
  await button(page, 'Ascending').click();
  await expect(button(page, 'Descending')).toBeVisible();
  await expect(page.getByRole('button', { name: /^Select / }).first()).toHaveAccessibleName(
    'Select 5 · Westbound',
  );
  const displayed = page.getByRole('button', { name: /^Select / });
  await expect(displayed.nth(1)).toHaveAccessibleName('Select 6 · Paper Planets');
  await expect(displayed.nth(2)).toHaveAccessibleName('Select 3 · Paper Planets');
  await button(page, 'Descending').click();
  await sort.selectOption('grouped');
  await button(page, 'Add beatmap').click();
  const search = page.getByLabel('Search beatmaps', { exact: true });
  const browseSort = page.getByLabel('Sort beatmaps', { exact: true });
  const results = page.getByRole('region', { name: 'Installed beatmaps' });
  await expect(search).toBeFocused();
  await expect(select(3, 'Paper Planets')).toBeVisible();
  const firstResult = results.getByRole('button', { name: /^Preview map/ }).first();
  await expect(firstResult).toHaveAccessibleName('Preview map · Amber Sky');
  await browseSort.selectOption('artist');
  await expect(firstResult).toHaveAccessibleName('Preview map · Glass Ocean');
  await button(page, 'Ascending').click();
  await expect(button(page, 'Descending')).toBeVisible();
  await expect(firstResult).toHaveAccessibleName('Preview map · City Lights');
  await button(page, 'Descending').click();
  await browseSort.selectOption('title');
  await expect(firstResult).toHaveAccessibleName('Preview map · Amber Sky');
  await expect(page.getByRole('button', { name: /^Add Paper Planets · Extra/ })).toHaveCount(1);
  await expect(page.getByRole('button', { name: /^Add Paper Planets · Hard/ })).toHaveCount(1);
  await capture(page, 'browse');
  await page.setViewportSize({ width: 510, height: 780 });
  await search.scrollIntoViewIfNeeded();
  await expect(results).toBeInViewport();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(510);
  await capture(page, 'compact-search');
  await page.setViewportSize({ width: 1440, height: 960 });
  await browseSort.selectOption('difficulty');
  await search.fill('i');
  await expect(button(page, 'Add Westbound')).toHaveCount(0);
  await page.setViewportSize({ width: 920, height: 540 });
  // Wait for filtered rows and the compact layout before fixing the scroll position.
  await expect(button(page, 'Play song · Kitefall')).toBeVisible();
  await expect(button(page, 'Open navigation')).toBeVisible();
  const browseTop = 320;
  await page.evaluate((top) => {
    // Reproduce Back before the browser dispatches the next frame's scroll event.
    const holdScroll = (event: Event) => event.stopImmediatePropagation();
    window.addEventListener('scroll', holdScroll, true);
    window.addEventListener(
      'popstate',
      () => window.removeEventListener('scroll', holdScroll, true),
      {
        once: true,
      },
    );
    window.scrollTo(0, top);
  }, browseTop);
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(browseTop);
  await page.goBack();
  await expect(button(page, 'Add beatmap')).toBeVisible();
  await expect(sort).toHaveValue('grouped');
  await page.goForward();
  await expect(search).toHaveValue('i');
  await expect(browseSort).toHaveValue('difficulty');
  await expect(button(page, 'Preview map · Kitefall')).toBeVisible();
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(browseTop);
  await page.setViewportSize({ width: 1440, height: 960 });
  await expect(button(page, 'Add Westbound')).toHaveCount(0);
  await button(page, 'Play song · Kitefall').click();
  await expect(button(page, 'Pause audio')).toBeVisible();
  await capture(page, 'playing');
  await expect(page.getByRole('region', { name: 'Music player' })).toContainText('Kitefall');
  expect(await page.evaluate(() => sessionStorage.track)).toBe(kite);
  await button(page, 'Pause song · Kitefall').click();
  const preview = button(page, 'Preview map · Kitefall');
  await preview.scrollIntoViewIfNeeded();
  const position = await page.evaluate(() => window.scrollY);
  await preview.click();
  await expect(page.getByText(/Auto preview · Generated inputs/).first()).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Kitefall [Expert]' })).toBeVisible();
  expect(await guard(page)).toBe('true');
  expect(await page.evaluate(() => sessionStorage.preview)).toBe(kite);
  await capture(page, 'auto');
  await button(page, 'Back to Collection Manager').click();
  await expect(search).toHaveValue('i');
  await expect(browseSort).toHaveValue('difficulty');
  await expect(preview).toBeFocused();
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(position);
  await expect(button(page, 'Add Westbound')).toHaveCount(0);
  await paperToggle.click();
  const add = button(page, 'Add Kitefall');
  await add.evaluate((node) => node.scrollIntoView({ block: 'center' }));
  const sideTop = () =>
    add.evaluate((element) => element.closest('article')!.parentElement!.scrollTop);
  const right = await sideTop();
  expect(right).toBeGreaterThan(0);
  await add.click();
  await expect(paperExpand).toBeVisible();
  await expect(search).toHaveValue('i');
  await expect.poll(sideTop).toBe(right);
  await expect(add).toBeFocused();
  await expect(select(7, 'Kitefall')).toBeVisible();
  await expect(select(2, 'Blue Hour')).toBeVisible();
  await expect(select(7, 'Kitefall')).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'Play song · Entry 2 · Blue Hour · Insane').click();
  await expect.poll(() => page.evaluate(() => sessionStorage.track)).toBe(blue);
  const fromCopy = button(page, 'Preview map · Entry 2 · Blue Hour · Insane');
  await fromCopy.click();
  await expect(page.getByRole('heading', { name: 'Blue Hour [Insane]' })).toBeVisible();
  expect(await page.evaluate(() => sessionStorage.preview)).toBe(blue);
  await button(page, 'Back to Collection Manager').click();
  await expect(fromCopy).toBeFocused();
  await expect(paperExpand).toBeVisible();
  await expect.poll(sideTop).toBe(right);
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await expect(page.getByRole('link', { name: 'Open Collection Manager' })).toBeVisible();
  expect(await guard(page)).toBe('true');
  await page.getByRole('link', { name: 'Open Collection Manager' }).click();
  await expect(select(7, 'Kitefall')).toHaveAttribute('aria-pressed', 'true');
  await expect(search).toHaveValue('i');
  await expect(browseSort).toHaveValue('difficulty');
  await expect.poll(sideTop).toBe(right);
  await paperExpand.click();
  await button(page, 'Review changes').click();
  await expect(button(page, 'Add beatmap')).toBeFocused();
  await select(2, 'Blue Hour').click();
  await page.mouse.move(0, 0);
  await expect(sort).toHaveValue('grouped');
  await expect(displayed.nth(2)).toHaveAccessibleName('Select 3 · Paper Planets');
  await expect(displayed.nth(3)).toHaveAccessibleName('Select 6 · Paper Planets');
  await capture(page, 'expanded');
  await paperToggle.click();
  await expect(select(6, 'Paper Planets')).toHaveCount(0);
  await capture(page, 'collapsed');
  await button(page, 'Inspect entry 4').click();
  await expect(page.getByRole('dialog')).toContainText(missing);
  await page.keyboard.press('Escape');
  await page.setViewportSize({ width: 900, height: 780 });
  await expect(paperExpand).toBeVisible();
  await expect(button(page, 'Save local copy')).toBeEnabled();
  await capture(page, 'compact');
  await button(page, 'Save local copy').scrollIntoViewIfNeeded();
  await expect(button(page, 'Save local copy')).toBeInViewport();
  await capture(page, 'compact-review');
  await paperExpand.press('Enter');
  await expect(paperToggle).toBeFocused();
  await expect(select(6, 'Paper Planets')).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(button(page, 'Inspect entry 3')).toBeFocused();
  await paperToggle.press('Space');
  await expect(paperExpand).toBeFocused();
  await sort.selectOption('artist');
  const save = button(page, 'Save local copy');
  await page.evaluate(() => {
    sessionStorage.failSave = 'yes';
  });
  await save.click();
  await expect(page.getByText(/Backup failed/)).toBeInViewport();
  await expect(button(page, 'Dismiss')).toBeFocused();
  await page.setViewportSize({ width: 1440, height: 960 });
  expect(await guard(page)).toBe('true');
  expect(await versions()).toHaveLength(0);
  await page.evaluate(() => sessionStorage.removeItem('failSave'));
  await save.click();
  await expect.poll(versions).toEqual([edited, saved]);
  expect(await page.evaluate(() => sessionStorage.changes)).toBe('1');
  await expect.poll(() => guard(page)).toBe('false');
  await page.reload();
  await expect(select(7, 'Kitefall')).toBeVisible();
  await button(page, 'Copy history').click();
  await button(page, 'Preview version 1').click();
  const restore = button(page, 'Restore local copy');
  await expect(restore).toBeEnabled();
  await capture(page, 'restore');
  await button(page, 'Cancel').click();
  await expect(restore).toHaveCount(0);
  expect(await versions()).toEqual([edited, saved]);
  await button(page, 'Preview version 1').click();
  await restore.click();
  await expect.poll(versions).toEqual([saved, edited, saved]);
  await expect.poll(() => page.evaluate(() => sessionStorage.changes)).toBe('2');
  await expect(select(6, 'Blue Hour')).toBeVisible();
  await button(page, 'Copy history').click();
  await button(page, 'Preview version 2').click();
  await restore.click();
  await expect.poll(versions).toEqual([edited, saved, edited, saved]);
  await expect(select(7, 'Kitefall')).toBeVisible();
});

test('delayed guard cannot remove a different selection', async ({ page }) => {
  await open(page);
  await page.evaluate(() => {
    sessionStorage.delay = 'yes';
  });
  await button(page, 'Remove').click();
  await expect.poll(() => page.evaluate(() => sessionStorage.requested)).toBe('yes');
  await button(page, 'Select 6 · Blue Hour').click();
  await page.evaluate(() => sessionStorage.removeItem('delay'));
  await expect.poll(() => guard(page)).toBe('false');
  await expect(button(page, 'Select 6 · Blue Hour')).toHaveAttribute('aria-pressed', 'true');
  await expect(button(page, 'Save local copy')).toBeDisabled();
});
test('paging cannot remove or move an offscreen occurrence', async ({ page }) => {
  await open(page);
  await page.evaluate(
    ({ saved }) => {
      sessionStorage.history = JSON.stringify([
        {
          version: {
            id: 'test',
            version: 1,
            name: 'Paged copy',
            origin: 'stable 1',
            source: 'stable',
            savedAt: 1,
            count: 24,
          },
          hashes: Array(4).fill(saved).flat(),
        },
      ]);
    },
    { saved },
  );
  await page.reload();
  await page.getByLabel('Sort collection').selectOption('order');
  const row = button(page, 'Select 18 · Blue Hour');
  await row.click();
  await expect(row).toBeInViewport();
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Collection Manager' }).click();
  await expect(row).toBeInViewport();
  await expect(row).toBeFocused();
  await button(page, 'Select 6 · Blue Hour').click();
  await button(page, 'Next page').click();
  await expect(button(page, 'Select 24 · Blue Hour')).toBeVisible();
  for (const label of ['Remove', 'Up', 'Down', 'Move to…'])
    await expect(button(page, label)).toBeDisabled();
  await button(page, 'Select 24 · Blue Hour').click();
  await expect(button(page, 'Remove')).toBeEnabled();
  await button(page, 'Previous page').click();
  await expect(button(page, 'Remove')).toBeDisabled();
});
test('undo a filtered repeat and import a read-only source', async ({ page }) => {
  await open(page);
  const filter = page.getByLabel('Find an entry', { exact: true });
  await page.getByLabel('Sort collection').selectOption('order');
  await filter.fill('Blue Hour');
  await button(page, 'Select 6 · Blue Hour').click();
  await expect(button(page, 'Move to…')).toBeDisabled();
  await button(page, 'Remove').click();
  await expect(button(page, 'Select 1 · Blue Hour')).toBeVisible();
  await expect(button(page, 'Select 6 · Blue Hour')).toHaveCount(0);
  expect(await guard(page)).toBe('true');
  await button(page, 'Undo').click();
  await expect(button(page, 'Select 6 · Blue Hour')).toBeFocused();
  await expect.poll(() => guard(page)).toBe('false');
  await expect(button(page, 'Save local copy')).toBeDisabled();
  await button(page, 'Game collections').click();
  await button(page, 'Preview collection').click();
  await expect(button(page, 'Create local copy')).toBeEnabled();
  await page.getByLabel('Local copy name').fill('Night drive · Practice');
  await capture(page, 'source');
  await page.evaluate(() => {
    sessionStorage.stale = 'yes';
  });
  await button(page, 'Create local copy').click();
  await expect(page.getByText(/Source changed/)).toBeVisible();
  expect(await page.evaluate(() => sessionStorage.created)).toBeUndefined();
  await page.evaluate(() => sessionStorage.removeItem('stale'));
  await button(page, 'Preview collection').click();
  await page.getByLabel('Local copy name').fill('Night drive · Practice');
  await button(page, 'Create local copy').click();
  await expect(button(page, 'Select 6 · Blue Hour')).toBeVisible();
  await expect(page.getByText(/Local copy created/)).toBeVisible();
  expect(await page.evaluate(() => sessionStorage.changes)).toBe('1');
  expect(await page.evaluate(() => sessionStorage.created)).toBe('Night drive · Practice');
});

test('game preview groups across batches without changing positions or the source', async ({
  page,
}) => {
  const hashes = [...saved, '6'.repeat(32), ...Array<string>(493).fill(missing), '7'.repeat(32)];
  await open(page, hashes);
  await button(page, 'Game collections').click();
  await button(page, 'Preview collection').click();
  const distant = button(page, 'Preview map · Entry 501 · Breakwater · Rain');
  const second = button(page, 'Preview map · Entry 5 · Paper Planets · Hard');
  await expect(distant).toBeVisible();
  await expect(second).toBeVisible();
  await expect(button(page, 'Collapse Blue Hour')).toHaveCount(0);
  await button(page, 'Collapse Amber Sky').press('Space');
  await expect(distant).toHaveCount(0);
  await expect(second).toBeVisible();
  await button(page, 'Collapse Paper Planets').click();
  await expect(second).toHaveCount(0);
  await button(page, 'Expand Amber Sky').press('Enter');
  await expect(distant).toBeVisible();
  await button(page, 'Expand Paper Planets').click();
  await second.click();
  await expect(page.getByRole('heading', { name: 'Paper Planets [Hard]' })).toBeVisible();
  expect(await page.evaluate(() => sessionStorage.preview)).toBe(hard);
  await button(page, 'Back to Collection Manager').click();
  await expect(second).toBeFocused();
  await expect(button(page, 'Create local copy')).toBeEnabled();
  expect(await page.evaluate(() => sessionStorage.created)).toBeUndefined();
});
