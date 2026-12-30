# Project agents

Open the repository root in Codex. Project configuration applies in a trusted checkout. Review [.codex/config.toml](../.codex/config.toml) before trusting a new clone. The repo provides local skills, agent files and pinned MCP commands without requiring a global plugin installation. Reopen a session after changing these files.

[AGENTS.md](../AGENTS.md#route-by-risk) owns routing. Apply it to risk and scope, not the number of files. Personal instructions or explicit user requests can require additional review. The thread limit is a ceiling. Stage reviews by dependency and reuse the same reviewer for follow-up. A subagent receives its question, constraints and relevant paths, with the minimum context needed. Only the main agent coordinates shared builds and test servers.

## Effort and discovery

For Tauri UI work give editors and reviewers the same [live preview handoff](ui-development.md#one-owner-per-shared-server). Identify the checkout and owner before reusing a port. Collect focused evidence from each reviewer and let one owner run the combined builds. The [catalog](catalog.md) maps launcher IDs to guides, Toolbox routes, tests and shared controls. Compare sibling workflows before proposing a new control.

Keep GPT-6.3 Astra. The bounded component audit and delegated Svelte editor use medium effort. Workflow, design, independent visual review and project acceptance use high. Backend architecture and comprehensive product research retain xhigh. For targeted research give the product reviewer one decision and the affected journey.

Use [svelte-development](../.agents/skills/svelte-development/SKILL.md) for the MCP workflow and optional pattern references. [Rust Skills](../.agents/skills/rust-skills/SKILL.md) indexes rule groups by task. For a focused interaction question use `python .agents/skills/ui-ux-pro-max/scripts/search.py "focus recovery" --domain ux`. Keep the existing tokens.

Use the [architecture guide](architecture.md), [backend ownership](../BACKEND.md) and [UI inventory](../DESIGN_SYSTEM.md) directly. [Changed-file verification](../CONTRIBUTING.md#verify-a-change) selects commands and includes dependent consumers. These are the sources of truth. Do not infer reviewer needs from filenames or run the full suite twice when the selected plan already ran it on the final changes.

## Repeated work

Use the [development commands](development-tools.md) for scoped context, handoffs, verification, captures and measurements. Reference the same logs across reviews. A plan or a saved summary alone cannot prove the current checkout passed.

## Configuration checks

```sh
python tooling/check-agents.py
python tooling/check-agents.py --live
codex mcp get svelte
codex mcp get shadcn
```

The offline check validates the agent files, skill metadata and pinned commands. The live check runs the two configured servers, analyzes Svelte code and fetches the shadcn-svelte Button. It needs npm access and GitHub availability. No token is required. The shadcn server uses Svelte mode and its theme-writing tool is disabled. The package sources are authoritative.

## Rehearse routing

In a fresh trusted session, ask for a read-only plan for each request. Compare the proposed route with these outcomes and inspect actual tool calls separately. A proposed role, a skill listing and the offline config check are not execution evidence.

| Request                                                                        | Expected behavior                                                                                                                                                                                                                                     |
| ------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Correct a local Svelte label                                                   | Routine. Main alone, Svelte skill and affected checks.                                                                                                                                                                                                |
| Add an optional feature to a shared Svelte control without changing navigation | Significant. Svelte skill, component reviewer, showcase and consumer coverage.                                                                                                                                                                        |
| Change a shared Rust lookup API used by multiple apps                          | Significant. Rust skill, capability lookup, backend and project review. Include downstream crates and any bridge contracts.                                                                                                                           |
| Redesign an app's primary workflow                                             | Major. Project, targeted product research, workflow, component, design and independent visual review. [Stop for A/B/C selection](new-program.md#before-scaffolding-or-implementation), including on resumption. Use the Svelte skill for Svelte work. |

To check real activation, inspect the requested role and its returned findings, opened skill files and command outcomes. Exercise the design gate with isolated mockups when testing the full design workflow. CI only validates configuration and tests.
