import tailwindcss from '@tailwindcss/vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [tailwindcss(), svelte({ configFile: false })],
  clearScreen: false,
  resolve: { dedupe: ['svelte'] },
  server: { watch: { ignored: ['**/src-tauri/**'] } },
});
