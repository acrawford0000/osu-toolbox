import { installWindowFullscreen } from '@osu-toolbox/score-bridge';
import { mountApp } from '@osu-toolbox/ui';
import { mountScoreboard } from '@osu-toolbox/module-tournament-client/output';
import App from './App.svelte';

installWindowFullscreen();
if (!mountScoreboard()) mountApp(App);
