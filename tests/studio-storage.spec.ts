import { expect, test, type Page } from '@playwright/test';
import { build } from 'vite';

type DraftTools = typeof import('../modules/skin-studio/src/draft.ts');
type Storage = typeof import('../modules/skin-studio/src/storage.ts');

let draftBundle: string;
let storageBundle: string;

async function bundle(entry: string, name: string): Promise<string> {
  const result = await build({
    configFile: false,
    logLevel: 'error',
    build: { write: false, lib: { entry, name, formats: ['iife'] } },
  });
  const output = Array.isArray(result) ? result[0] : result;
  if (!output || !('output' in output)) throw Error('Expected a browser bundle.');
  const chunk = output.output[0];
  if (chunk?.type !== 'chunk') throw Error('Expected a JavaScript bundle.');
  return chunk.code;
}

test.beforeAll(async () => {
  [draftBundle, storageBundle] = await Promise.all([
    bundle('modules/skin-studio/src/draft.ts', 'StudioDraft'),
    bundle('modules/skin-studio/src/storage.ts', 'StudioStorage'),
  ]);
});

async function open(page: Page) {
  await page.route('https://skin-studio-test.example/*', (route) =>
    route.fulfill({
      contentType: 'text/html',
      body: '<!doctype html><title>Studio storage</title>',
    }),
  );
  // A fresh browser context gives each test a new origin store and allows
  // exercise of the actual IndexedDB and Web Crypto implementations.
  await page.goto('https://skin-studio-test.example/');
  await page.addScriptTag({ content: draftBundle });
  await page.addScriptTag({ content: storageBundle });
}

test('a competing writer cannot replace the current revision, and a new window can recover the backup', async ({
  page,
  context,
}) => {
  await open(page);
  const initial = await page.evaluate(async () => {
    const s = Reflect.get(window, 'StudioStorage') as Storage;
    const files = {
      'skin.ini': btoa('[General]\r\nName: Night Sky\r\n'),
      'portrait.png': btoa('bytes'),
    };
    const index = await s.indexFiles(files);
    const draft = {
      id: 'night-sky',
      name: 'Night Sky',
      client: 'lazer' as const,
      installed: { id: 'lazer-night-sky', name: 'Night Sky', source: 'lazer' as const },
      signature: await s.fingerprint(index),
      wrapper: 'Night Sky/',
      files,
    };
    return { draft, rev: await s.save(draft, index, 0) };
  });
  expect(initial.rev).toBe(1);

  const other = await context.newPage();
  await open(other);
  const update = async ({ title }: { title: string }) => {
    const s = Reflect.get(window, 'StudioStorage') as Storage;
    const { draft, index } = await s.load('night-sky');
    // Both clients attempt to save a snapshot derived from revision 1.
    const files = { ...draft.files, 'skin.ini': btoa('[General]\r\nName: ' + title + '\r\n') };
    try {
      return {
        revision: await s.save(
          { ...draft, name: title, files },
          await s.indexFiles(files, { files: draft.files, index }),
          1,
        ),
      };
    } catch (error) {
      return { error: (error as Error).message };
    }
  };
  const writes = await Promise.all([
    page.evaluate(update, { title: 'First edit' }),
    other.evaluate(update, { title: 'Other edit' }),
  ]);
  expect(writes.filter((write) => write.revision === 2)).toHaveLength(1);
  expect(writes.filter((write) => write.error?.includes('changed in another window'))).toHaveLength(
    1,
  );
  const winningTitle = writes[0]?.revision === 2 ? 'First edit' : 'Other edit';

  await page.close();
  await other.close();
  const reopened = await context.newPage();
  await open(reopened);
  const resumed = await reopened.evaluate(async () => {
    const s = Reflect.get(window, 'StudioStorage') as Storage;
    const current = await s.load('night-sky');
    const backup = await s.load('night-sky', true);
    const summary = (await s.list())[0];
    const restoredRevision = await s.save(backup.draft, backup.index, backup.revision);
    return {
      current: current.draft,
      backup: backup.draft,
      currentRevision: current.revision,
      backupRevision: backup.revision,
      summary,
      restoredRevision,
      restored: (await s.load('night-sky')).draft.files,
      previous: (await s.load('night-sky', true)).draft.files,
    };
  });
  expect(resumed.summary).toMatchObject({
    id: 'night-sky',
    name: winningTitle,
    client: 'lazer',
    revision: 2,
    backup: true,
    installed: initial.draft.installed,
  });
  expect(resumed.current.files['skin.ini']).toBe(
    btoa('[General]\r\nName: ' + winningTitle + '\r\n'),
  );
  expect(resumed.backup.files).toEqual(initial.draft.files);
  expect(resumed.backup.wrapper).toBe('Night Sky/');
  expect(resumed.currentRevision).toBe(2);
  expect(resumed.backupRevision).toBe(2);
  expect(resumed.restoredRevision).toBe(3);
  expect(resumed.restored).toEqual(initial.draft.files);
  expect(resumed.previous).toEqual(resumed.current.files);
});

