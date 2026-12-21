# Working in osu-toolbox

## Start here

The main agent owns integration and delegates only bounded edits with explicit file ownership. Subagents do not delegate. Respect the user's scope and research limits.

1. Before any coding implementation, start `project_reviewer` with the request and project context. Continue implementation alongside its risk and acceptance review. Route material findings early. Before delivery have it check the finished normal user path, address findings and disclose remaining gaps.
2. Start `feature_completeness` once, early, for new software, plans, features, workflow changes, ideas, quality-of-life work and product reviews. Use comparable products, user reports and releases. Gather design-changing findings early and the final review before delivery. Skip automatic product review for narrow fixes, maintenance or explicitly limited changes. Address in-scope gaps now. Keep extras as prioritized proposals with sources and research gaps.
3. For every new program, migration or major redesign, including planning and resumed work, involve both agents above plus `ui_workflow` and `component_reviewer`. Give them the goal, platform, scope and client constraints. Obtain a workflow and component reuse map. For an existing screen, review usage first, then supply the original screenshot for a second pass. Compare the proposals and record what to preserve under `docs/`. Include the UI and component reviewers again for material follow-up changes. Follow [the program checklist](docs/new-program.md). If a required role cannot run, report it and the missing checks.
4. Use the repo roles as configured (GPT-6.3 Astra, xhigh). The main agent keeps the original request, merges decisions, verifies shared consumers and reports evidence. Do not claim that a role ran from the existence of a config file.

## Get the user's design choice before implementation

**Every new program, UI migration or major redesign requires three visual mockups and the user's explicit choice before implementation.** This includes substantial changes to navigation, layout, visual direction or the main workflow of an existing program. Routine fixes and small refinements stay on the ordinary review path.

1. Ask `ui_designer` for three distinct layouts using the workflow and reuse map. The main agent renders three labeled mockups **A, B and C** with the same task, fictional data, window size and Toolbox palette. Vary structure or interaction. Color changes, text descriptions and the original screenshot do not count as alternatives.
2. Have `visual_design_reviewer` inspect the rendered options independently. If options are too similar or a design loses an important workflow, send the specific finding back to `ui_designer` and render the revision. Show the user all three images or directly viewable previews together, with a short trade-off for each. Ask which to build and **stop until the user explicitly chooses**. A recommendation, silence or a request for revisions is not approval.
3. Until selection, limit work to research, planning and isolated mockup artifacts. Do not run `pnpm new-program`, change product code or delegate implementation. If rendering fails, report the blocker and keep the decision open. On resumption, honor an existing explicit choice for the same scope. If none exists, present the options and wait.
4. Record the user's choice, any agreed changes and a reference to the selected mockup under `docs/` before coding. Implement that direction. Have `visual_design_reviewer` compare the rendered result with the selected mockup in both hosts before delivery. Resolve material discrepancies and report any unverified views.

## Leave an app guide for the next agent

Maintain a linked `docs/<app-id>.md` for each app. Read it before changing behavior. Update it with material workflow, storage, calculation, compatibility or dependency changes. Follow the [app documentation checklist](docs/new-program.md#maintain-the-app-guide). Record the exact reference version and commit, evidence, deliberate deviations, remaining gaps and an update procedure for ports. Keep personal data and external source checkouts out of the repo.

## Find code before writing it

On every Rust plan, change or resumption read [BACKEND.md](BACKEND.md) and run `pnpm capability <terms>`. Search names, synonyms, types, tests and callers. Reuse or extend an owner. When a gap remains and research is allowed, search GitHub and crates.io before designing a replacement. Document the API or gap and evaluation in the task. Consult `backend_reviewer` on every new program, backend migration or shared Rust API change. Require its independent Rust skill review after importing code, in addition to project review. Register real capabilities in Cargo metadata and update [TODO.md](TODO.md).

## Every program, in both hosts

- For a Windows build the user will run with their imported library, use `pnpm build:desktop` and deliver `target/release/osu-toolbox.exe` in a clearly named release folder. Debug builds read a separate development profile. Label them explicitly when needed for debugging. Never copy either profile over the other. See [shared data locations](docs/shared-score-storage.md#storage-contract).

- Use **app** in user-facing copy. Every desktop app uses the same AppShell with an app name, rail, optional footer and settings. The shell owns the order, with Settings and theme at the bottom. Set `backToToolbox="#tools"` for an embedded app. Omit it for standalone. Retain the session, focus and shared player through launcher navigation. Test both paths.
- Reuse [the shared osu! connection](docs/shared-api.md) for every online feature. Keep local work available offline. Never add per-program credentials, token IPC or an API secret to a database, web storage, log or fixture.

## Code boundaries

- Read [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md) before any UI work. Inspect `packages/ui/src/index.ts`, the implementations and `apps/showcase` before creating a component. Reuse → compose → extend centrally → add a shared primitive only if justified. Programs own workflow and placement. All controls, icons, styles and tokens live in `packages/ui`. No second UI library without explicit approval. No per-program shadcn install, theme, copied UI or direct Bits UI.
- Use the local `svelte-code-writer` and `svelte-core-bestpractices` skills, Svelte 5 runes and Svelte MCP. Use `svelte-file-editor` for delegated Svelte changes. Run the autofixer on all changed Svelte files and recheck after corrections. shadcn MCP is a Svelte reference only. UI UX Pro Max supplies targeted UX suggestions only.
- Follow `.agents/skills/rust-skills/SKILL.md` for Rust and Cargo. Keep algorithms portable, Tauri in desktop shells, and stable/lazer adapters separate. No game writes or live data in tests. Read [architecture](docs/architecture.md).
- For each Score Explorer increment, reuse suitable Rust logic after review and rebuild the UI from the shared shadcn-svelte system. The nine approved palettes already live in shared tokens. Do not transplant its stylesheets or component tree.
- Run `pnpm verify` and `python tooling/check-agents.py` before delivery. Inspect screenshot diffs before updating baselines. Exercise changed native behavior in the desktop window. See [agent setup](docs/agent-setup.md).
