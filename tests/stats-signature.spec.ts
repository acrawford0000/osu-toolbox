import { expect, test, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';
const home = 'http://127.0.0.1:4420/';
const button = (p: Page, name: string) => p.getByRole('button', { name, exact: true });
const field = (p: Page, name: string) => p.getByLabel(name, { exact: true });
const entry = (p: Page) => p.getByRole('link', { name: 'Open Stats Signature' });
const player = (p: Page) => field(p, 'Username or UID');
const base = 'https://osu-sig.s23.moe/';
const generate = (p: Page) => button(p, 'Generate links').click();

test('Stats Signature · offline keyboard workflow, seven exports, clipboard and Home', async ({
  page,
  context,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'clipboard', {
      value: {
        writeText: async (text: string) => {
          document.body.dataset.copied = text;
        },
      },
    });
  });
  const external: string[] = [];
  await context.route('https://**', (route) => {
    external.push(route.request().url());
    return route.abort();
  });
  await page.goto(home);
  await entry(page).click();
  await expect(page.getByRole('heading', { name: 'Stats Signature' })).toBeVisible();
  await expect(page.getByRole('img', { name: /Fictional KiriLoop/ })).toBeVisible();
  await expect(button(page, 'Copy')).toBeDisabled();
  await context.setOffline(true);
  await generate(page);
  await expect(player(page)).toBeFocused();
  await player(page).fill('  Test Player_ ');
  await player(page).press('Enter');
  const url = base + 'card?user=Test%20Player_&mode=std&lang=en&animation=true';
  const profile = 'https://osu.ppy.sh/u/Test%20Player_';
  const md = '![osu! signature card](' + url + ')',
    bb = '[img]' + url + '[/img]',
    html = '<img src="' + url + '" />';
  const code = page.locator('main code');
  for (const [format, plain, linked] of [
    ['Markdown', md, '[' + md + '](' + profile + ')'],
    ['HTML', html, '<a href="' + profile + '">' + html + '</a>'],
    ['BBCode', bb, '[url=' + profile + ']' + bb + '[/url]'],
  ] as const) {
    await field(page, 'Output format').selectOption(format);
    await expect(code).toHaveText(linked);
    await field(page, 'Link to profile').press('Space');
    await expect(code).toHaveText(plain);
    await field(page, 'Link to profile').click();
  }
  await field(page, 'Output format').selectOption('URL');
  await expect(code).toHaveText(url);
  await button(page, 'Copy').click();
  await expect(page.locator('body')).toHaveAttribute('data-copied', url);
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await entry(page).click();
  await expect(code).toHaveText(url);
  await expect(button(page, 'Copy')).toBeFocused();
  await field(page, 'Mode').focus();
  await page.getByRole('link', { name: 'Global Settings' }).click();
  // Let the settings route mount before going back so the editor actually remounts.
  await expect(page.getByRole('heading', { name: 'Global Settings', exact: true })).toBeVisible();
  await page.goBack();
  await expect(field(page, 'Mode')).toBeFocused();
  await player(page).fill('Next');
  await expect(code).toHaveCount(0);
  await expect(button(page, 'Copy')).toBeDisabled();
  await player(page).fill('X&mode=taiko');
  await generate(page);
  await expect(code).toHaveCount(0);
  expect(external).toEqual([]);
});

