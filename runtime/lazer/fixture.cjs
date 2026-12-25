// Test-only synthetic database. Never staged with the application.
const fs = require('node:fs');
const path = require('node:path');
const [directory, scenario = 'scores', mapHash = 'a'.repeat(64), ...extraMaps] =
  process.argv.slice(2);
const Realm = require(path.resolve(directory, 'node_modules/realm'));
const client = path.resolve('client.realm');
if (fs.existsSync(client) || fs.readdirSync('.').length) throw Error('Use an empty test directory');
if (scenario === 'skins') {
  const realm = new Realm({
    path: client,
    schemaVersion: 42,
    schema: [
      { name: 'DataFile', properties: { Hash: 'string' } },
      { name: 'Usage', embedded: true, properties: { Filename: 'string', File: 'DataFile' } },
      {
        name: 'Skin',
        primaryKey: 'ID',
        properties: {
          ID: 'uuid',
          Name: 'string',
          Creator: 'string',
          Protected: 'bool',
          DeletePending: 'bool',
          Files: 'Usage[]',
        },
      },
    ],
  });
  realm.write(() => {
    for (const [idx, name, builtin, deleted, files] of [
      [
        1,
        'Custom skin',
        false,
        false,
        [
          { Filename: 'playfield.json', File: { Hash: 'a'.repeat(64) } },
          { Filename: 'Overlay/Glow.png', File: { Hash: 'b'.repeat(64) } },
        ],
      ],
      [2, 'Default skin', true, false, []],
      [3, 'Deleted skin', false, true, []],
    ]) {
      realm.create('Skin', {
        ID: new Realm.BSON.UUID(`01234567-89ab-4def-89ab-00000000000${idx}`),
        Name: name,
        Creator: 'Fixture',
        Protected: builtin,
        DeletePending: deleted,
        Files: files,
      });
    }
  });
  realm.close();
  process.exit(0);
}
const schema = [
  { name: 'User', properties: { Username: 'string', OnlineID: 'int' } },
  { name: 'Ruleset', properties: { OnlineID: 'int' } },
  { name: 'DataFile', properties: { Hash: 'string' } },
  { name: 'Usage', properties: { Filename: 'string', File: 'DataFile' } },
  { name: 'BeatmapSet', properties: { Files: 'Usage[]' } },
  {
    name: 'Metadata',
    properties: {
      AudioFile: 'string',
      BackgroundFile: 'string',
      Title: 'string',
      TitleUnicode: 'string',
      Artist: 'string',
      ArtistUnicode: 'string',
      Author: 'User',
    },
  },
  {
    name: 'Beatmap',
    properties: {
      Hash: 'string',
      MD5Hash: 'string',
      DifficultyName: 'string',
      Metadata: 'Metadata',
      BeatmapSet: 'BeatmapSet',
    },
  },
  {
    name: 'Score',
    properties: {
      ID: 'uuid',
      Date: 'date',
      Ruleset: 'Ruleset',
      Statistics: 'string',
      MaximumStatistics: 'string',
      IsLegacyScore: 'bool',
      Mods: 'string',
      BeatmapHash: 'string',
      BeatmapInfo: 'Beatmap',
      User: 'User',
      Files: 'Usage[]',
      DeletePending: 'bool',
      TotalScore: 'int',
      LegacyTotalScore: 'int?',
      MaxCombo: 'int',
      Accuracy: 'double',
      LegacyOnlineID: 'int',
      OnlineID: 'int',
    },
  },
];
const withSets = scenario === 'set-links' || scenario === 'set-pending';
if (withSets) {
  const properties = schema.find((table) => table.name === 'BeatmapSet').properties;
  properties.ID = 'uuid';
  properties.DeletePending = 'bool';
}
if (scenario === 'unsupported') schema.pop();
const onlyCollections = ['collection-only', 'collection-fallback', 'collection-edit'].includes(
  scenario,
);
if (onlyCollections) schema.length = 0;
if (scenario !== 'no-collections')
  schema.push({
    name: 'BeatmapCollection',
    primaryKey: 'ID',
    properties: {
      ID: 'uuid',
      Name: 'string?',
      BeatmapMD5Hashes: 'string?[]',
      LastModified: 'date',
      ...(scenario === 'collection-fallback' ? { Extra: 'int?' } : {}),
    },
  });
const realm = new Realm({ path: client, schemaVersion: 42, schema });
if (!['empty', 'unsupported', 'no-collections'].includes(scenario))
  realm.write(() => {
    const name = '練習 🎵';
    const row = {
      ID: new Realm.BSON.UUID('01234567-89ab-4def-89ab-000000000001'),
      Name: name,
      BeatmapMD5Hashes: ['e'.repeat(32), '0'.repeat(32), 'E'.repeat(32)],
      LastModified: new Date('2025-01-01T00:00:00.123Z'),
    };
    if (onlyCollections)
      row.BeatmapMD5Hashes = Array.from({ length: 10_001 }, (_, i) =>
        i.toString(16).padStart(32, '0'),
      );
    if (scenario === 'bad-member') row.BeatmapMD5Hashes[1] = 'g'.repeat(32);
    if (scenario === 'null-member') row.BeatmapMD5Hashes[1] = null;
    if (scenario === 'null-name') row.Name = null;
    if (scenario === 'large-name') row.Name = 'x'.repeat(16 * 1024 + 1);
    if (scenario === 'long-name') row.Name = '曲'.repeat(5000);
    realm.create('BeatmapCollection', row);
    realm.create('BeatmapCollection', {
      ...row,
      ID: new Realm.BSON.UUID('01234567-89ab-4def-89ab-000000000002'),
      Name: name,
      BeatmapMD5Hashes: [],
    });
    if (scenario === 'collection-edit')
      for (let i = 3; i <= 301; ++i)
        realm.create('BeatmapCollection', {
          ...row,
          ID: new Realm.BSON.UUID('01234567-89ab-4def-89ab-' + i.toString(16).padStart(12, '0')),
          Name: 'Batch ' + i,
          BeatmapMD5Hashes: [],
        });
  });
