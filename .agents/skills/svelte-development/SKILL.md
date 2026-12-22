---
name: svelte-development
description: Use for creating, editing, debugging or reviewing Svelte 5 components and reactive modules (.svelte, .svelte.ts and .svelte.js) in osu-toolbox. Includes Svelte MCP validation.
---

# Svelte development

Use the public `@osu-toolbox/ui` exports and [design system](../../../DESIGN_SYSTEM.md). Keep workflow in the feature and reusable controls in `packages/ui`. shadcn MCP is a Svelte reference only.

1. Use `pnpm ui:find <terms>` to locate controls and examples. Use Svelte MCP `list-sections` and `get-documentation` for relevant topics. Reuse lookups in the current task. Fetch only the sections needed.
2. Use runes. Derive values from changing `$props()` with `$derived` or `$derived.by`. Reserve `$state` for reactive data and prefer `$state.raw` for large replaced snapshots. Keep side effects at external boundaries and clean them up. Prefer event attributes, snippets, stable keyed lists and typed context. Preserve bindable refs for focus and measurement.
3. Consult [patterns and topic links](patterns.md) only as needed for bindings, attachments, diagnostics, events, styling, reactivity or async configuration.
4. Run `pnpm svelte:validate` (one pinned MCP session, `--details` for suggestions, `--base <ref>` after commits) or use MCP `svelte-autofixer` directly on **each** changed component and Svelte module with its filename, complete source and installed Svelte version. Correct issues and repeat after edits until clear. Report any unresolved findings. Run the affected checks once across the integrated changes.

If MCP transport fails, use the pinned CLI from [config](../../../.codex/config.toml) with the same commands. Prefer file paths to avoid shell expansion of runes.

```sh
npx -y @sveltejs/mcp@0.1.31 list-sections
npx -y @sveltejs/mcp@0.1.31 get-documentation '$props,$derived'
node -p "require('svelte/package.json').version"
npx -y @sveltejs/mcp@0.1.31 svelte-autofixer path/to/File.svelte --svelte-version 5.61.0
```

Replace the example version with the installed one. Pass `--async` only when enabled in the project.
