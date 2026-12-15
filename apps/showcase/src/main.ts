import { mount } from 'svelte';
import '@osu-toolbox/ui/styles.css';
import { applyTheme, readTheme } from '@osu-toolbox/ui';
import App from './App.svelte';

applyTheme(readTheme());
mount(App, { target: document.getElementById('app')! });
