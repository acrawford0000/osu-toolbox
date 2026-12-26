import { expect, type Page } from '@playwright/test';

export const key = 'copy:' + 'a'.repeat(32) + ':1';

export async function copies(page: Page) {
  await page.addInitScript(() => {
    const id = 'a'.repeat(32);
    const first = '1'.padStart(32, '0');
    const hashes = [first, 'f'.repeat(32), first];
    const head = { id, name: 'Practice', version: 1, count: 3, source: '' };
    Object.assign(window, {
      peerSave() {
        head.version++;
      },
      copyFixture({
        op,
        expected,
        hashes: entries,
        name,
      }: {
        op: string;
        expected: number;
        hashes: string[];
        name: string;
      }) {
        if (op === 'list') return [structuredClone(head)];
        if (op === 'maps') return [];
        if (op === 'read') return { version: head, hashes };
        if (op === 'save') {
          if (expected !== head.version) throw Error('Collection changed. Reload before saving.');
          if (JSON.stringify(entries.slice(0, -1)) !== JSON.stringify(hashes))
            throw Error('Lost entries');
          sessionStorage.setItem('added', entries.at(-1)!);
          head.version++;
          head.count = entries.length;
          return { version: head, hashes: entries };
        }
        if (op === 'createFromHashes') {
          sessionStorage.setItem('created', JSON.stringify(entries));
          return { version: { ...head, name }, hashes: entries };
        }
        throw Error(op);
      },
    });
  });
}

export async function capture(page: Page, file: string) {
  if (process.env.COPY_CAPTURE)
    await page.screenshot({
      path: process.env.COPY_CAPTURE + '/' + file + '.png',
      animations: 'disabled',
    });
}

export async function exerciseCopy(page: Page, file: string) {
  const collection = page.getByLabel('Collection', { exact: true });
  await expect(collection.locator('optgroup[label="Toolbox copies"]')).toHaveCount(1);
  await collection.selectOption(key);
  await page.getByRole('button', { name: 'Create empty copy' }).click();
  await page.getByLabel('Copy name').fill('名'.repeat(90));
  await expect(page.getByText(/Shorten the name/)).toBeVisible();
  await page.getByLabel('Copy name').fill('Warmup');
  await page.getByRole('button', { name: 'Create copy', exact: true }).click();
  await expect(page.getByText(/Created Warmup/)).toBeVisible();
  expect(await page.evaluate(() => sessionStorage.getItem('created'))).toBe('[]');
  await page.keyboard.press('Escape');
  await expect(collection).toHaveValue(key);
  await capture(page, file + '-picker');
  await page.evaluate(() => {
    Reflect.get(window, 'peerSave')();
    window.dispatchEvent(new Event('focus'));
  });
  await expect(page.getByText(/Filtering v1.*Practice v2/)).toBeVisible();
  await expect(collection).toHaveValue(key);
  await capture(page, file + '-pinned');
  const size = page.viewportSize()!;
  await page.setViewportSize({ width: 520, height: 770 });
  await expect(collection).toBeVisible();
  expect(
    await collection.evaluate((el) => el.getBoundingClientRect().right <= window.innerWidth),
  ).toBe(true);
  await capture(page, file + '-narrow');
  await page.setViewportSize(size);
}

export async function append(page: Page, file: string) {
  const add = page.getByRole('button', { name: 'Add to copy', exact: true }).first();
  await add.click();
  const dest = page.getByLabel('Destination', { exact: true });
  await dest.selectOption(key.slice(0, -1) + '2');
  const expected = (await page.getByText(/^Exact revision ·/).innerText()).split(' · ')[1];
  expect(expected).toMatch(/^[a-f0-9]{32}$/);
  await capture(page, file + '-add');
  await page.evaluate(() => Reflect.get(window, 'peerSave')());
  await page.getByRole('button', { name: 'Add difficulty', exact: true }).click();
  await expect(page.getByText(/This copy changed/)).toBeVisible();
  await page.getByRole('button', { name: 'Reload copies' }).click();
  await dest.selectOption(key.slice(0, -1) + '3');
  await page.getByRole('button', { name: 'Add difficulty', exact: true }).click();
  await expect(page.getByText(/Added to Practice · v4/)).toBeVisible();
  expect(await page.evaluate(() => sessionStorage.getItem('added'))).toBe(expected);
  await page.keyboard.press('Escape');
  await expect(add).toBeFocused();
}
