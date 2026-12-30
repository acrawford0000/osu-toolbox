import { mkdtempSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';
import { themeNames } from '../packages/ui/src/theme.ts';
import { hostNames, hostPath, prepareBuilds } from './browser-builds.mjs';
import { launcherApps } from './catalog.mjs';
import { workDir } from './work-files.mjs';

const usage =
  'pnpm screenshot [--app <launcher-id>|toolbox|showcase] [--route #components] [--theme dark,light] ' +
  '[--viewport 1200x860,800x650] [--ready selector] [--plan] [--reuse]';

export function capturePlan({
  app = 'showcase',
  route = '',
  theme = 'dark,light',
  viewport = '1200x860',
  ready,
}) {
  if (route && !/^#[a-z\d][a-z\d-]*$/i.test(route))
    throw new Error('Route must be an app hash such as #components.');
  const host = app === 'showcase' ? 'showcase' : 'toolbox';
  if (!hostNames.includes(app)) {
    const ids = launcherApps().map(({ id }) => id);
    if (!ids.includes(app))
      throw new Error('Unknown app. Use ' + [...hostNames, ...ids].join(', ') + '.');
    if (route && route !== '#' + app) throw new Error('Conflicting route for ' + app + '.');
    route = '#' + app;
  }
  const themes = [...new Set(theme.split(','))];
  if (themes.some((name) => name === 'system' || !Object.hasOwn(themeNames, name)))
    throw new Error(
      'Use theme names from ' +
        Object.keys(themeNames)
          .filter((n) => n !== 'system')
          .join(', ') +
        '.',
    );
  const viewports = [...new Set(viewport.split(','))].map((size) => {
    const match = /^(\d{3,4})x(\d{3,4})$/.exec(size);
    const width = Number(match?.[1]);
    const height = Number(match?.[2]);
    if (!match || width < 320 || height < 240 || width > 3840 || height > 2160)
      throw new Error('Use WIDTHxHEIGHT between 320x240 and 3840x2160.');
    return { width, height };
  });
  if (viewports.length * themes.length > 24)
    throw new Error('Choose at most 24 viewport and theme combinations.');
  return { app, host, route, themes, viewports, ready };
}

export async function capture(options, review) {
  const { chromium } = await import('@playwright/test');
  const { preview } = await import('vite');
  const server = await preview({
    root: hostPath(options.host),
    appType: 'spa',
    preview: { host: '127.0.0.1', port: 0, strictPort: true },
  });
  try {
    const address = server.httpServer.address();
    if (!address || typeof address === 'string') throw new Error('No local preview address.');
    const origin = 'http://127.0.0.1:' + address.port;
    const browser = await chromium.launch();
    try {
      const root = workDir('screenshots');
      const folder = mkdtempSync(join(root, options.app + '-'));
      for (const viewport of options.viewports) {
        for (const theme of options.themes) {
          const context = await browser.newContext({
            viewport,
            deviceScaleFactor: 1,
            reducedMotion: 'reduce',
            serviceWorkers: 'block',
          });
          try {
            // This browser has an empty profile and uses local demo content only.
            await context.route('**/*', (route) => {
              const url = new URL(route.request().url());
              return url.origin === origin ? route.continue() : route.abort();
            });
            const page = await context.newPage();
            page.setDefaultTimeout(15000);
            // Compact Toolbox routes put the theme chooser inside a closed drawer.
            if (review || options.host === 'toolbox')
              await page.addInitScript(
                (value) => localStorage.setItem('osu-toolbox.theme.v1', value),
                theme,
              );
            await page.goto(origin + '/' + options.route, { waitUntil: 'load', timeout: 15000 });
            if (options.route && new URL(page.url()).hash !== options.route)
              throw new Error('The app redirected away from ' + options.route + '.');
            await page.getByRole('main').waitFor();
            if (!review && options.host === 'showcase') {
              await page.getByRole('button', { name: /^Change theme,/ }).click();
              await page
                .getByRole('dialog')
                .getByRole('button', { name: themeNames[theme], exact: true })
                .click();
            }
            await page.waitForFunction(
              (id) => document.documentElement.dataset.theme === id,
              theme,
            );
            if (options.ready) await page.locator(options.ready).waitFor();
            await page.evaluate(() => document.fonts.ready);
            const output = join(
              folder,
              theme + '-' + viewport.width + 'x' + viewport.height + '.png',
            );
            const image = await page.screenshot({
              path: output,
              animations: 'disabled',
              caret: 'hide',
            });
            if (review) await review({ page, output, image, theme, viewport });
            else console.log(output);
          } finally {
            await context.close();
          }
        }
      }
    } finally {
      await browser.close();
    }
  } finally {
    await server.close();
  }
}

async function main() {
  const { values } = parseArgs({
    options: {
      app: { type: 'string' },
      route: { type: 'string' },
      theme: { type: 'string' },
      viewport: { type: 'string' },
      ready: { type: 'string' },
      plan: { type: 'boolean' },
      reuse: { type: 'boolean' },
      help: { type: 'boolean' },
    },
  });
  if (values.help) return console.log(usage);
  const plan = capturePlan(values);
  if (values.plan) return console.log(JSON.stringify(plan, null, 2));
  if (prepareBuilds([plan.host], values.reuse)) await capture(plan);
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
  try {
    await main();
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
