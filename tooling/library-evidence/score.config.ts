import { defineConfig } from '@playwright/test';
import { fileURLToPath } from 'node:url';
const root = fileURLToPath(new URL('../../', import.meta.url));
if (!process.env.LIBRARY_EVIDENCE) throw Error('Run tooling/slint-library-check.ps1');
export default defineConfig({
  testDir: '.',
  testMatch: 'score.spec.ts',
  outputDir: process.env.LIBRARY_EVIDENCE + '/browser-run',
  workers: 1,
  reporter: 'list',
  timeout: 50000,
  use: {
    browserName: 'chromium',
    reducedMotion: 'reduce',
    colorScheme: process.env.LIBRARY_EVIDENCE_THEME === 'light' ? 'light' : 'dark',
  },
  webServer: {
    command:
      'pnpm --filter @osu-toolbox/toolbox exec vite --host 127.0.0.1 --strictPort --port 49432',
    cwd: root,
    url: 'http://127.0.0.1:49432',
    reuseExistingServer: false,
  },
});
