import { installWindowFullscreen } from '@osu-toolbox/score-bridge';
import { mountApp } from '@osu-toolbox/ui';
import App from './App.svelte';

installWindowFullscreen();

if (/^#preview-(?:[1-9]|10)-[a-f0-9-]{36}$/.test(location.hash)) {
  void import('@osu-toolbox/module-replay-viewer/preview').then(({ default: Replica }) =>
    mountApp(Replica),
  );
} else mountApp(App);