test('explicit saves retain inactive assets and reject stale save and restore confirmations', async ({
  page,
}) => {
  await open(page);
  const result = await page.evaluate(async () => {
    const s = Reflect.get(window, 'StudioStorage') as Storage;
    const draft = {
      id: 'night',
      name: 'Night',
      client: 'lazer' as const,
      signature: 'import',
      wrapper: 'Night/',
      files: { 'cursor.png': 'AQID' },
      disabled: { 'cursor-1.png': 'BAUG' },
      hudKeys: { score: 'stable-id' },
    };
    const index = await s.indexFiles(s.workingFiles(draft));
    await s.save(draft, index, 0);
    await s.saveEdits(draft.id, 1, undefined);
    for (const [i, bytes] of ['BwgJ', 'CgsM'].entries()) {
      const files = { 'cursor.png': bytes };
      await s.save(
        { ...draft, files, name: 'Day', disabled: undefined },
        await s.indexFiles(files),
        i + 1,
      );
    }
    const saved = await s.load(draft.id, 'saved');
    const summary = (await s.list())[0];
    const staleHead = await s.saveEdits(draft.id, 2, 1).then(
      () => false,
      () => true,
    );
    await s.saveEdits(draft.id, 3, 1);
    const staleSave = await s.saveEdits(draft.id, 3, 1).then(
      () => false,
      () => true,
    );
    const staleRestore = await s
      .save(saved.draft, saved.index, saved.revision, saved.savedRevision)
      .then(
        () => false,
        () => true,
      );
    return {
      saved: saved.draft,
      summary,
      staleHead,
      staleSave,
      staleRestore,
      after: (await s.load(draft.id, 'saved')).draft.files,
      prior: (await s.load(draft.id, true)).draft.files,
    };
  });
  expect(result.saved).toMatchObject({
    name: 'Night',
    wrapper: 'Night/',
    files: { 'cursor.png': 'AQID' },
    disabled: { 'cursor-1.png': 'BAUG' },
    hudKeys: { score: 'stable-id' },
  });
  expect(result.summary).toMatchObject({
    name: 'Day',
    revision: 3,
    saved: { name: 'Night', revision: 1 },
  });
  expect(result.staleHead && result.staleSave && result.staleRestore).toBe(true);
  expect(result.after).toEqual({ 'cursor.png': 'CgsM' });
  expect(result.prior).toEqual({ 'cursor.png': 'BwgJ' });
});

