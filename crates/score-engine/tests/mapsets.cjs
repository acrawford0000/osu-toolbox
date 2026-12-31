// Minimal score-free synthetic Realm. Run only inside a new empty test folder.
const path = require('node:path');
const fs = require('node:fs');
const crypto = require('node:crypto');
const Realm = require(path.resolve(process.argv[2], 'node_modules/realm'));
const sync = process.argv[3] === 'sync';
const tournament = process.argv[3] === 'tournament';
if (fs.readdirSync('.').length) throw Error('Use an empty test directory');
const schema = [
  {
    name: 'Score',
    properties: { ID: 'uuid', DeletePending: 'bool', Files: 'Usage[]', BeatmapInfo: 'Beatmap' },
  },
  { name: 'DataFile', properties: { Hash: 'string' } },
  { name: 'Usage', embedded: true, properties: { Filename: 'string', File: 'DataFile' } },
  {
    name: 'BeatmapSet',
    primaryKey: 'ID',
    properties: { ID: 'uuid', DeletePending: 'bool', Files: 'Usage[]' },
  },
  {
    name: 'Metadata',
    properties: {
      Title: 'string',
      AudioFile: 'string',
      BackgroundFile: 'string',
      TitleUnicode: 'string',
      Artist: 'string',
      ArtistUnicode: 'string',
    },
  },
  {
    name: 'Beatmap',
    primaryKey: 'ID',
    properties: {
      ID: 'uuid',
      Hash: 'string',
      MD5Hash: 'string',
      DifficultyName: 'string',
      Metadata: 'Metadata',
      BeatmapSet: 'BeatmapSet',
    },
  },
];
const realm = new Realm({ path: path.resolve('client.realm'), schemaVersion: 53, schema });
function usage(Filename, data, stored = data) {
  const Hash = crypto.createHash('sha256').update(data).digest('hex');
  if (stored !== null) {
    const dir = path.join('files', Hash.slice(0, 1), Hash.slice(0, 2));
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, Hash), stored);
  }
  return { Filename, File: { Hash } };
}
realm.write(() => {
  const raw =
    'osu file format v14\n' +
    (sync ? '[General]\nAudioFilename:a.wav\n' : '') +
    '[Metadata]\nTitle:Song\nArtist:Artist\nBeatmapSetID:-1\n';
  const map = usage(
    'Normal.osu',
    sync
      ? raw + 'BeatmapID:8401\nVersion:Normal\n'
      : tournament
        ? raw + 'BeatmapID:123\n[General]\nAudioFilename:a.wav\n'
        : raw,
  );
  const hard = usage('Taiko.osu', raw + 'Version:Taiko\n' + (sync ? 'BeatmapID:8402\n' : ''));
  for (const DeletePending of [true, false]) {
    const BeatmapSet = realm.create('BeatmapSet', {
      ID: new Realm.BSON.UUID(),
      DeletePending,
      Files: sync
        ? [map, hard, usage('a.wav', 'sound')]
        : [
            map,
            hard,
            usage('a.wav', tournament ? 'RIFF0000WAVEfixture' : 'sound'),
            usage('sub\\B.WAV', 'sound'),
            usage('missing.png', 'image', null),
            usage('bad.png', 'art', 'changed'),
          ],
    });
    for (const file of [map, hard]) {
      realm.create('Beatmap', {
        ID: new Realm.BSON.UUID(),
        BeatmapSet,
        Hash: file.File.Hash,
        MD5Hash: '',
        DifficultyName: file.Filename,
        Metadata: {
          Title: 'Song',
          TitleUnicode: '曲',
          Artist: 'Artist',
          ArtistUnicode: '',
          AudioFile: 'a.wav',
          BackgroundFile: '',
        },
      });
    }
  }
});
realm.close();
process.exit(0);
