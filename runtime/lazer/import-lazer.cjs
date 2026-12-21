// Adapted from Score Explorer d4c00c2. The only inputs are a private snapshot,
// a mode and the output budget. Realm never receives the user's original path.
const fs = require('node:fs');
const path = require('node:path');
const { normalizeStatistics } = require('./statistics.cjs');
const [mode, limit] = process.argv.slice(2);
const replayOnly = mode === '--replays';
const collectionOnly = mode === '--collections';
const budget = Number(limit);
if (
  (!replayOnly && !collectionOnly && mode !== '--scores') ||
  !Number.isSafeInteger(budget) ||
  budget < 1 ||
  budget > 256 * 1024 * 1024
)
  process.exit(4);
const snapshot = path.resolve('snapshot.realm');
const output = path.resolve(collectionOnly ? 'collections.ndjson' : 'export.ndjson');
let Realm;
try {
  Realm = require('./node_modules/realm');
} catch {
  process.exit(4);
}

let realm, fd;
let bytes = 0;
let visits = 0;
let status = 0;
const SCHEMA = 2,
  LIMIT = 3,
  WORKSPACE = 5;

function write(value) {
  const line = Buffer.from(JSON.stringify(value) + '\n');
  bytes += line.length;
  if (line.length > 256 * 1024 || bytes > budget) throw LIMIT;
  try {
    fs.writeFileSync(fd, line);
  } catch {
    throw WORKSPACE;
  }
}

function parse(text) {
  if (text.length > 64 * 1024) throw LIMIT;
  return JSON.parse(text);
}

function check(table, fields) {
  const schema = realm.schema.find((s) => s.name === table);
  for (const field of fields) if (!schema?.properties[field]) throw SCHEMA;
  const rows = realm.objects(table);
  if (rows.length > 500_000) throw LIMIT;
  return rows;
}

const digest = (value) => (/^[a-f0-9]{64}$/i.test(value || '') ? value : null);
const name = (value) => value?.trim() || null;
const normalized = (value) => value?.replaceAll('\\', '/').toLowerCase();

function fileHash(files, matches) {
  if (!files) return null;
  if (files.length > 100_000) throw LIMIT;
  for (const file of files) {
    if (++visits > 20_000_000) throw LIMIT;
    if (file.Filename && matches(normalized(file.Filename))) return digest(file.File?.Hash);
  }
  return null;
}

function asset(map, filename) {
  if (!filename) return null;
  const key = normalized(filename);
  return fileHash(map?.BeatmapSet?.Files, (candidate) => candidate === key);
}

// Keep this path independent of the score and beatmap schemas. The Rust
// receiver checks the UUID, ordered chunk offsets, lengths and final counts.
function exportCollections() {
  const table = realm.schema.find((s) => s.name === 'BeatmapCollection');
  const fields = table?.properties;
  if (
    table?.primaryKey !== 'ID' ||
    fields.ID?.type !== 'uuid' ||
    fields.Name?.type !== 'string' ||
    fields.LastModified?.type !== 'date' ||
    fields.BeatmapMD5Hashes?.type !== 'list' ||
    fields.BeatmapMD5Hashes?.objectType !== 'string'
  )
    throw SCHEMA;
  const rows = realm.objects('BeatmapCollection');
  if (rows.length > 50_000) throw LIMIT;
  write({ count: rows.length });
  let names = 0;
  let members = 0;
  for (const row of rows) {
    const name = row.Name;
    if (typeof name !== 'string') throw Error();
    const bytes = Buffer.byteLength(name);
    const list = row.BeatmapMD5Hashes;
    const count = list.length;
    names += bytes;
    members += count;
    if (bytes > 16 * 1024 || names > 16 * 1024 * 1024 || members > 2_000_000) throw LIMIT;
    write({
      collection: { id: row.ID.toString(), name, modified: row.LastModified.getTime(), count },
    });
    for (let offset = 0; offset < count; offset += 4096) {
      const end = Math.min(count, offset + 4096);
      let hashes = '';
      for (let i = offset; i < end; ++i) {
        const value = list[i];
        if (typeof value !== 'string' || value.length !== 32 || !/^[a-f0-9]{32}$/i.test(value))
          throw Error();
        hashes += value;
      }
      write({ members: { offset, hashes } });
    }
  }
}