test('named layout presets deduplicate art, protect concurrent edits and reclaim only orphaned files', async ({
  page,
}) => {
  await open(page);
  const result = await page.evaluate(async () => {
    const s = Reflect.get(window, 'StudioStorage') as Storage;
    const count = async () => {
      const db = await new Promise<IDBDatabase>((resolve, reject) => {
        const request = indexedDB.open('toolbox-skin-studio', 1);
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
      });
      return new Promise<number>((resolve, reject) => {
        const request = db.transaction('assets').objectStore('assets').count();
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
      }).finally(() => db.close());
    };
    const files = { 'MainHUDComponents.json': 'AQID', 'flag.png': 'BAUG' };
    await s.upload({ 'flag.png': files['flag.png'] });
    const attempts = await Promise.allSettled([
      s.storeLayout(' Evening ', 2, 'hud', files),
      s.storeLayout('evening', 2, 'hud', files),
    ]);
    const first = (await s.listLayouts())[0]!;
    const shared = await count();
    const edited = { ...files, 'MainHUDComponents.json': 'BwgJ' };
    await s.storeLayout('Evening', 2, 'hud', edited, first);
    const current = (await s.listLayouts())[0]!;
    const overwritten = await count();
    const stale = await Promise.allSettled([
      s.readStoredLayout(first),
      s.removeLayout(first),
      s.storeLayout('Evening', 2, 'hud', files, first),
    ]);
    const actual = await s.readStoredLayout(current);
    await s.removeLayout(current);
    const remaining = await count();
    await s.storeLayout('Evening', 2, 'hud', files);
    const replacement = (await s.listLayouts())[0]!;
    await s.storeLayout('Evening', 3, 'hud', files);
    await s.storeLayout('Evening', 3, 'results', { 'Results.json': 'CgsM' });
    const reserved = await Promise.allSettled([
      s.removeLayout(first),
      s.storeLayout('Evening', 0, 'results', { 'Results.json': 'DQ4P' }),
      s.storeLayout('   ', 0, 'hud', files),
      s.removeLayout({ ...replacement, id: (await s.uploads())[0]!.id }),
      s.load(replacement.id),
    ]);
    return {
      attempts: attempts.map((a) => a.status),
      shared,
      overwritten,
      remaining,
      stale: stale.map((a) => a.status),
      reserved: reserved.map((a) => a.status),
      first,
      current,
      actual,
      replacement,
      layouts: await s.listLayouts(),
      drafts: await s.list(),
      uploads: await s.uploads(),
    };
  });
  expect(result.attempts.sort()).toEqual(['fulfilled', 'rejected']);
  expect(result.stale).toEqual(['rejected', 'rejected', 'rejected']);
  expect(result.reserved).toEqual(Array(5).fill('rejected'));
  expect(result.shared).toBe(2);
  expect(result.overwritten).toBe(2);
  expect(result.remaining).toBe(1);
  expect(result.actual).toEqual({ 'MainHUDComponents.json': 'BwgJ', 'flag.png': 'BAUG' });
  expect(result.current).toMatchObject({
    id: result.first.id,
    name: 'Evening',
    mode: 2,
    scene: 'hud',
    revision: 2,
  });
  expect(result.replacement.id).not.toBe(result.first.id);
  expect(result.layouts).toHaveLength(3);
  expect(result.layouts.find((item) => item.scene === 'results')?.mode).toBe(0);
  expect(result.drafts).toEqual([]);
  expect(result.uploads).toHaveLength(1);
});

test('an interrupted manifest save rolls back its asset writes and preserves the last good draft', async ({
  page,
}) => {
  await open(page);
  const result = await page.evaluate(async () => {
    const s = Reflect.get(window, 'StudioStorage') as Storage;
    const files = { 'cursor.png': 'AQID' };
    const index = await s.indexFiles(files);
    const draft = {
      id: 'draft',
      name: 'Draft',
      client: 'stable' as const,
      signature: await s.fingerprint(index),
      wrapper: '',
      files,
    };
    await s.save(draft, index, 0);

    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (value: unknown, key?: IDBValidKey) {
      const request = put.call(this, value, key);
      if (this.name === 'drafts') this.transaction.abort();
      return request;
    };
    let error = '';
    try {
      const changed = { 'cursor.png': 'BAUG' };
      await s.save({ ...draft, files: changed }, await s.indexFiles(changed), 1);
    } catch (e) {
      error = (e as Error).message;
    } finally {
      IDBObjectStore.prototype.put = put;
    }
    const db = await new Promise<IDBDatabase>((resolve, reject) => {
      const request = indexedDB.open('toolbox-skin-studio', 1);
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error);
    });
    const count = await new Promise<number>((resolve, reject) => {
      const request = db.transaction('assets').objectStore('assets').count();
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error);
    }).finally(() => db.close());
    return { count, error, head: (await s.list())[0], files: (await s.load('draft')).draft.files };
  });
  expect(result.count).toBe(1);
  expect(result.error).toMatch(/interrupted|abort/i);
  expect(result.head).toMatchObject({ revision: 1, backup: false });
  expect(result.files).toEqual({ 'cursor.png': 'AQID' });
});

