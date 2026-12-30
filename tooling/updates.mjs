// Offline release preparation only. Reads public keys and signatures, never a signing secret.
// Adapted from Score Explorer's Windows packaging signature checks (GPL-3.0-only).
import assert from 'node:assert/strict';
import { createHash, createPublicKey, verify } from 'node:crypto';
import { existsSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { isDeepStrictEqual } from 'node:util';

const releases = 'https://github.com/acrawford0000/osu-toolbox/releases';
const [action, input, output, scope, ...extra] = process.argv.slice(2);
const hosts = scope === '--toolbox-only' ? ['toolbox'] : ['toolbox', 'score-explorer', 'chart'];
const read = (file) => readFileSync(file, 'utf8').trim();
const json = (file) => JSON.parse(read(file));
const decode = (text) => {
  const data = Buffer.from(text, 'base64');
  assert(data.toString('base64') === text, 'Invalid Base64');
  return data;
};

function publicKey(text) {
  const lines = decode(text).toString().trimEnd().split(/\r?\n/);
  assert(
    lines.length === 2 && lines[0].startsWith('untrusted comment: minisign public key'),
    'Expected a Tauri public key',
  );
  const key = decode(lines[1]);
  assert(
    key.length === 42 && key.subarray(0, 2).toString() === 'Ed',
    'Expected a Minisign Ed25519 public key',
  );
  assert(key.readBigUInt64LE(2) !== 0x2cb67f4596a9b869n, 'Generate a new key for Toolbox apps');
  return key;
}

function validateInstaller(file, name, version, key) {
  const signature = read(file + '.sig');
  const lines = decode(signature).toString().trimEnd().split(/\r?\n/);
  assert(
    lines.length === 4 && lines[2].startsWith('trusted comment: '),
    'Missing signature metadata',
  );
  const signed = decode(lines[1]);
  assert(
    signed.length === 74 && signed.subarray(0, 2).toString() === 'ED',
    'Expected a prehashed Ed25519 signature',
  );
  assert(signed.subarray(2, 10).equals(key.subarray(2, 10)), 'Wrong signing key');
  const publicKey = createPublicKey({
    format: 'der',
    type: 'spki',
    key: Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), key.subarray(10)]),
  });
  const size = statSync(file).size;
  assert(
    size > 0 && size <= 256 * 1024 * 1024,
    'Installer exceeds the updater size limit or is empty',
  );
  const digest = createHash('blake2b512').update(readFileSync(file)).digest();
  assert(verify(null, digest, publicKey, signed.subarray(10)), 'Invalid installer signature');
  const comment = lines[2].slice('trusted comment: '.length);
  assert(
    verify(
      null,
      Buffer.concat([signed.subarray(10), Buffer.from(comment)]),
      publicKey,
      decode(lines[3]),
    ),
    'Invalid signed metadata',
  );
  for (const [prefix, expected] of [
    ['file:', name],
    ['version:', version],
  ]) {
    const fields = comment.split('\t').filter((field) => field.startsWith(prefix));
    assert(
      fields.length === 1 && fields[0] === prefix + expected,
      'Sign the final filename with --app-version',
    );
  }
  return signature;
}

function create(action, input, output) {
  assert(
    ['configure', 'prepare', 'verify'].includes(action) && input && output,
    'See docs/updates.md for usage',
  );
  const keys = new Set();
  const files = hosts.map((host) => {
    const base = join(import.meta.dirname, '../apps/desktop', host);
    const binary = host === 'toolbox' ? 'osu-toolbox' : 'osu-toolbox-' + host;
    const { version } = json(join(base, 'package.json'));
    const cargo = read(join(base, 'src-tauri/Cargo.toml'));
    const config = json(join(base, 'src-tauri/tauri.conf.json'));
    assert(
      /^\d+\.\d+\.\d+$/.test(version) &&
        cargo.match(/^version = "(.+)"$/m)?.[1] === version &&
        (!config.version || config.version === version),
      'Align package and Cargo versions for ' + host,
    );
    assert(cargo.match(/^name = "(.+)"$/m)?.[1] === binary, 'Unexpected app binary');
    const { updater } = config.plugins;
    assert(
      updater.requireSignedVersion &&
        updater.endpoints.length === 1 &&
        updater.endpoints[0] === releases + '/latest/download/' + binary + '.json',
      'Unexpected app feed',
    );
    const overlay = binary + '.config.json';
    const pubkey =
      action === 'configure'
        ? read(join(input, binary + '.pub'))
        : json(join(input, overlay)).plugins.updater.pubkey;
    const key = publicKey(pubkey);
    const identity = key.subarray(10).toString('hex');
    assert(!keys.has(identity), 'Use separate signing keys for each app');
    keys.add(identity);
    if (action === 'configure') return [overlay, { plugins: { updater: { pubkey } } }];
    const name = binary + '-' + version + '-windows-x64-setup.exe';
    const signature = validateInstaller(join(output, name), name, version, key);
    const url = releases + '/download/v' + version + '/' + name;
    const notes = read(join(output, binary + '.md'));
    assert([...notes].length <= 4000, 'Release notes must fit the in-app view');
    return [
      binary + '.json',
      { version, notes, platforms: { 'windows-x86_64': { url, signature } } },
    ];
  });
  if (action !== 'verify') {
    assert(
      files.every(([name]) => !existsSync(join(output, name))),
      'Use a clean output directory',
    );
  }
  for (const [name, value] of files) {
    const path = join(output, name);
    if (action === 'verify')
      assert(isDeepStrictEqual(json(path), value), 'Manifest does not match ' + name);
    else writeFileSync(path, JSON.stringify(value, null, 2) + '\n', { flag: 'wx' });
  }
}

try {
  assert(!extra.length && (!scope || scope === '--toolbox-only'), 'See docs/updates.md for usage');
  create(action, input, output);
  console.log(
    'Validated ' + hosts.length + ' app ' + (action === 'configure' ? 'configurations' : 'feeds'),
  );
} catch (error) {
  // Avoid echoing file contents when a caller supplied an incorrect input file.
  console.error(
    error instanceof assert.AssertionError
      ? error.message
      : 'Check release input files and directories.',
  );
  process.exitCode = 1;
}