if (scenario === 'collection-edit')
  realm.write(() => {
    const rows = realm.objects('BeatmapCollection');
    rows[0].Name = 'Renamed';
    rows[0].BeatmapMD5Hashes.splice(2, 100);
    realm.delete(rows[1]);
  });
if (!onlyCollections && !['empty', 'unsupported'].includes(scenario))
  realm.write(() => {
    const file = (Filename, marker) => ({ Filename, File: { Hash: marker.repeat(64) } });
    const set = (id, pending = false) => ({
      ID: new Realm.BSON.UUID('01234567-89ab-4def-89ab-00000000000' + id),
      DeletePending: pending,
      Files: [],
    });
    const map = realm.create('Beatmap', {
      Hash: mapHash,
      MD5Hash: scenario === 'sha-only' || withSets ? '' : 'e'.repeat(32),
      DifficultyName: 'Hard',
      Metadata: {
        Title: 'Synthetic',
        TitleUnicode: scenario === 'wide-title' ? 'x'.repeat(4097) : '曲',
        Artist: 'Artist',
        ArtistUnicode: '',
        Author: { Username: 'Mapper', OnlineID: 3 },
        AudioFile: 'Audio/Song.mp3',
        BackgroundFile: 'cover.jpg',
      },
      BeatmapSet: {
        ...(withSets ? set(1, scenario === 'set-pending') : {}),
        Files: [file('audio\\song.mp3', 'b'), file('COVER.JPG', 'c')],
      },
    });
    if (scenario === 'set-links') {
      const add = (n, BeatmapSet) =>
        realm.create('Beatmap', {
          Hash: extraMaps[n - 1] ?? String(n).repeat(64),
          MD5Hash: '',
          DifficultyName: 'Extra ' + n,
          Metadata: map.Metadata,
          BeatmapSet,
        });
      add(1, map.BeatmapSet);
      add(2, set(2, true));
      add(3, null);
      add(4, set(3));
      add(5, set(3)); // Duplicate GUID on two distinct sets.
      add(6, map.BeatmapSet);
      add(6, set(4)); // One store file linked from conflicting active sets.
      add(6, map.BeatmapSet);
    }
    const play = {
      ID: new Realm.BSON.UUID('12345678-1234-4000-8000-123456789012'),
      Ruleset: { OnlineID: 0 },
      User: { Username: 'Player', OnlineID: 42 },
      Date: new Date('2020-01-01T12:34:00Z'),
      Statistics:
        scenario === 'malformed'
          ? '{'
          : scenario === 'large'
            ? ' '.repeat(65537)
            : '{"Great":97,"Good":3}',
      MaximumStatistics: '{"great":100,"slider_tail_hit":10}',
      IsLegacyScore: true,
      Mods: '[{"acronym":"HD"}]',
      BeatmapHash: map.Hash,
      BeatmapInfo: null,
      Files: [file('play.OSR', 'd')],
      DeletePending: false,
      TotalScore: 123456,
      LegacyTotalScore: 98765,
      MaxCombo: 99,
      Accuracy: 0.98,
      LegacyOnlineID: 13,
      OnlineID: 17,
    };
    if (scenario.startsWith('refresh-')) {
      // Use the same normalized judgments in standard and taiko. Each successive
      // replacement changes one input while preserving the score GUID.
      play.Statistics = '{"Great":97,"Ok":3}';
      play.LegacyTotalScore = null;
      const step = Number(scenario.slice('refresh-'.length));
      if (step >= 1) play.Ruleset.OnlineID = 1;
      if (step >= 2) play.TotalScore = 234567;
      if (step >= 3) play.Accuracy = 1;
      if (step >= 4) play.LegacyOnlineID = 19;
    }
    if (scenario === 'batch' || scenario === 'batch-added') {
      const count = scenario === 'batch' ? 5000 : 5002;
      for (let index = 1; index <= count; index++) {
        realm.create('Score', {
          ...play,
          ID: new Realm.BSON.UUID('12345678-1234-4000-8000-' + String(index).padStart(12, '0')),
          Date: new Date(play.Date.getTime() + index * 1000),
          TotalScore: play.TotalScore + index,
          LegacyOnlineID: 0,
          OnlineID: index,
          Files: [],
        });
      }
      return;
    }
    realm.create('Score', play);
    realm.create('Score', { ...play, ID: new Realm.BSON.UUID(), DeletePending: true });
  });
realm.close();
process.exit(0);