test('file fingerprints ignore iteration order and retain identical shared blobs after later saves', async ({
  page,
}) => {
  await open(page);
  const result = await page.evaluate(async () => {
    const s = Reflect.get(window, 'StudioStorage') as Storage;
    const original = { 'cursor.png': 'AQID', 'hit300.png': 'AQID' };
    const index = await s.indexFiles(original);
    const reordered = await s.indexFiles({ 'hit300.png': 'AQID', 'cursor.png': 'AQID' });
    const moved = await s.indexFiles({ 'cursor-moved.png': 'AQID', 'hit300.png': 'AQID' });
    const signature = await s.fingerprint(index);
    const draft = {
      id: 'first',
      name: 'First',
      client: 'stable' as const,
      signature,
      wrapper: '',
      files: original,
    };
    await s.save(draft, index, 0);
    await s.save({ ...draft, id: 'second' }, index, 0);
    const last = { 'cursor.png': 'BAUG' };
    const newIndex = await s.indexFiles(last, { files: original, index });
    await s.save({ ...draft, files: last }, newIndex, 1);
    const later = { 'cursor.png': 'BwgJ' };
    await s.save({ ...draft, files: later }, await s.indexFiles(later), 2);
    return {
      signature,
      reordered: await s.fingerprint(reordered),
      moved: await s.fingerprint(moved),
      changed: await s.fingerprint(newIndex),
      keysMatch: index['cursor.png'] === index['hit300.png'],
      retained: (await s.load('second')).draft.files,
      backup: (await s.load('first', true)).draft.files,
    };
  });
  expect(result.signature).toMatch(/^[a-f\d]{64}$/);
  expect(result.signature).toBe(result.reordered);
  expect(result.signature).not.toBe(result.moved);
  expect(result.signature).not.toBe(result.changed);
  expect(result.keysMatch).toBe(true);
  expect(result.retained).toEqual({ 'cursor.png': 'AQID', 'hit300.png': 'AQID' });
  expect(result.backup).toEqual({ 'cursor.png': 'BAUG' });
});

