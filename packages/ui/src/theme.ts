import { writable } from 'svelte/store';
export const themeNames = {
  system: 'System',
  dark: 'Explorer Dark',
  light: 'Explorer Light',
  bento: 'Bento',
  serika: 'Serika Dark',
  nord: 'Nord',
  catppuccin: 'Catppuccin',
  paper: 'Paper',
  'osu-web': 'osu! Web Dark',
  discord: 'Discord Dark',
} as const;
export type Theme = keyof typeof themeNames;
export const activePalette = writable<Exclude<Theme, 'system'>>('dark');
let windowChoice: Theme | undefined;
const key = 'osu-toolbox.theme.v1';

export function readTheme(): Theme {
  if (windowChoice) return windowChoice;
  try {
    const value = localStorage.getItem(key);
    if (value && Object.hasOwn(themeNames, value)) return value as Theme;
  } catch {
    // A restricted webview can still theme the current session.
  }
  return 'system';
}

export function applyTheme(theme: Theme) {
  const id =
    theme === 'system'
      ? matchMedia('(prefers-color-scheme: dark)').matches
        ? 'dark'
        : 'light'
      : theme;
  const root = document.documentElement;
  root.dataset.theme = id;
  activePalette.set(id);
  root.dataset.scheme = id === 'light' || id === 'paper' ? 'light' : 'dark';
}

export function saveTheme(theme: Theme): boolean {
  applyTheme(theme);
  try {
    localStorage.setItem(key, theme);
    windowChoice = undefined;
    return true;
  } catch {
    windowChoice = theme;
    return false;
  }
}
