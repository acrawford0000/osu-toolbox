import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: 'tests',
  forbidOnly: !!process.env.CI,
  reporter: 'list',
  use: {
    browserName: 'chromium',
    viewport: { width: 1200, height: 860 },
    reducedMotion: 'reduce',
    trace: 'retain-on-failure',
  },
  expect: { toHaveScreenshot: { animations: 'disabled', maxDiffPixelRatio: 0.001 } },
  webServer: [
    'toolbox',
    'showcase',
    'score-explorer',
    'chart',
    'beatmap-explorer',
    'replay-viewer',
    'skin-studio',
  ].map((app, index) => ({
    command:
      'pnpm --filter @osu-toolbox/' +
      app +
      ' exec vite preview --host 127.0.0.1 --strictPort --port ' +
      (4420 + index),
    url: 'http://127.0.0.1:' + (4420 + index),
    reuseExistingServer: false,
  })),
});
