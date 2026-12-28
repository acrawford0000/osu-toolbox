import { chromium } from '@playwright/test';
import { spawn } from 'node:child_process';
import { createHash, randomUUID } from 'node:crypto';
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

export function debugEndpoint(text) {
  const [port, path] = text.trim().split(/\r?\n/);
  if (
    !/^[1-9]\d{0,4}$/.test(port) ||
    Number(port) > 65535 ||
    !/^\/devtools\/browser\/[a-f0-9-]+$/i.test(path)
  )
    throw Error('Invalid WebView2 debugging endpoint.');
  return 'ws://127.0.0.1:' + port + path;
}

const previewFlag = 'OSU_TOOLBOX_GRID_BENCHMARK_V1';
export function benchmarkBinary(bytes) {
  // Older launchers can start a native score scan before CDP attaches.
  if (!bytes.includes(previewFlag))
    throw Error('Rebuild Toolbox with preview-only benchmark startup.');
  return createHash('sha256').update(bytes).digest('hex');
}

// Own just the process started here. Never discover a port in an existing profile.
export async function linkedWebViews(environment, run, options) {
  const { software = false, standalone = false } = options ?? {};
  const pin = options?.path != null || options?.sha256 != null ? options : undefined;
  const exe = resolve(
    pin?.path ??
      (standalone
        ? 'target/release/osu-toolbox-replay-viewer.exe'
        : 'target/release/osu-toolbox.exe'),
  );
  if (process.platform !== 'win32' || !existsSync(exe))
    throw Error('WebView2 requires Windows and the selected release executable.');
  const executableSha256 = benchmarkBinary(readFileSync(exe));
  if (pin && executableSha256 !== pin.sha256) throw Error('Reference executable digest changed.');
  const profile = mkdtempSync(join(tmpdir(), 'toolbox-grid-'));
  const child = spawn(exe, [], {
    stdio: 'ignore',
    cwd: profile,
    env: {
      ...process.env,
      APPDATA: profile,
      LOCALAPPDATA: profile,
      [previewFlag]: '1',
      WEBVIEW2_USER_DATA_FOLDER: profile,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
        '--remote-debugging-port=0 --remote-debugging-address=127.0.0.1 --mute-audio' +
        (software
          ? ' --disable-gpu --disable-accelerated-2d-canvas --disable-gpu-compositing --disable-webgl --disable-software-rasterizer --disable-features=WebGPU'
          : ''),
    },
  });
  let engine;
  const stop = () => {
    if (child.pid && child.exitCode === null && !child.killed) child.kill();
  };
  process.once('exit', stop);
  try {
    await new Promise((resolve, reject) => {
      child.once('spawn', resolve);
      child.once('error', reject);
    });
    const file = join(profile, 'EBWebView', 'DevToolsActivePort');
    for (let i = 0; i < 150 && !existsSync(file) && child.exitCode === null; i++) await delay(100);
    if (!existsSync(file)) throw Error('Toolbox did not start an isolated WebView2 endpoint.');
    engine = await chromium.connectOverCDP(debugEndpoint(readFileSync(file, 'utf8')), {
      timeout: 8000,
    });
    environment.browser = engine.version();
    const context = engine.contexts()[0];
    const origin = 'http://tauri.localhost/';
    let main;
    for (let i = 0; i < 80 && !main; i++) {
      main = context.pages().find((p) => p.url().startsWith(origin));
      if (!main) await delay(100);
    }
    if (!main) throw Error('Toolbox main window did not open.');
    await main.waitForFunction(() => !!window.__TAURI_INTERNALS__?.invoke);
    await main.waitForURL(/#preview-2-00000000-0000-4000-8000-000000000000$/, { timeout: 8000 });
    const session = randomUUID();
    const [grid] = await Promise.all([
      context.waitForEvent('page', { timeout: 10000 }),
      main.evaluate(
        (session) => window.__TAURI_INTERNALS__.invoke('open_preview_window', { id: '1', session }),
        session,
      ),
    ]);
    await grid.waitForURL(new RegExp('#preview-1-' + session + '$'), { timeout: 10000 });
    await main.goto(origin + '#preview-2-' + session);
    await run([main, grid], session);
    return executableSha256;
  } finally {
    await engine?.close().catch(() => {});
    stop();
    process.off('exit', stop);
    rmSync(profile, { recursive: true, force: true, maxRetries: 12, retryDelay: 100 });
  }
}
