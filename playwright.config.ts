import { defineConfig } from '@playwright/test';
import { fileURLToPath } from 'node:url';
import { hostNames, hosts } from './tooling/browser-builds.mjs';

export function browserConfig(apps: string[] = hostNames) {
  return defineConfig({
    testDir: fileURLToPath(new URL('./tests', import.meta.url)),
    outputDir: fileURLToPath(new URL('./test-results', import.meta.url)),
    forbidOnly: !!process.env.CI,
    reporter: 'list',
    use: {
      browserName: 'chromium',
      viewport: { width: 1200, height: 860 },
      reducedMotion: 'reduce',
      trace: 'retain-on-failure',
    },
    expect: { toHaveScreenshot: { animations: 'disabled', maxDiffPixelRatio: 0.001 } },
    webServer: apps.map((app) => ({
      command:
        'pnpm --filter @osu-toolbox/' +
        app +
        ' exec vite preview --host 127.0.0.1 --strictPort --port ' +
        hosts[app as keyof typeof hosts],
      url: 'http://127.0.0.1:' + hosts[app as keyof typeof hosts],
      reuseExistingServer: false,
    })),
  });
}

export default browserConfig();
