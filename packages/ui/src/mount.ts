import { mount, type Component } from 'svelte';
import './styles.css';
import { applyTheme, readTheme } from './theme';

/** Initialize the local palette before mounting a desktop or preview shell. */
export function mountApp(App: Component) {
  const target = document.getElementById('app');
  if (!target) throw new Error('The shell needs an #app mount point.');
  applyTheme(readTheme());
  return mount(App, { target });
}
