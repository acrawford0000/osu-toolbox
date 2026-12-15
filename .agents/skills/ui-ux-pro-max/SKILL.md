---
name: ui-ux-pro-max
description: Consult local UI UX Pro Max research when planning or reviewing a Toolbox workflow, accessibility, interactions, or Svelte patterns.
---

# UI UX Pro Max for osu! Toolbox

Read DESIGN_SYSTEM.md first. Search the bundled data for specific interaction questions, then map the advice to the public @osu-toolbox/ui inventory. Describe the user's action, failure or recovery path and how to verify it.

```sh
python .agents/skills/ui-ux-pro-max/scripts/search.py "keyboard focus dialog" --domain ux
python .agents/skills/ui-ux-pro-max/scripts/search.py "reactivity" --stack svelte
```

Use Python 3 (python3 where appropriate). The repo owns its tokens, icons, typography and visual decisions. Do not generate or persist another design system, create per-page overrides, use React shadcn examples or add libraries. Confirm Svelte guidance against the official Svelte MCP. UPSTREAM.md records the original 2.15.0 instructions for reference. This project-specific scope takes priority.
