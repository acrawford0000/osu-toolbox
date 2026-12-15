# Working in osu-toolbox

## Start here

The main agent owns integration and delegates only bounded edits with explicit file ownership. Subagents do not delegate. Respect the user's scope and research limits.

1. Before any coding implementation, start `project_reviewer` with the request and project context. Continue implementation alongside its risk and acceptance review. Route material findings early. Before delivery have it check the finished normal user path, address findings and disclose remaining gaps.
2. Start `feature_completeness` once, early, for new software, plans, features, workflow changes, ideas, quality-of-life work and product reviews. Use comparable products, user reports and releases. Gather design-changing findings early and the final review before delivery. Skip automatic product review for narrow fixes, maintenance or explicitly limited changes. Address in-scope gaps now. Keep extras as prioritized proposals with sources and research gaps.
3. **Every new program or migration, including planning**, needs both agents above plus `ui_workflow` and `component_reviewer`. This also applies to a resumed program addition. Get the workflow and reuse map before choosing the UI. For existing screens, first ask for a workflow based on usage alone. Then supply the original screenshot for a second pass. Compare both proposals and record the decision under docs before coding. Include UI and component reviewers again for material follow-up changes. Give them the user goal, platform, scope, existing views and client constraints. Check the result against [the program checklist](docs/new-program.md) before delivery. Explicit user limits take priority. If a required role cannot run, report that and the missing checks.
4. Use the repo roles as configured (GPT-6.3 Astra, xhigh). The main agent keeps the original request, merges decisions, verifies shared consumers and reports evidence. Do not claim that a role ran from the existence of a config file.

## Find code before writing it

On every Rust plan, change or resumption read [BACKEND.md](BACKEND.md) and run `pnpm capability <terms>`. Search names, synonyms, types, tests and callers. Reuse or extend an owner. When a gap remains and research is allowed, search GitHub and crates.io before designing a replacement. Document the API or gap and evaluation in the task. Consult `backend_reviewer` on every new program, backend migration or shared Rust API change. Require its independent Rust skill review after importing code, in addition to project review. Register real capabilities in Cargo metadata and update [TODO.md](TODO.md).

## Code boundaries

- Read [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md) before any UI work. Inspect `packages/ui/src/index.ts`, the implementations and `apps/showcase` before creating a component. Reuse → compose → extend centrally → add a shared primitive only if justified. Programs own workflow and placement. All controls, icons, styles and tokens live in `packages/ui`. No second UI library without explicit approval. No per-program shadcn install, theme, copied UI or direct Bits UI.
- Use the local `svelte-code-writer` and `svelte-core-bestpractices` skills, Svelte 5 runes and Svelte MCP. Use `svelte-file-editor` for delegated Svelte changes. Run the autofixer on all changed Svelte files and recheck after corrections. shadcn MCP is a Svelte reference only. UI UX Pro Max supplies targeted UX suggestions only.
- Follow `.agents/skills/rust-skills/SKILL.md` for Rust and Cargo. Keep algorithms portable, Tauri in desktop shells, and stable/lazer adapters separate. No game writes or live data in tests. Read [architecture](docs/architecture.md).
- For each Score Explorer increment, reuse suitable Rust logic after review and rebuild the UI from the shared shadcn-svelte system. The nine approved palettes already live in shared tokens. Do not transplant its stylesheets or component tree.
- Run `pnpm verify` and `python tooling/check-agents.py` before delivery. Inspect screenshot diffs before updating baselines. Exercise changed native behavior in the desktop window. See [agent setup](docs/agent-setup.md).
