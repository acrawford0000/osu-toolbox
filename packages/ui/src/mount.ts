import { mount, type Component } from 'svelte';
import './styles.css';
import { applyTheme, readTheme } from './theme';
import PerformanceOverlay from './components/PerformanceOverlay.svelte';

/** Initialize the local palette before mounting a desktop or preview shell. */
export function mountApp(App: Component) {
  const target = document.getElementById('app');
  if (!target) throw new Error('The shell needs an #app mount point.');
  applyTheme(readTheme());
  mount(PerformanceOverlay, { target: document.body });
  return mount(App, { target });
}
