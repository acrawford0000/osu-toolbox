// Test-only synthetic database. Never staged with the application.
const fs = require('node:fs');
const path = require('node:path');
const [directory, scenario = 'scores', mapHash = 'a'.repeat(64)] = process.argv.slice(2);
const Realm = require(path.resolve(directory, 'node_modules/realm'));
const client = path.resolve('client.realm');
if (fs.existsSync(client) || fs.readdirSync('.').length) throw Error('Use an empty test directory');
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
    const map = realm.create('Beatmap', {
      Hash: mapHash,
      MD5Hash: scenario === 'sha-only' ? '' : 'e'.repeat(32),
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
      BeatmapSet: { Files: [file('audio\\song.mp3', 'b'), file('COVER.JPG', 'c')] },
    });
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
    realm.create('Score', play);
    realm.create('Score', { ...play, ID: new Realm.BSON.UUID(), DeletePending: true });
  });
realm.close();
process.exit(0);