test('Stats Signature · conditional settings, linked dimensions and reset', async ({ page }) => {
  await page.goto(home + '#stats-signature');
  await player(page).fill('123456');
  const select = (name: string, value: string) => field(page, name).selectOption(value);
  const number = async (name: string, value: string) => {
    await field(page, name).fill(value);
    await field(page, name).press('Tab');
  };
  await select('Output format', 'URL');
  await select('Layout', 'full_skills');
  await select('Language', 'cn');
  await select('Hue preset', '255');
  await number('Width (px)', '1100');
  await expect(field(page, 'Height (px)')).toHaveValue('640');
  for (const label of ['Blur', 'Round avatar', 'Animation']) await field(page, label).click();
  await button(page, 'More options').click();
  for (const label of [
    'Mirror cover',
    'Replace Reaction with Memory',
    'Show chart numbers',
    'Show skill tags',
    'Cycle skills and stats',
  ])
    await field(page, label).click();
  await number('Left margin (px)', '23');
  await number('Top margin (px)', '999');
  await generate(page);
  const code = page.locator('main code');
  const common = '?user=123456&mode=std&blur=6&round_avatar=true&hue=255';
  await expect(code).toHaveText(
    base +
      'card' +
      common +
      '&w=1100&h=640&margin=999,0,0,23&flop=true&skills=true&cycleskillsstats=true&skillfigures=true&skillmemory=true&skilltags=false',
  );
  await select('Layout', 'skills');
  await select('Skills ranking', 'cycle');
  await number('Width (px)', '9999');
  await expect(field(page, 'Height (px)')).toHaveValue('6249');
  expect(
    await field(page, 'Height (px)').evaluate((el: HTMLInputElement) => el.validity.valid),
  ).toBe(true);
  await number('Height (px)', '500');
  await expect(field(page, 'Width (px)')).toHaveValue('800');
  await generate(page);
  await expect(code).toHaveText(
    base +
      'skills' +
      common +
      '&w=800&h=500&margin=999,0,0,23&flop=true&skillmemory=true&ranking_display=cycle',
  );
  await select('Mode', 'taiko');
  await expect(field(page, 'Layout')).toHaveValue('full_stats');
  await expect(field(page, 'Width (px)')).toHaveValue('1100');
  await generate(page);
  await expect(code).not.toContainText('skill');
  await select('Layout', 'mini');
  await number('Width (px)', '20');
  await expect(field(page, 'Height (px)')).toHaveValue('6');
  for (const mode of ['catch', 'mania']) {
    await select('Mode', mode);
    await generate(page);
    await expect(code).toContainText('mode=' + mode);
    await expect(code).toContainText('mini=true&w=20&h=6');
  }
  await button(page, 'Reset signature settings').click();
  await generate(page);
  await expect(code).toHaveText(base + 'card?user=123456&mode=mania&lang=en&animation=true');
  await field(page, 'Mirror cover').press('Escape');
  await expect(button(page, 'More options')).toBeFocused();
});

test('Stats Signature · explicit native open, failure recovery and narrow layout', async ({
  page,
}) => {
  await page.setViewportSize({ width: 480, height: 600 });
  await page.addInitScript(() => {
    localStorage.setItem('osu-toolbox.theme.v1', 'nord');
    Object.defineProperty(navigator, 'clipboard', {
      value: {
        writeText: async () => {
          throw Error('denied');
        },
      },
    });
  });
  await page.goto(home + '#stats-signature');
  await page.getByRole('heading', { name: 'Stats Signature' }).waitFor();
  await page.evaluate(() => {
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        invoke: async (cmd: string, args: { url: string }) => {
          if (cmd === 'open_stats_signature') document.body.dataset.opened = args.url;
          throw Error('Unavailable');
        },
      },
    });
  });
  await player(page).fill('First');
  await generate(page);
  await expect(page.locator('body')).not.toHaveAttribute('data-opened');
  await player(page).fill('Next');
  await button(page, 'Open SVG').click();
  await expect(page.locator('body')).toHaveAttribute(
    'data-opened',
    base + 'card?user=Next&mode=std&lang=en&animation=true',
  );
  await expect(page.getByText(/Could not open the browser/)).toBeVisible();
  await button(page, 'Copy').click();
  await expect(page.getByText(/Clipboard unavailable/)).toBeInViewport();
  expect(await page.evaluate(() => window.getSelection()?.toString())).toEqual(
    await page.locator('main code').textContent(),
  );
  await button(page, 'More options').click();
  for (const width of [360, 480, 800, 1024, 1280]) {
    await page.setViewportSize({ width, height: 600 });
    await expect
      .poll(() => page.evaluate(() => document.documentElement.scrollWidth))
      .toBeLessThanOrEqual(width);
  }
  const results = await new AxeBuilder({ page })
    .include('main')
    .withTags(['wcag2a', 'wcag2aa'])
    .analyze();
  expect(results.violations).toEqual([]);
});