function exportScoresOrMedia() {
  const scores = check('Score', [
    'ID',
    'Date',
    'Ruleset',
    'Statistics',
    'IsLegacyScore',
    'Mods',
    'BeatmapHash',
  ]);
  const maps = check('Beatmap', ['Hash']);
  const setIds = new Map();
  if (replayOnly && realm.schema.some((s) => s.name === 'BeatmapSet')) {
    for (const set of check('BeatmapSet', [])) {
      if (set.DeletePending !== false || !set.ID) continue;
      const id = set.ID.toString();
      if (id !== '00000000-0000-0000-0000-000000000000') setIds.set(id, !setIds.has(id));
    }
  }
  const bySha = new Map();
  for (let index = 0; index < maps.length; ++index) {
    const m = maps[index];
    const hash = digest(m.Hash);
    if (!hash) continue;
    if (!replayOnly) {
      // Resolve detached links only when the hash identifies a unique map.
      bySha.set(hash, bySha.has(hash) ? null : index);
      continue;
    }
    const audio = asset(m, m.Metadata?.AudioFile);
    if (audio) write({ audio: { hash: m.MD5Hash || hash, path: audio } });
    const set = m.BeatmapSet;
    const id = set?.ID?.toString();
    write({
      map: {
        path: hash,
        audio,
        background: asset(m, m.Metadata?.BackgroundFile),
        set_id: set?.DeletePending === false && setIds.get(id) ? id : null,
        delete_pending: set?.DeletePending === true,
      },
    });
  }
  for (const s of scores) {
    if (s.DeletePending) continue;
    const id = s.ID.toString();
    if (replayOnly) {
      write({
        replay: { id: 'lazer:' + id, path: fileHash(s.Files, (name) => name.endsWith('.osr')) },
      });
      continue;
    }
    const mode = s.Ruleset?.OnlineID;
    if (mode > 3) continue;
    const index = bySha.get(s.BeatmapHash);
    const m =
      s.BeatmapInfo && s.BeatmapInfo.Hash === s.BeatmapHash
        ? s.BeatmapInfo
        : index != null
          ? maps[index]
          : null;
    const metadata = m?.Metadata;
    write({
      id,
      legacy: s.IsLegacyScore,
      legacyId: s.LegacyOnlineID > 0 ? String(s.LegacyOnlineID) : null,
      onlineId: s.OnlineID > 0 ? String(s.OnlineID) : null,
      playerId: s.User?.OnlineID > 1 ? s.User.OnlineID : null,
      player: s.User?.Username || 'Unknown player',
      date: s.Date.toISOString(),
      mode,
      mapHash: m?.MD5Hash || '',
      mapSha: s.BeatmapHash || '',
      mapPath: digest(m?.Hash),
      artwork: asset(m, metadata?.BackgroundFile),
      title: name(metadata?.TitleUnicode) || name(metadata?.Title) || 'Unmatched beatmap',
      artist: name(metadata?.ArtistUnicode) || name(metadata?.Artist) || '',
      titleRomanized: name(metadata?.Title),
      artistRomanized: name(metadata?.Artist),
      difficulty: m?.DifficultyName || '',
      mapper: metadata?.Author?.Username || '',
      stats: normalizeStatistics(parse(s.Statistics || '{}'), mode),
      maximum: normalizeStatistics(parse(s.MaximumStatistics || '{}'), mode),
      mods: parse(s.Mods || '[]'),
      combo: s.MaxCombo,
      rawScore: s.TotalScore,
      legacyScore: s.LegacyTotalScore,
      accuracy: s.Accuracy * 100,
    });
  }
}

try {
  const info = fs.lstatSync(snapshot);
  if (!info.isFile() || info.nlink !== 1) throw WORKSPACE;
  const version = Realm.schemaVersion(snapshot);
  if (!Number.isSafeInteger(version) || version < 0) throw SCHEMA;
  realm = new Realm({ path: snapshot, readOnly: true, schemaVersion: version });
  try {
    fd = fs.openSync(output, 'wx', 0o600);
  } catch {
    throw WORKSPACE;
  }
  write(version);
  if (collectionOnly) exportCollections();
  else exportScoresOrMedia();
  write(null);
} catch (error) {
  status = [SCHEMA, LIMIT, WORKSPACE].includes(error) ? error : 1;
} finally {
  try {
    if (fd !== undefined) fs.closeSync(fd);
    realm?.close();
  } catch {
    status = WORKSPACE;
  }
}
process.exit(status);
