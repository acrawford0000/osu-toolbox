import { defineConfig } from '@playwright/test';
import { fileURLToPath } from 'node:url';
import { hostNames, hosts } from './tooling/browser-builds.mjs';

export function browserConfig(previews: string[] = hostNames) {
  if (previews.some((host) => !hostNames.includes(host))) throw new Error('Unknown preview host.');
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
    webServer: previews.map((host) => ({
      command:
        'pnpm --filter @osu-toolbox/' +
        host +
        ' exec vite preview --host 127.0.0.1 --strictPort --port ' +
        hosts[host as keyof typeof hosts],
      url: 'http://127.0.0.1:' + hosts[host as keyof typeof hosts],
      reuseExistingServer: false,
    })),
  });
}

export default browserConfig();
