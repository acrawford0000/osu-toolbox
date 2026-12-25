import { execFileSync } from 'node:child_process';
export function cargo(...args) {
  return execFileSync('cargo', args, {
    encoding: 'utf8',
    maxBuffer: 32 << 20,
    stdio: ['ignore', 'pipe', 'inherit'],
  });
}
export function example(name) {
  const artifacts = cargo(
    'build',
    '--quiet',
    '--locked',
    '-p',
    'score-engine',
    '--example',
    name,
    '--message-format=json-render-diagnostics',
  );
  const out = artifacts
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line))
    .find((v) => v.executable && v.target.name === name);
  if (!out) throw Error('No executable for ' + name);
  return out.executable;
}
