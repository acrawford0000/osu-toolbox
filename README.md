# osu! Toolbox

One Rust workspace and one Svelte UI library for osu! desktop programs. This first build contains an empty Tauri shell, an internal component showcase and a program starter. It runs without an osu! installation. [Score Explorer is queued separately](https://github.com/acrawford0000/osu-toolbox/issues/1).

## Run it

Install [Node.js 24 or newer](https://nodejs.org/), pnpm 11.25.0 (`npm install --global pnpm@11.25.0`), [rustup](https://rustup.rs/) and the [Tauri desktop prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS. Use Python 3.11+ for agent checks. Rustup reads the pinned toolchain, Clippy, rustfmt and WebAssembly target from this repo.

```sh
pnpm install --frozen-lockfile
pnpm showcase
```

Open [the component showcase](http://127.0.0.1:1421) and try the theme picker. Run `pnpm desktop` in another terminal for the desktop shell. Use `pnpm dev` to preview that same shell in a browser at [port 1420](http://127.0.0.1:1420) while the desktop dev server is stopped.

![Theme picker with the nine Score Explorer palettes](tests/themes.spec.ts-snapshots/picker-win32.png)

## Start a program

Read [AGENTS.md](AGENTS.md), [the design system](DESIGN_SYSTEM.md) and [the program checklist](docs/new-program.md). After the workflow and reuse review, run `pnpm new-program <slug>` once. It creates a Svelte module and a standalone Tauri host with the shared shell, theme bootstrap and package boundaries in place. Integration into Toolbox is explicit.

| Location                                     | Responsibility                                                           |
| -------------------------------------------- | ------------------------------------------------------------------------ |
| [apps/desktop/toolbox](apps/desktop/toolbox) | Desktop host and independent Tauri configuration                         |
| [packages/ui](packages/ui)                   | Public Svelte components, shadcn-svelte sources, tokens, fonts and icons |
| [apps/showcase](apps/showcase)               | Developer-only consumer with interactive examples                        |
| [crates/osu-source](crates/osu-source)       | Portable stable/lazer input distinction only                             |
| [tooling](tooling)                           | Generator, shared Vite setup and consistency checks                      |

[Backend discovery](BACKEND.md) · [Roadmap](TODO.md) · [Architecture](docs/architecture.md) · [Agent setup](docs/agent-setup.md) · [Third-party notices](THIRD_PARTY_NOTICES.md)

## Verify a change

```sh
pnpm exec playwright install chromium
python tooling/check-agents.py
pnpm verify
```

On Linux use `pnpm exec playwright install --with-deps chromium` to install browser prerequisites. `pnpm verify` checks formatting, UI boundaries and starter tests, type checks Svelte, builds all frontends, runs Rust checks and runs the browser suite. `pnpm test` uses built output, so run `pnpm build` first when testing separately. The Windows job also compares screenshots. `pnpm build:desktop` builds the optimized Toolbox executable without installers. Releases, signing and automatic updates are separate work.

An independent community project, unaffiliated with osu! or Monkeytype.
