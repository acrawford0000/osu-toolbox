import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import tailwindcss from '@tailwindcss/vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

const renderer = process.env.OSU_REPLAY_WASM_DIR;
export default defineConfig({
  define: { __REPLAY_WASM__: JSON.stringify(!!renderer) },
  plugins: [
    !!renderer && {
      name: 'replay-wasm-assets',
      apply: 'build' as const,
      generateBundle() {
        for (const file of ['web_grid_probe.js', 'web_grid_probe_bg.wasm']) {
          this.emitFile({
            type: 'asset',
            fileName: 'replay-wgpu/' + file,
            source: readFileSync(resolve(renderer, file)),
          });
        }
      },
    },
    tailwindcss(),
    svelte({ configFile: false }),
  ],
  clearScreen: false,
  resolve: { dedupe: ['svelte'] },
  server: { watch: { ignored: ['**/src-tauri/**'] } },
});
