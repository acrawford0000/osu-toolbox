import { installWindowFullscreen } from '@osu-toolbox/score-bridge';
import { mountApp } from '@osu-toolbox/ui';
import { mountScoreboard } from '@osu-toolbox/module-tournament-client/output';
import App from './App.svelte';

import { mountCounter } from '@osu-toolbox/module-pp-counter/output';
import { ppHost } from './pp-counter';

if (!mountCounter(ppHost)) {
  installWindowFullscreen();
  if (!mountScoreboard()) {
    if (/^#preview-(?:[1-9]|10)-[a-f0-9-]{36}$/.test(location.hash)) {
      void import('@osu-toolbox/module-skin-studio/preview').then(({ default: Replica }) =>
        mountApp(Replica),
      );
    } else mountApp(App);
  }
}
