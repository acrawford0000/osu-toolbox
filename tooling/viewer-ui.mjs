// Offline comparisons of the real Tauri frontend and Slint's windowed trace.
// Only pass local, private input manifests to this script. No benchmark timings.
import { viewerBrowser } from './grid-metrics.mjs';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const [manifest, media, probe, out] = process.argv.slice(2);
if (!out) throw Error('Expected manifest, media manifest, replay-probe and new output folder');
const { mayday } = JSON.parse(readFileSync(manifest));
const check = (item) => {
  const data = readFileSync(item.path);
  if (createHash('sha256').update(data).digest('hex') !== item.sha256.toLowerCase())
    throw Error('Fixture changed');
  return data;
};
check(mayday.chart);
const background = check(JSON.parse(readFileSync(media)).background).toString('base64');
mkdirSync(out);
for (const toolbox of [false, true]) {
  const { browser, open } = await viewerBrowser({}, toolbox);
  try {
    for (const [width, height, theme, n] of [
      [1440, 900, 'dark', 0],
      [480, 800, 'light', 1],
      [1150, 733, 'dark', 2],
    ]) {
      const slot = mayday.cells[n];
      check(slot.replay);
      const skin = JSON.parse(check(slot.skin));
      const { map, replay } = JSON.parse(
        execFileSync(
          resolve(probe),
          ['--events-input', mayday.chart.path, slot.replay.path, slot.skin.path],
          { maxBuffer: 128 << 20, stdio: ['ignore', 'pipe', 'pipe'] },
        ),
      );
      const page = await open({ width, height });
      page.setDefaultTimeout(12000);
      await page.addInitScript(
        ({ map, replay, skin, background, theme }) => {
          localStorage.setItem('osu-toolbox.theme.v1', theme);
          const listeners = [];
          Object.assign(window, {
            isTauri: true,
            __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
            __TAURI_INTERNALS__: {
              transformCallback: (fn) => listeners.push(fn) - 1,
              unregisterCallback() {},
              async invoke(command, args) {
                switch (command) {
                  case 'plugin:event|listen':
                    return 1;
                  case 'plugin:event|unlisten':
                  case 'viewer_drop_active':
                    return;
                  case 'update_startup':
                    return { version: '0.11.1', installed: false };
                  case 'update_preferences':
                    return { mode: 'manual', always: false, configured: true };
                  case 'viewer_search':
                    return {
                      rows: [
                        {
                          id: 'local-recording',
                          hash: replay.hash,
                          mode: replay.mode,
                          player: replay.player,
                          date: replay.date,
                          title: map.title,
                          artist: map.artist,
                          mapper: map.creator,
                          difficulty: map.version,
                          mods: replay.mods,
                          modsDisplay: replay.lazer && replay.accuracy == null ? 'Unknown' : 'NM',
                          ...replay.hits,
                          filename: 'recording.osr',
                          rate: replay.rate,
                          source: 'stable',
                          rawScore: replay.score,
                          combo: replay.combo,
                          accuracy: replay.accuracy,
                          misses: replay.misses,
                        },
                      ],
                      players: [replay.player],
                      next: null,
                      unavailable: false,
                    };
                  case 'viewer_beatmap':
                    return map;
                  case 'viewer_open':
                    return { beatmap: map, replay };
                  case 'viewer_media':
                    return args.kind === 'background'
                      ? Uint8Array.from(atob(background), (c) => c.charCodeAt(0)).buffer
                      : null;
                  case 'viewer_skin':
                    return skin;
                  case 'viewer_installed_skins':
                    return { items: [], total: 0 };
                  case 'viewer_player_flag':
                    return {};
                  case 'score_sources':
                    return [];
                  default:
                    throw Error('Offline fixture: ' + command);
                }
              },
            },
          });
        },
        { map, replay, skin, background, theme },
      );
      const button = (name) => page.getByRole('button', { name, exact: true }).first();
      const shot = async (tag) =>
        page.screenshot({
          path: join(out, (toolbox ? 'toolbox' : 'standalone') + '-' + width + '-' + tag + '.png'),
        });
      try {
        await page.goto('http://localhost/' + (toolbox ? '#replay-viewer' : ''));
        await button('Open replay').click();
        await button('Change skins').click();
        await button('Import .osk').click();
        await page.waitForTimeout(1000);
        await button('Back to viewer').click();
        const seek = page.getByRole('slider', { name: 'Replay position' });
        await seek.fill('212000');
        await page.waitForTimeout(900);
        if ((await seek.inputValue()) !== '212000') throw Error('Paused timestamp mismatch');
        await page.evaluate(() => {
          for (const el of document.querySelectorAll('*')) if (el.scrollTop) el.scrollTop = 0;
        });
        await page.waitForTimeout(240);
        await shot('main');
        await button('Viewer options').click();
        await page.getByRole('dialog').last().waitFor();
        await page.waitForTimeout(350);
        await shot('options');
        await page.keyboard.press('Escape');
        await page.getByRole('dialog').last().waitFor({ state: 'hidden' });
        for (const [label, tag] of [
          ['Linked windows', 'windows'],
          ['Search replays', 'search'],
        ]) {
          if (await button('Open navigation').isVisible()) await button('Open navigation').click();
          await button(label).click();
          await page.getByRole('heading', { name: label, exact: true }).first().waitFor();
          if (tag === 'search')
            await page
              .getByRole('button', { name: /^Watch / })
              .first()
              .waitFor();
          await page.waitForTimeout(450);
          await shot(tag);
        }
        console.log('Captured', toolbox ? 'Toolbox' : 'Standalone', width, n);
      } catch (e) {
        await shot('failure');
        throw e;
      }
      await page.close();
    }
  } finally {
    await browser.close();
  }
}
