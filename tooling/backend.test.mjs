import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { find, inspect } from './backend.mjs';

function pkg(name, layer, dependencies = []) {
  return {
    name,
    description: 'test',
    manifest_path: resolve(name, 'Cargo.toml'),
    targets: [{ kind: ['lib'], name }],
    metadata: {
      toolbox: {
        layer,
        capabilities: layer === 'desktop' || layer === 'ipc' ? {} : { [name]: name + '::Read' },
      },
    },
    dependencies,
  };
}

test('a reusable crate cannot take a desktop name excluded from Cargo tests', () => {
  const result = inspect([pkg('osu-toolbox-search', 'portable')]);
  assert.match(result.errors.join(' '), /excluded from CI/);
});

test('all portable providers are discovered and a host may use an adapter', () => {
  const packages = [
    pkg('maps', 'portable'),
    pkg('paths', 'portable'),
    pkg('reader', 'adapter', [{ name: 'maps', path: resolve('maps') }]),
    pkg('viewer', 'desktop', [{ name: 'reader', path: resolve('reader') }]),
  ];
  assert.deepEqual(inspect(packages), { portable: ['maps', 'paths'], errors: [] });
});

test('only hosts may use IPC, and IPC cannot depend on a host or database driver', () => {
  const bridge = pkg('bridge', 'ipc', [{ name: 'tauri-plugin-dialog' }]);
  const dep = { name: 'bridge', path: resolve('bridge') };
  const host = pkg('host', 'desktop', [dep]);
  assert.deepEqual(inspect([bridge, host]).errors, []);
  const broken = inspect([
    pkg('maps', 'adapter', [dep]),
    host,
    pkg('bridge', 'ipc', [{ name: 'rusqlite' }, { name: 'host', path: resolve('host') }]),
  ]);
  assert.equal(broken.errors.length, 3);
});

test('rejects unregistered, duplicate, stale and cross-layer APIs', () => {
  const adapter = pkg('reader', 'adapter');
  adapter.metadata.toolbox.capabilities = { maps: 'wrong::Read', invalid: 'reader::not a path' };
  const result = inspect([
    pkg('unknown', undefined),
    pkg('maps', 'portable', [
      {
        name: 'reader',
        path: resolve('reader'),
        kind: 'build',
        optional: true,
        target: 'cfg(windows)',
      },
      { name: 'tauri', rename: 'alias' },
      { name: 'windows-sys', target: 'cfg(windows)', rename: 'win' },
      { name: 'rusqlite' },
      { name: 'other', path: resolve('other') },
    ]),
    adapter,
    pkg('viewer', 'desktop', [{ name: 'osu-db' }]),
  ]);
  for (const phrase of [
    'classify',
    'invalid capability',
    'already provided',
    'reader',
    'tauri',
    'windows-sys',
    'rusqlite',
    'other',
    'osu-db',
  ])
    assert.ok(
      result.errors.some((e) => e.includes(phrase)),
      phrase,
    );
});

test('lookup separates callable APIs from planned source references', () => {
  const rows = find(
    [pkg('beatmap', 'portable')],
    { candidates: [{ id: 'beatmap', description: 'decode', files: ['a.rs'] }] },
    ['BeatMap'],
  );
  assert.deepEqual(
    rows.map((row) => row[0]),
    ['REGISTERED', 'REVIEW ONLY'],
  );
  assert.equal(rows[0][2], 'beatmap::Read');
});

test('the actual score adapters and outstanding gaps are searchable through the CLI', async () => {
  const { execFileSync } = await import('node:child_process');
  const output = execFileSync(process.execPath, ['tooling/backend.mjs', 'find'], {
    encoding: 'utf8',
  });
  assert.match(output, /REGISTERED \| client-source \| osu_source::Source/);
  assert.match(output, /REGISTERED \| score-cache \| score_cache::read/);
  assert.match(output, /REGISTERED \| stable-accuracy \| osu_scores::Hits::stable_accuracy/);
  assert.match(output, /REGISTERED \| beatmap-metadata \| osu_media::parse/);
  assert.match(output, /REGISTERED \| file-paths \| osu_media::safe_file/);
  assert.match(output, /REGISTERED \| stable-catalog \| osu_stable::catalog/);
  assert.match(output, /REGISTERED \| stable-scores \| osu_stable::scores/);
  assert.match(output, /REGISTERED \| lazer-scores \| osu_lazer::scores/);
  assert.match(output, /REGISTERED \| calculator-key \| osu_scores::CalculationInput::key/);
  assert.match(output, /REGISTERED \| score-library \| score_engine::Profile/);
  assert.match(output, /REGISTERED \| stable-collections \| osu_stable::collections/);
  assert.match(output, /REGISTERED \| lazer-collections \| osu_lazer::collections/);
  assert.match(
    output,
    /REGISTERED \| collection-members \| score_engine::Profile::collection_members/,
  );
  assert.match(output, /REGISTERED \| song-search \| score_engine::Profile::songs/);
  assert.match(output, /REGISTERED \| map-audio \| score_engine::Profile::song_bytes/);
  assert.match(output, /REVIEW ONLY \| library-transfer/);
});