test('a wrapped import round trips its original file names, bytes and installed source', async ({
  page,
}) => {
  await open(page);
  const roundTrip = await page.evaluate(() => {
    const d = Reflect.get(window, 'StudioDraft') as DraftTools;
    const raw = {
      'Night Sky/Skin.INI': btoa('[General]\r\nName: Night Sky\r\n'),
      'Night Sky/Art/Comet.PNG': 'AQID',
      'Night Sky/Art/Comet@2x.PNG': 'BAUG',
      'Night Sky/README.txt': 'BwgJ',
    };
    const inspected = d.unwrap(raw);
    const stable = {
      id: 'one',
      name: 'Night Sky',
      client: 'stable' as const,
      signature: 'signature',
      installed: { id: 'stable-copy', name: 'Night Sky', source: 'stable' as const },
    };
    const draft = { ...stable, ...inspected };
    const favorite = { ...d.reference(draft), asset: 'Art/Comet.PNG' };
    return {
      raw,
      archived: d.archive(draft),
      wrapper: inspected.wrapper,
      artwork: inspected.files['Art/Comet.PNG'],
      detectedName: d.title(inspected.files),
      favorite,
      reopened: d.matches(favorite, { ...stable, id: 'new-draft' }),
      matchingName: d.matches(favorite, {
        ...stable,
        id: 'another-draft',
        client: 'lazer',
        installed: { ...stable.installed, id: 'lazer-copy', source: 'lazer' },
      }),
      separateCopy: d.matches(favorite, {
        ...stable,
        id: 'another-draft',
        installed: { ...stable.installed, id: 'different-stable-copy' },
      }),
    };
  });
  expect(roundTrip.archived).toEqual(roundTrip.raw);
  expect(roundTrip.wrapper).toBe('Night Sky/');
  expect(roundTrip.artwork).toBe('AQID');
  expect(roundTrip.detectedName).toBe('Night Sky');
  expect(roundTrip.favorite.installed?.id).toBe('stable-copy');
  expect(roundTrip.favorite.asset).toBe('Art/Comet.PNG');
  expect(roundTrip.reopened).toBe(true);
  expect(roundTrip.matchingName).toBe(false);
  expect(roundTrip.separateCopy).toBe(false);
});

test('patching DOS skin.ini preserves CRLF, comments, unknown settings and other mania blocks', async ({
  page,
}) => {
  await open(page);
  const ini = [
    '// Keep this comment.',
    '[General]',
    'Name: Snow',
    'Version: latest',
    '',
    '[Mania]',
    'Keys: 4',
    '  HitPosition  :  410   // 4K',
    'LightPosition: 22',
    '',
    '[MANIA]',
    'kEyS: 7',
    '  hitPosition :  420   // 7K',
    'UnknownFutureSetting: untouched',
    '',
  ].join('\r\n');
  const actual = await page.evaluate((text) => {
    const d = Reflect.get(window, 'StudioDraft') as DraftTools;
    const patched = d.patchIni(text, 'Mania', 'HitPosition', '390', 7);
    const added = d.patchIni(patched, 'Mania', 'LightPosition', '30', 7);
    return {
      patched,
      added,
      source: d.readText(d.setText({ 'Skin.INI': btoa(text) }, 'skin.ini', added)),
    };
  }, ini);
  const expected = ini.replace('420   // 7K', '390   // 7K');
  expect(actual.patched).toBe(expected);
  expect(actual.added).toBe(expected.replace('[MANIA]\r\n', '[MANIA]\r\nLightPosition: 30\r\n'));
  expect(actual.source).toBe(actual.added);
});

test('patching mixed INI newlines keeps each line break and matches the exact Mania key count', async ({
  page,
}) => {
  await open(page);
  const ini =
    '// Original comments\r\n' +
    '[Mania]\r' +
    'Keys: 4\n' +
    'HitPosition: 445\r\n' +
    '[MANIA]  // 7K preset\n' +
    'Keys: 7 // target\r\n' +
    ' HitPosition :  420    // aligned comment\r' +
    'Unknown: preserve me';
  const results = await page.evaluate((source) => {
    const d = Reflect.get(window, 'StudioDraft') as DraftTools;
    return {
      changed: d.patchIni(source, 'Mania', 'HitPosition', '390', 7),
      added: d.patchIni(source, 'Mania', 'LightPosition', '30', 7),
      newSection: d.patchIni(source, 'Mania', 'HitPosition', '415', 9),
      single: d.patchIni('[General]', 'General', 'Name', 'Test'),
    };
  }, ini);
  expect(results.changed).toBe(
    ini.replace('420    // aligned comment', '390    // aligned comment'),
  );
  expect(results.added).toBe(ini.replace('// 7K preset\n', '// 7K preset\nLightPosition: 30\n'));
  expect(results.newSection).toBe(ini + '\r[Mania]\rKeys: 9\rHitPosition: 415\r');
  expect(results.single).toBe('[General]\nName: Test');
});

