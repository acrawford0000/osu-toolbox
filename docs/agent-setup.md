# Project agents

Open the repository root in Codex. Project configuration applies in a trusted checkout. Review [.codex/config.toml](../.codex/config.toml) before trusting a new clone. The repo provides local skills, agent files and pinned MCP commands without requiring a global plugin installation. Reopen a session after changing these files.

| Role                   | When to consult                                                                     |
| ---------------------- | ----------------------------------------------------------------------------------- |
| project_reviewer       | Before implementation and again through the finished user path                      |
| feature_completeness   | Once early for a new program or feature, with research and a final review           |
| ui_workflow            | Before selecting a workflow, then on important user-path changes                    |
| component_reviewer     | Before choosing controls, then on the shared UI and screenshots                     |
| ui_designer            | Three alternative desktop layouts, then details for the user's chosen direction     |
| visual_design_reviewer | Independent review of all three mockups and the result against the user's choice    |
| backend_reviewer       | Before new programs, Rust imports or shared API changes, and again after extraction |
| svelte-file-editor     | Delegated Svelte implementation and autofixer validation                            |

All repo roles use GPT-6.3 Astra with xhigh reasoning. Discovery is scoped to Codex. Other tools should read [AGENTS.md](../AGENTS.md) and use the same CLI checks. CI cannot prove that a person or agent actually consulted a reviewer.

```sh
python tooling/check-agents.py
python tooling/check-agents.py --live
codex mcp get svelte
codex mcp get shadcn
```

The offline check validates the agent files, skill metadata and pinned commands. The live check runs the two configured servers, analyzes Svelte code and fetches the shadcn-svelte Button. It needs npm access and GitHub availability. No token is required. The shadcn server uses Svelte mode and its theme-writing tool is disabled. The package sources are authoritative.

Use [Rust Skills](../.agents/skills/rust-skills/SKILL.md) and both Svelte skills in [.agents/skills](../.agents/skills). The Svelte plugin's two skills, MCP and editor role are provided locally. For the fallback CLI run `npx -y @sveltejs/mcp@0.1.31 svelte-autofixer path/to/File.svelte --svelte-version 5.61.0` with the installed version. Keep bindable element refs where the shared control must forward DOM focus or measurements.

[UI UX Pro Max](../.agents/skills/ui-ux-pro-max/SKILL.md) is scoped to interaction research. Use `python .agents/skills/ui-ux-pro-max/scripts/search.py "focus recovery" --domain ux` or `--stack svelte`. Use the repository’s tokens in every program. Generating separate design systems would defeat the reuse contract.

## Rehearsal for future agents

In a fresh session, request a new program or a major redesign. Check the [design choice process](../AGENTS.md#get-the-users-design-choice-before-implementation) by confirming that three labeled visuals appear together with trade-offs and the agent waits for your choice before scaffolding or coding. Resume without choosing and confirm that implementation stays paused. A routine label correction should skip this step.

Ask a fresh session to plan a collection lookup without edits. Verify that it calls the planning and backend review roles, uses `pnpm capability`, distinguishes registered APIs from external leads, finds existing controls and explains missing behavior. Replay after changing agent instructions. The root instructions are deliberately short because [Codex loads them along the launch path](https://learn.chatgpt.com/docs/agent-configuration/agents-md).
