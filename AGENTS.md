# Working in osu-toolbox

## Track token usage for every task

The main agent runs `python tooling/usage.py` at task start, after resuming, and once more after all delegated work and checks, just before replying. This includes reviews and small fixes. The command updates the [shared local benchmark collection](docs/development-tools.md#token-usage) for the current turn and all spawned agents, including reused reviewers. Subagents do not run it. Keep one collection across chats and checkouts. Never commit session data or create a per-chat ledger. If tracking fails, retry once, continue the task and report the gap.

## Route by risk

The main agent owns delivery. Respect scope and research limits. Reassess when risk changes.

- **Routine** — local fixes, maintenance and small refinements. Work alone with the relevant skill and targeted checks.
- **Significant** — shared contracts, meaningful interaction changes or data risk. Consult only the matching reviewers below.
- **Major** — new apps, migrations, major features or redesigns. Start `project_reviewer` and all applicable specialists. For new apps include product, backend, workflow, component, design and independent visual review.

Start every new agent (including reviewers) with `fork_turns="none"` or equivalent isolation. Never forward the parent transcript without explicit user permission. Give only the task, constraints, relevant decisions, paths, ownership and acceptance checks. Start reviewers early with distinct questions. Reuse isolated threads only for same-task follow-up. Subagents never delegate. Address material findings and disclose unavailable roles or unverified paths.

- `project_reviewer` — major work or significant cross-app, security, privacy or data integrity risk. Check acceptance risks before edits and the finished user path before delivery.
- `backend_reviewer` — new apps, backend migrations, Rust imports, shared Rust APIs and architecture changes. Require independent Rust skill review after imports.
- `component_reviewer` — shared UI features and reuse decisions. `ui_workflow` — changed journeys, keyboard flow or recovery. Include both for the design gate. Use `visual_design_reviewer` independently for material visual changes.
- `feature_completeness` — once for full new-app research, targeted major feature or redesign research, or explicit product research. Skip automatic research for fixes, maintenance and explicitly limited work. Collect early design risks and final findings. Keep extras as prioritized suggestions with sources and evidence gaps.

## Keep one working brief per app

For new apps, migrations, major redesigns or work spanning sessions or teams, [maintain one brief](docs/new-program.md#maintain-the-working-brief) at `docs/briefs/<app-id>.md`. Read it on resumption. The main agent updates it at decisions, milestones and handoffs. Give fresh agents only relevant sections. Skip creating briefs for routine fixes.

## Get the user's design choice before implementation

For new apps, UI migrations and major navigation, layout or workflow redesigns, follow the [mandatory design gate](docs/new-program.md#before-scaffolding-or-implementation). Have `ui_designer` propose three distinct layouts. Render A/B/C, get independent visual review and **stop until the user explicitly chooses**. No scaffolding or implementation before recording approval. Check both hosts against the choice.

## Scope searches by host

After required discovery, start with the requested app and host. Pass these paths to searches and isolated workers. Read relevant excerpts and expand only for actual dependencies, reuse checks, cross-host changes, parity or required reviews.

- Slint UI — `modules/<app>/native`, `apps/native`, `packages/ui/native`.
- Tauri UI — `modules/<app>/src`, `apps/desktop/<app>`, `packages/ui/src`.
- Shared Rust — start at the owning crate in `crates/` and its callers. Check both adapters when changing a shared contract. Skip generated builds, dependency trees and full logs unless diagnosing them.

For explicit chat cleanup requests use the [Codex chat helper](tooling/manage-agent-chats.mjs) with Codex app tools. Preview by project-specific worker directory and title prefix, keep active and reusable threads, then archive only reviewed IDs. Store restore receipts outside Git. Never start a chat just for cleanup.

## Reuse the tooling

- Use the [task tools](docs/development-tools.md#task-tools) as needed. Start unfamiliar tasks with `pnpm task:start`, locate symbols with `pnpm inspect`, and use `pnpm task:handoff` and `pnpm agent:brief` for concise isolated delegation. Review selected notes before sharing. Use `pnpm usage:report` for token comparisons.
- Keep shared replay logic in `crates/replay-renderer`. When comparing separate host checkouts, run `pnpm replay:source <other-checkout> --require-clean` and reconcile any drift before claiming a common build. Rebuild the native adapter and WASM bundle as applicable. Verify which path the running viewer actually uses. See [renderer integration](crates/replay-renderer/README.md).
- Plan checks with `pnpm verify:smart --plan`. Use `pnpm ui:review` for visual comparisons, `pnpm db:verify` for incremental storage and `pnpm replay:parity` for simulation changes. Keep required reviews and fresh full checks. Start release preparation with `pnpm release --plan`. Only dispatch authorized builds.

When a deterministic procedure has been repeated several times, evaluate whether it should become a reusable repository script. Extend existing commands first. See [workflow commands](docs/development-tools.md) for flags, safety and limits.

- For unfamiliar work run `pnpm context <app> --topic <term>`, for controls `pnpm ui:find <terms>`, and for a reviewer handoff `pnpm review:summary`. Use the index to open relevant sources. Keep independent judgment and required reviews.
- Batch changed Svelte files with `pnpm svelte:validate`. Iterate with `pnpm test:affected` and capture UI evidence with `pnpm screenshot`. Use `pnpm verify:summary` for compact full verification or add `--changed` during development. Read failure details from the saved log. Avoid duplicate runs.
- For performance comparisons use `pnpm benchmark` suites. Before packaging use `pnpm release:prepare`. Inspect temporary outputs with `pnpm cleanup` and only remove them on request.

## Load only relevant guidance

- Read the affected app guide before behavior changes. [Maintain it](docs/new-program.md#maintain-the-app-guide) for material changes and ports. Keep personal data and upstream checkouts out of the repo.
- For ownership and host boundaries consult [architecture](docs/architecture.md). Use “app” in product copy. Preserve AppShell, navigation, focus, session and shared playback in embedded and standalone hosts. Test both.
- UI work starts with [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md), public exports and showcase. Controls, icons, tokens and styles belong in `packages/ui`. Compose or extend centrally. No copied UI, app themes, direct Bits UI, local shadcn installs or second library. Use [svelte-development](.agents/skills/svelte-development/SKILL.md) for Svelte analysis and edits, including MCP and autofixer rechecks. Use `svelte-file-editor` only for delegated edits.
- Every Rust plan, edit or resumption requires [BACKEND.md](BACKEND.md), `pnpm capability <terms>` and relevant [rust-skills](.agents/skills/rust-skills/SKILL.md) rules. Search owners, callers and tests. Follow its gap research rules. Register new capabilities in Cargo metadata and update [TODO.md](TODO.md). Keep portable algorithms separate from Tauri and stable/lazer adapters distinct. No game writes or live test data.
- Use [shared authentication](docs/shared-api.md) and preserve offline use. No per-app credentials, token IPC or secrets in storage, logs or fixtures.

## Verify

Use [`pnpm verify:changed`](CONTRIBUTING.md#verify-a-change) during development. Check the normal path, exercise changed native behavior on desktop and inspect screenshot diffs before accepting baselines. Run `python tooling/check-agents.py` for agent or skill changes. Require `pnpm verify` for final integration, major work and releases. See [agent setup](docs/agent-setup.md) for setup and probes.