test('editing BOM-marked settings preserves UTF-8, UTF-16LE and UTF-16BE bytes', async ({
  page,
}) => {
  await open(page);
  const ini = '[General]\r\nName: Lumière 𐐷\nUnknownSetting: 雪\r\n';
  function forms(text: string) {
    return {
      utf8: Buffer.from('\uFEFF' + text, 'utf8').toString('base64'),
      little: Buffer.from('\uFEFF' + text, 'utf16le').toString('base64'),
      big: Buffer.from('\uFEFF' + text, 'utf16le')
        .swap16()
        .toString('base64'),
    };
  }
  const changed = await page.evaluate((encoded) => {
    const d = Reflect.get(window, 'StudioDraft') as DraftTools;
    return Object.fromEntries(
      Object.entries(encoded).map(([name, data]) => {
        const input = { 'Skin.INI': data, 'asset.png': 'AQID' };
        const edited = d.rename(input, '冬至 ∞');
        return [name, edited];
      }),
    );
  }, forms(ini));
  const expected = Object.fromEntries(
    Object.entries(forms(ini.replace('Lumière 𐐷', '冬至 ∞'))).map(([name, data]) => [
      name,
      { 'Skin.INI': data, 'asset.png': 'AQID' },
    ]),
  );
  expect(changed).toEqual(expected);
});

test('AppleDouble metadata stays in the draft but is not an audible sample', async ({ page }) => {
  await open(page);
  const visible = await page.evaluate(() => {
    const d = Reflect.get(window, 'StudioDraft') as DraftTools;
    return d.media({
      '__MACOSX/._click-short-confirm.wav': 'AAUWBwACAAA=',
      '._custom.wav': 'UklGRg==',
      'click-short-confirm.wav': 'UklGRg==',
    });
  });
  expect(visible.sort()).toEqual(['._custom.wav', 'click-short-confirm.wav']);
});
test('copying an asset family changes only its files and replaces stale variants', async ({
  page,
}) => {
  await open(page);
  const changed = await page.evaluate(() => {
    const d = Reflect.get(window, 'StudioDraft') as DraftTools;
    const original = {
      'Art/hit300-0.png': 'AA==',
      'Art/hit300-1.png': 'AQ==',
      'Art/hit300-2@2x.png': 'Ag==',
      'Different/hit300-0.png': 'Aw==',
      'normal-hitnormal.wav': 'Bw==',
      'normal-hitnormal2.wav': 'CA==',
      'soft-hitnormal.wav': 'CQ==',
      'Skin.ini': 'Cg==',
    };
    const donor = {
      'ART/Hit300-0.png': 'DA==',
      'ART/Hit300-0@2x.png': 'DQ==',
      'ART/Hit300-1.png': 'Dg==',
      'normal-hitnormal.ogg': 'EA==',
      'normal-hitnormal1.ogg': 'EQ==',
      'soft-hitnormal.ogg': 'Eg==',
    };
    return {
      original,
      donor,
      families: d.merge(original, donor, ['ART/Hit300-0.png', 'normal-hitnormal.ogg'], true),
      one: d.merge(original, donor, ['normal-hitnormal.ogg'], false),
    };
  });
  expect(changed.families).toEqual({
    'ART/Hit300-0.png': 'DA==',
    'ART/Hit300-0@2x.png': 'DQ==',
    'ART/Hit300-1.png': 'Dg==',
    'Different/hit300-0.png': 'Aw==',
    'normal-hitnormal.ogg': 'EA==',
    'normal-hitnormal1.ogg': 'EQ==',
    'soft-hitnormal.wav': 'CQ==',
    'Skin.ini': 'Cg==',
  });
  const remaining = { ...changed.original };
  delete (remaining as Partial<typeof remaining>)['normal-hitnormal.wav'];
  expect(changed.one).toEqual({ ...remaining, 'normal-hitnormal.ogg': 'EA==' });
  expect(changed.donor['ART/Hit300-0.png']).toBe('DA==');
});
