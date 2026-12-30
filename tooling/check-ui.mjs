import { globSync, readFileSync } from 'node:fs';
import { posix } from 'node:path';
import { parse } from 'svelte/compiler';
import ts from 'typescript';

const ui = '@osu-toolbox/ui';
const stylesheet = /\.(css|pcss|postcss|s[ac]ss|less|styl|stylus)$/i;

function names(list) {
  return new Set(list.trim().split(/\s+/));
}

const controls = names(`
  button input textarea select option optgroup datalist dialog meter progress svg
  table thead tbody tfoot tr th td caption col colgroup
`);
const roles = names(`
  button checkbox combobox listbox option radio radiogroup slider spinbutton switch
  searchbox textbox progressbar meter dialog alertdialog tab tablist menu menubar
  menuitem menuitemcheckbox menuitemradio table grid gridcell row rowgroup cell
  columnheader rowheader tree treeitem treegrid
`);
// Package names or scopes. Review new UI dependencies here when adding shared controls.
const uiPackages = names(`
  @lucide lucide lucide-svelte @iconify @heroicons @phosphor-icons
  bits-ui shadcn-svelte shadcn @melt-ui @skeletonlabs @radix-ui flowbite-svelte svelte-sonner
  daisyui tailwindcss @tailwindcss tailwind-merge tailwind-variants tw-animate-css clsx
  class-variance-authority @fontsource @fontsource-variable
`);

