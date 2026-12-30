# Contributing to osu! Toolbox

## Build from source

For frontend-only work start with [Fast UI development](docs/ui-development.md). Use one live Vite server and share it across reviewers in the same checkout. The [documentation hub](docs/README.md) links app guides, components, verification and data owners.

Install [Node.js 24 or newer](https://nodejs.org/), pnpm 11.25.0 (`npm install --global pnpm@11.25.0`), [rustup](https://rustup.rs/) and the [Tauri desktop prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS. Use Python 3.11+ for agent checks. Rustup reads the pinned toolchain, Clippy, rustfmt and WebAssembly target from this repo.

For Toolbox and Replay Viewer desktop builds install the matching CLI with `cargo install wasm-bindgen-cli --version 0.2.130 --locked` or point `WASM_BINDGEN` at that version. Set `OSU_REPLAY_COMPATIBILITY=1` for a build without the shared renderer. See the [desktop renderer checks](tooling/native-grid/README.md).

```sh
pnpm install --frozen-lockfile
pnpm desktop
```

Use `pnpm dev` to preview Toolbox in a browser at [port 1420](http://127.0.0.1:1420) when desktop dev is stopped. Run `pnpm showcase` for [the component showcase](http://127.0.0.1:1421).

## Start a program

Read [AGENTS.md](AGENTS.md), [the design system](DESIGN_SYSTEM.md) and [the program checklist](docs/new-program.md). Follow the design selection process in those guides before running `pnpm new-program <slug>` once. It creates one Svelte module. Register it in the unified Toolbox with its app guide, launcher route and browser test.

| Location                                                                                                                                   | Responsibility                                                                   |
| ------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------- |
| [apps/desktop/toolbox](apps/desktop/toolbox)                                                                                               | Unified Tauri host, launcher and application configuration                       |
| [modules](modules) and [catalog](docs/catalog.md)                                                                                          | Feature modules, guides, launcher routes and tests                               |
| [apps/native](apps/native)                                                                                                                 | Slint frontend with shared Rust services                                         |
| [chart-bridge](packages/chart-bridge), [chart-engine](crates/chart-engine), [chart-data](crates/chart-data), [osu-track](crates/osu-track) | Comparison session, typed native operations, metric history and osu!track access |
| [crates/osu-api](crates/osu-api) and [api-bridge](packages/api-bridge)                                                                     | Shared osu! client, OS credential storage and connection settings                |
| [packages/score-bridge](packages/score-bridge)                                                                                             | Managed scores, native folder selection and IPC                                  |
| [crates/osu-scores](crates/osu-scores)                                                                                                     | Portable rulesets, typed plays and hit accuracy                                  |
| [crates/score-cache](crates/score-cache)                                                                                                   | Safe snapshot adapter for a closed Score Explorer SQLite library                 |
| [crates/score-engine](crates/score-engine)                                                                                                 | Managed library, coordinated imports and score services                          |
| [crates/osu-stable](crates/osu-stable), [osu-lazer](crates/osu-lazer), [osu-media](crates/osu-media)                                       | Shared game readers, checked paths and beatmap metadata                          |
| [packages/score-queries](packages/score-queries)                                                                                           | Headless score history, filters, paging, comparisons and retry analysis          |
| [packages/ui](packages/ui)                                                                                                                 | Public Svelte components, shadcn-svelte sources, tokens, fonts and icons         |
| [apps/showcase](apps/showcase)                                                                                                             | Developer-only consumer with interactive examples                                |
| [crates/osu-source](crates/osu-source)                                                                                                     | Portable stable/lazer input distinction only                                     |
| [tooling](tooling)                                                                                                                         | Generator, shared Vite setup and consistency checks                              |

[Backend discovery](BACKEND.md) · [Roadmap](TODO.md) · [Architecture](docs/architecture.md) · [Agent setup](docs/agent-setup.md) · [Third-party notices](THIRD_PARTY_NOTICES.md)

## Verify a change

See [development commands](docs/development-tools.md) for focused tests, verification logs, screenshots and performance comparisons.

```sh
pnpm exec playwright install chromium
pnpm verify:changed --plan
pnpm verify:changed
pnpm verify
```

During development, `verify:changed` considers staged, unstaged and untracked files against HEAD. After a commit use `pnpm verify:changed --base HEAD~1` or supply the branch point for a series. Review the plan before long runs. Agent and skill changes include `python tooling/check-agents.py`. UI checks cover feature modules through Toolbox and the component showcase. Portable Rust changes run workspace checks including dependent crates. Bridge, host integration, mixed and unknown changes fall back to full verification. Run `pnpm verify` for final integration, including before merging or releasing. Check the actual changed workflow as well.

For Windows builds used with an existing library, run `pnpm build:desktop` and deliver `target/release/osu-toolbox.exe` in a clearly named release folder. Label debug builds explicitly. Never copy the [development and release profiles](docs/shared-score-storage.md#storage-contract) over each other.

On Linux use `pnpm exec playwright install --with-deps chromium` to install browser prerequisites. `pnpm verify` checks formatting, UI boundaries and starter tests, type checks Svelte, builds Toolbox and the showcase, runs Rust checks on Toolbox, Slint and shared crates and runs the browser suite. `pnpm test` uses built output, so run `pnpm build` first when testing separately. The Windows job also compares screenshots. `pnpm build:desktop` builds the optimized Toolbox executable without installers. Releases, signing and automatic updates are separate work.
