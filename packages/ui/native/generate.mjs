// Keep native colours in sync with the public theme tokens.
import { readFileSync, writeFileSync } from 'node:fs';
const css = readFileSync(new URL('../src/tokens.css', import.meta.url), 'utf8');
const themes = [...css.matchAll(/:root\[data-theme='([^']+)'\],[^{]+\{([^}]+)\}/g)];
if (themes.length !== 9) throw Error('Review native palette coverage');
const roles = {
  bg: 'background',
  panel: 'card',
  text: 'foreground',
  muted: 'muted-foreground',
  border: 'border',
  accent: 'primary',
  onAccent: 'primary-foreground',
  field: 'field',
  sidebar: 'sidebar',
  hover: 'secondary',
  error: 'destructive',
};
const lines = [
  '// Generated from tokens.css by generate.mjs',
  'export global Palette {',
  '    in-out property <int> index: 0;',
];
for (const [role, token] of Object.entries(roles)) {
  const values = themes.map(([_, name, body]) => {
    const color = body
      .split('--' + token + ':')[1]
      ?.split(';')[0]
      .trim();
    if (!color?.startsWith('#')) throw Error(name + ' ' + token);
    return color;
  });
  lines.push(
    '    out property <color> ' +
      role +
      ': ' +
      values
        .map((v, i) => (i === values.length - 1 ? v : 'index == ' + i + ' ? ' + v + ' : '))
        .join('') +
      ';',
  );
}
const output = lines.join('\n') + '\n}\n';
const dest = new URL('palette.slint', import.meta.url);
if (process.argv.includes('--check')) {
  if (readFileSync(dest, 'utf8').replaceAll('\r\n', '\n') !== output)
    throw Error('Stale native colours');
} else writeFileSync(dest, output);
