# osu! Toolbox

[Skin Studio](docs/skin-studio.md) edits working copies of stable and lazer skins. Open it from Tools or an installed Replay Viewer skin to preview, mix, favorite and export assets.

[Replay Viewer](docs/replay-viewer.md) plays stable and lazer replays locally. Choose **Open Replay Viewer** or **Watch replay** in a score’s details. Open **Compare** to load a second attempt on the same map. Both cursors follow one playhead, with separate colors and trails.

[Beatmap Explorer](docs/beatmap-explorer.md) maps every indexed difficulty, including unplayed maps. Select **Open Beatmap Explorer**. If the index is empty or predates mode and set detection, choose **Refresh library** once. Select a circle and open the difficulty count to inspect its mapset. Search with **/** or switch to **List** for an exact match. **Analyze local maps** optionally estimates missing gameplay tags.

[Mapset Verifier](docs/mapset-verifier.md) is available inside Toolbox. Select **Open Mapset Verifier → Try example** for a guided starting point, or check a saved stable or lazer mapset directly. Start with **Findings**, step through times in **Timeline**, or use the **Difficulty matrix** to compare checks across the entire set. This is an early implementation with [measured coverage](docs/mapset-verifier-parity.csv). Always review skipped checks and mapping intent yourself.

[Score Explorer](docs/score-explorer.md) and [osu! Chart](docs/osu-chart.md) run inside Toolbox and as standalone Tauri apps. They share a Rust workspace, Svelte UI library, sidebar, music player and optional [osu! API connection](docs/shared-api.md). The internal showcase and app generator are for contributors.

![Score Explorer in Explorer Dark](tests/score-explorer.spec.ts-snapshots/explorer-dark-win32.png)

Choose **Browse music** in the Toolbox sidebar to [search songs or shuffle a collection](docs/music.md), even if you have never saved a score. Open a play in Score Explorer and choose **Play song** to switch tracks. Audio continues across apps in the same window. Use **Filters → Collection** to include or exclude exact difficulties.

## Run it

Install [Node.js 24 or newer](https://nodejs.org/), pnpm 11.25.0 (`npm install --global pnpm@11.25.0`), [rustup](https://rustup.rs/) and the [Tauri desktop prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS. Use Python 3.11+ for agent checks. Rustup reads the pinned toolchain, Clippy, rustfmt and WebAssembly target from this repo.

```sh
pnpm install --frozen-lockfile
pnpm desktop
```

Select **Open Score Explorer → Try sample** for fictional scores. For local data, choose **Import scores → Detect installations**, add the stable and lazer folders you want, then choose **Scan scores**. Use **Add installation** for custom folders. Released apps read both clients locally in Rust. To return to saved plays, choose **Open imported scores**. No scan or file selection is needed. See [the guide and limits](docs/score-explorer.md).

Select **Open osu! Chart → Try sample** to compare three fictional histories. For real players choose **Manage players**. You can optionally request a public osu!track update when adding a player. The default reads existing history.

**Back to Toolbox** returns to the app list. Reopening an app in the same window keeps your place. Local browsing works offline. Open **Global Settings** to manage game folders, [app updates](docs/updates.md), [performance and profiling](docs/performance.md) and the optional osu! connection. Standalone Score Explorer and Toolbox use [one shared history](docs/shared-score-storage.md) in either installation order. On upgrade, choose which existing history to copy. Your originals stay in place.

Run `pnpm score-explorer` or `pnpm chart` for an independent window. Run `pnpm showcase` for [the component showcase](http://127.0.0.1:1421). Use `pnpm dev` to preview that same shell in a browser at [port 1420](http://127.0.0.1:1420) while the desktop dev server is stopped.

![Theme picker with the nine Score Explorer palettes](tests/themes.spec.ts-snapshots/picker-win32.png)

## Start a program

Read [AGENTS.md](AGENTS.md), [the design system](DESIGN_SYSTEM.md) and [the program checklist](docs/new-program.md). After the workflow and reuse review, show three mockups and wait for the user to choose one. Record the choice before running `pnpm new-program <slug>` once. It creates a Svelte module and a standalone Tauri host with the shared shell, theme bootstrap and package boundaries in place. Integration into Toolbox is explicit.

| Location                                                                                                                                   | Responsibility                                                                   |
| ------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------- |
| [apps/desktop/toolbox](apps/desktop/toolbox)                                                                                               | Desktop host and independent Tauri configuration                                 |
| [apps/desktop/chart](apps/desktop/chart) and [modules/chart](modules/chart)                                                                | Independent chart host and shared player comparison feature                      |
| [chart-bridge](packages/chart-bridge), [chart-engine](crates/chart-engine), [chart-data](crates/chart-data), [osu-track](crates/osu-track) | Comparison session, typed native operations, metric history and osu!track access |
| [apps/desktop/beatmap-explorer](apps/desktop/beatmap-explorer) and [modules/beatmap-explorer](modules/beatmap-explorer)                    | Installed difficulty map and inspector in both desktop hosts                     |
| [apps/desktop/score-explorer](apps/desktop/score-explorer)                                                                                 | Independent Score Explorer host                                                  |
| [modules/score-explorer](modules/score-explorer)                                                                                           | Both windows render this feature                                                 |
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

```sh
pnpm exec playwright install chromium
python tooling/check-agents.py
pnpm verify
```

On Linux use `pnpm exec playwright install --with-deps chromium` to install browser prerequisites. `pnpm verify` checks formatting, UI boundaries and starter tests, type checks Svelte, builds all frontends, runs Rust checks and runs the browser suite. `pnpm test` uses built output, so run `pnpm build` first when testing separately. The Windows job also compares screenshots. `pnpm build:desktop` builds the optimized Toolbox executable without installers. Releases, signing and automatic updates are separate work.

An independent community project, unaffiliated with osu! or Monkeytype.