function inspect(file, source) {
  const errors = [];
  function report(offset, reason) {
    const line = source.slice(0, offset).split('\n').length;
    errors.push(`${file}:${line}: ${reason}`);
  }

  function dependency(specifier, offset) {
    if (!specifier || specifier === ui || specifier === `${ui}/styles.css`) return;
    const [name] = specifier.replaceAll('\\', '/').split(/[?#]/);
    const path = name.startsWith('.') ? posix.join(posix.dirname(file), name) : name;
    if (
      name === ui ||
      name.startsWith(`${ui}/`) ||
      /(^|\/)(packages|components)\/ui(\/|$)/.test(path)
    ) {
      report(offset, `Use the public ${ui} exports instead of ${specifier}.`);
    } else if (stylesheet.test(name) || uiPackages.has(name.split('/')[0])) {
      report(offset, `Keep ${specifier} in packages/ui.`);
    }
  }

  function element(tag, offset) {
    if (controls.has(tag?.toLowerCase())) report(offset, `Use ${ui} instead of <${tag}>.`);
    if (tag?.toLowerCase() === 'style') report(offset, 'Keep styles in packages/ui.');
  }

  function attribute(name, value, offset) {
    const tokens = value?.toLowerCase().split(/\s+/) ?? [];
    if (['class', 'classname', 'style'].includes(name) || name.startsWith('--')) {
      report(offset, `Use a shared variant instead of a ${name} override.`);
    } else if (name === 'role' && tokens.some((role) => roles.has(role))) {
      report(offset, `Use ${ui} instead of role="${value}".`);
    } else if (name === 'rel' && tokens.includes('stylesheet')) {
      report(offset, `Import ${ui}/styles.css instead of linking a stylesheet.`);
    }
  }

  // Check standalone modules and both kinds of Svelte script with the same rules.
  function script(text, offset = 0) {
    const ast = ts.createSourceFile(file, text, ts.ScriptTarget.Latest);
    function visit(node) {
      const position = () => offset + node.getStart(ast);
      if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) {
        dependency(node.moduleSpecifier?.text, position());
      } else if (ts.isExternalModuleReference(node)) {
        dependency(node.expression.text, position());
      } else if (ts.isImportTypeNode(node)) {
        dependency(node.argument.literal?.text, position());
      } else if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
        if (/^[a-z]/.test(node.tagName.text ?? '')) element(node.tagName.text, position());
      } else if (ts.isJsxAttribute(node)) {
        attribute(node.name.getText(ast).toLowerCase(), node.initializer?.text, position());
      } else if (ts.isCallExpression(node)) {
        const call = node.expression;
        const [first, second] = node.arguments;
        const literal = first && ts.isStringLiteralLike(first) ? first.text : undefined;
        if (call.kind === ts.SyntaxKind.ImportKeyword || call.text === 'require') {
          dependency(literal, position());
        } else if (call.name?.text === 'createElement') {
          element(literal, position());
        } else if (call.name?.text === 'setAttribute' && literal) {
          attribute(
            literal.toLowerCase(),
            second && ts.isStringLiteralLike(second) ? second.text : undefined,
            position(),
          );
        } else if (
          call.expression?.name?.text === 'classList' &&
          ['add', 'remove', 'toggle', 'replace'].includes(call.name?.text)
        ) {
          report(position(), 'Keep class mutations in packages/ui.');
        } else if (call.expression?.name?.text === 'style' && call.name?.text === 'setProperty') {
          report(position(), 'Keep style mutations in packages/ui.');
        }
      } else if (
        ts.isBinaryExpression(node) &&
        node.operatorToken.kind === ts.SyntaxKind.EqualsToken
      ) {
        if (node.left.name?.text === 'className' || node.left.expression?.name?.text === 'style') {
          report(position(), 'Keep DOM styling in packages/ui.');
        }
      }
      ts.forEachChild(node, visit);
    }
    visit(ast);
  }

  function literal(node) {
    if (node?.type === 'Text') return node.data;
    if (node?.type === 'ExpressionTag') return literal(node.expression);
    if (node?.type === 'Literal' && typeof node.value === 'string') return node.value;
    if (node?.type === 'TemplateLiteral' && !node.expressions.length) {
      return node.quasis[0].value.cooked;
    }
  }

  function markup(node) {
    if (!node || typeof node !== 'object') return;
    if (node.type === 'Script') {
      const { start, end } = node.content;
      return script(source.slice(start, end), start);
    }
    if (
      node.type === 'StyleSheet' ||
      node.type === 'StyleDirective' ||
      node.type === 'ClassDirective'
    ) {
      return report(node.start, 'Keep styles and class directives in packages/ui.');
    }
    if (node.type === 'RegularElement') element(node.name, node.start);
    if (node.type === 'SvelteElement') element(literal(node.tag), node.start);
    if (node.type === 'ImportExpression') dependency(literal(node.source), node.start);
    if (node.type === 'Attribute') {
      const value = Array.isArray(node.value)
        ? node.value.map(literal).join('')
        : literal(node.value);
      attribute(node.name.toLowerCase(), value, node.start);
    }
    if (node.type === 'SpreadAttribute' && node.expression.type === 'ObjectExpression') {
      for (const property of node.expression.properties) {
        const key = literal(property.key) ?? property.key?.name;
        if (key) attribute(key.toLowerCase(), literal(property.value), property.start);
      }
    }
    for (const child of Object.values(node)) markup(child);
  }

  if (file.endsWith('/package.json')) {
    const manifest = JSON.parse(source);
    for (const field of [
      'dependencies',
      'devDependencies',
      'peerDependencies',
      'optionalDependencies',
    ]) {
      for (const [name, version] of Object.entries(manifest[field] ?? {})) {
        const offset = source.indexOf(JSON.stringify(name));
        dependency(name, offset);
        if (version.startsWith('npm:')) dependency(version.slice(4).replace(/@[^/]*$/, ''), offset);
      }
    }
  } else if (/\.(svelte|html)$/.test(file)) {
    markup(parse(source, { modern: true }));
  } else {
    script(source);
  }
  return errors;
}

const files = globSync(['components.json', '{apps,modules,packages}/**/*'], {
  exclude: [
    'packages/ui/**',
    '**/node_modules/**',
    '**/dist/**',
    '**/.svelte-kit/**',
    '**/target/**',
    '**/coverage/**',
  ],
});
const problems = [];
if (files.length === 0) problems.push('Run the UI reuse check from the workspace root.');
for (const entry of files.sort()) {
  const file = entry.replaceAll('\\', '/');
  if (file.startsWith('apps/desktop/') && !file.startsWith('apps/desktop/toolbox/')) continue;
  if (stylesheet.test(file) || posix.basename(file) === 'components.json') {
    problems.push(`${file}: Keep styles and shadcn configuration in packages/ui.`);
  } else if (file.endsWith('/package.json') || /\.(svelte|html|[cm]?[jt]sx?)$/.test(file)) {
    try {
      problems.push(...inspect(file, readFileSync(file, 'utf8')));
    } catch (error) {
      problems.push(`${file}:${error.start?.line ?? 1}: ${error.message}`);
    }
  }
}
if (problems.length) {
  console.error(problems.join('\n'));
  process.exitCode = 1;
} else {
  console.log('UI reuse check passed.');
}
