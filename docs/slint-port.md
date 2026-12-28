# Windows native integration

The user approved the released v0.10.0 appearance in Toolbox and every standalone app. The user waived alternatives and the selection pause. Keep independent workflow, component, design and rendered reviews. Parent owns integration. Each row is owned by its named app workstream. [Workflow inventory](slint-workflows.md) defines per-app commands, handoffs and acceptance checks. No row has release parity sign-off.

| App and owner                                      | Hosts   | Dependencies                       | Next acceptance check                                          | Evidence                             |
| -------------------------------------------------- | ------- | ---------------------------------- | -------------------------------------------------------------- | ------------------------------------ |
| [beatmap-auditor](briefs/beatmap-auditor.md)       | Both    | Profile audit, folder grants       | Scan approved copies, cancel and recheck missing files         | Audit controls 2dedde3 · partial     |
| [beatmap-explorer](briefs/beatmap-explorer.md)     | Both    | Catalog, media                     | Filter local maps, inspect revisions and restore selection     | Shared catalog 9eb6a7b · partial     |
| [chart](briefs/chart.md)                           | Both    | chart-data, chart-engine           | Try sample, edit roster and compare metrics                    | Offline history 0f5ad6f · partial    |
| [collection-manager](briefs/collection-manager.md) | Both    | Collections, catalog, Viewer       | Edit membership, undo and return from Auto                     | Undo and review d116dfb · partial    |
| [lyric-storyboard](briefs/lyric-storyboard.md)     | Both    | Storyboard writer, file safeguards | Reopen v1 project, inspect cue sprites and verify cancellation | Project and ZIP 951021e · partial    |
| [mapset-verifier](briefs/mapset-verifier.md)       | Toolbox | verifier-core, mapsets             | Verify a local set and inspect rule findings                   | Grid 4f4a364 · partial               |
| [medal-browser](briefs/medal-browser.md)           | Both    | osekai, shared auth                | Filter medals, return from Nearby plays                        | Offline progress 72e89ad · partial   |
| [playstyle-analyzer](briefs/playstyle-analyzer.md) | Both    | History, replay analysis           | Compare periods and review source plays                        | Tablet history 399aa07 · partial     |
| [replay-manager](briefs/replay-manager.md)         | Both    | ReplayScope, Viewer                | Search both sources, open exact copy and restore filters       | Watch handoff d20bea5 · partial      |
| [replay-viewer](briefs/replay-viewer.md)           | Both    | osu-replay, media, Studio          | Validate ordered recordings, Auto, skins and linked clocks     | Shared GPU batch bbefff9 · partial   |
| [score-downloader](briefs/score-downloader.md)     | Both    | osu-api, downloads                 | Verify queue recovery with simulated destinations only         | Offline rankings 5ba41f7 · partial   |
| [score-explorer](briefs/score-explorer.md)         | Both    | History, calculations, Viewer      | Import safe scores and page, filter, export and return         | Stable import 21bce08 · partial      |
| [skin-studio](briefs/skin-studio.md)               | Both    | Asset grants, Viewer               | Inspect working copy, edit, undo and recover                   | Worker and archive c4fb85a · partial |
| [tournament-client](briefs/tournament-client.md)   | Both    | Series, rounds, live output        | Score an offline series and present an independent board       | Desk and board 6bff7c0 · partial     |

All 14 Toolbox routes rendered on the native RTX 3070 at 1280 × 800. These are implementation milestones. The released binary is still awaiting a disposable account. Render review identified missing glyphs, hard light-theme edges and duplicate navigation. Updated the brand, group arrows, background coverage and rail, then captured again. Integrated callback checks live in apps/native/src/workflows.rs. The separate keyboard check identified focus theft by hidden pages.

## Reference update on December 28

The [v0.10.1 release](https://github.com/acrawford0000/osu-toolbox/releases/tag/v0.10.1) supersedes v0.10.0. Published 2026-12-28T13:23:43Z at a1b3b6147c5745cc6b7597417078940b2ea1c80d, it includes the Mayday work, preview-only startup and linked worker changes. The branch includes this revision. No shared launcher, theme or Settings component changed between these tags. The same design decision applies to all app briefs.

- [Portable ZIP](https://github.com/acrawford0000/osu-toolbox/releases/download/v0.10.1/osu-toolbox-0.10.1-windows-x64-portable.zip) SHA-256 `6160bcb569009df8155c06c6ac38cc50f80f9f1984456a3ba23341adaebaaa58`
- Extracted unsigned osu-toolbox.exe 0.10.1 SHA-256 `9c9eca8e4d336b129ae2d247d614a65b92b64c5e3975ea9769dc60345914893d`
- [Setup EXE](https://github.com/acrawford0000/osu-toolbox/releases/download/v0.10.1/osu-toolbox-0.10.1-windows-x64-setup.exe) SHA-256 `a11cc1ca4eb143c219dc7a1a09d8b5e592385441e435f7b805be3bb5610e4a0c`

Both downloads passed the GitHub API digest and published checksum checks. The actual portable EXE ran in its preview-only mode with temporary WebView2 storage. Run release-grid2 confirmed four workers on WebView2 159.0.4402.78, ANGLE D3D11. The first main canvas was 967 × 544. The four linked canvases measured 960 × 540 each. The preview bypasses account startup. No ordinary release launch or installer test was attempted in the active account.

## Native validation

At ff44def the packaged EXE passed all 38 host checks in hosts15, including [14 Toolbox workflows and 13 standalone workflows](slint-coverage.md) per renderer. Both GPU and software checks used disposable generated data. The launcher and Replay Viewer restarted a software child with the saved settings files. Captures span all Toolbox apps plus standalone Viewer and Skin Studio. The command checks use Slint callbacks. They cannot establish complete task, keyboard, visual or network parity.

```powershell
pnpm slint build
pnpm slint test
pnpm slint gpu-test
pnpm slint lint
pnpm slint verify
pnpm slint package -Destination ../portable
./tooling/slint-hosts.ps1 -Binary ../portable/toolbox-slint.exe -Folder ../host-run
./tooling/slint-cache.ps1
```

Use a fresh output folder on each run. See [storage guidance](slint-cache.md) for the shared target. [The workflow inventory](slint-workflows.md) and the individual briefs track released expectations. An explicit local choice is required before accessing real files or account services.

## Original provenance

Base b0f709cd90ace980127af258aa97c82c7d378bea differs from [v0.10.0](https://github.com/acrawford0000/osu-toolbox/releases/tag/v0.10.0) (d6d40e3a245151998d68377f60d120f430b93408) only in tests/tournament-spectate.spec.ts. The published prerelease date is 2026-12-27. Use the published list because GitHub latest excludes prereleases. Run `pwsh -File tooling/slint-reference.ps1 -Destination ../reference` for a fresh independent pin.

- [Portable ZIP](https://github.com/acrawford0000/osu-toolbox/releases/download/v0.10.0/osu-toolbox-0.10.0-windows-x64-portable.zip) SHA-256 `8577ae12fadc4b5ec1ff8733025a435bb4cba55826ecad9a77029489507abab0`
- Extracted unsigned osu-toolbox.exe 0.10.0 SHA-256 `4744e7c946167e8366da222a6ecceda1954b933d8e5b9521ef86832826502db8`
- [Setup EXE](https://github.com/acrawford0000/osu-toolbox/releases/download/v0.10.0/osu-toolbox-0.10.0-windows-x64-setup.exe) SHA-256 `067058d472668420ed316f6587d31c91fbca0d7a56b1b30333cb66fcb5e81d60`
- Both assets matched the API digests and SHA256SUMS.txt. Neither EXE has an Authenticode signature. Windows 10 build 19045, RTX 3070 driver 32.0.16.1074, reported refresh 143 Hz. Rust 1.100.1, Slint 1.19.1.

## Verification boundaries

The released host can consult the user's credential vault and start maintenance on focus. Use a disposable isolated Windows account or VM with no registrations, credentials or network. Full launcher comparisons are pending. The v0.10.1 preview-only exception is documented above. The gallery is packages/ui/native/gallery.slint. Run `node packages/ui/native/generate.mjs --check` to verify theme roles. Slint-generated vtables require a local deny level for unsafe code. Keep forbid on handwritten modules.

Run `pwsh -File tooling/slint.ps1 build`, then `pwsh -File tooling/slint.ps1 smoke` and `pwsh -File tooling/slint.ps1 smoke -Software`. All routes share a single host and one Cargo target across linked worktrees. Use `size` to inspect the target. For a small edit to the replay library, build only `cargo build --release -p toolbox-slint --bin replay-probe` with the same release settings as the script. Run `cargo test --release --locked -p toolbox-slint --lib -- --include-ignored` for GPU pixel readback on a compatible adapter. Capture and workflow modes use temporary data roots. Do not enter live credentials in tests.

## Replay evidence

The separate Mayday checkout contains later uncommitted work. Carry forward bounded warm slider caches, skin/tint invalidation, worker scheduling, linked clocks, actual HUD, background and audio scheduling. Do not treat historical browser canvas-clear rates or draw returns as display evidence. Private fixture manifest holds 25 hashes. Keep all captures and player info outside Git.

Compare direct rasterization and cached paths on identical inputs. Reject pixel drift, stale generations or tail regressions. A CPU probe excludes GPU completion, compositor, device audio and monitor presentation. Follow with a shared-clock batched grid versus independent bounded workers. Track content IDs, deadlines, per-tile ages and co-stalls. Recheck cold seeks, 211–214 s, 226959, 230662 and 239950 ms over uninterrupted 210 s to outro playback. Verify Serious Shit 450198 Auto at 43500, 55000 and 64000 ms and continuously. The local run long13 compared three interleaved trials per schedule on Vulkan. The callback schedule reduced linked p95 skew from 9.108 to 5.227 ms on Mayday and from 9.087 to 4.836 ms on Serious Shit. Linked p99 intervals regressed. Keep the timer path for comparison. The grid shares a render callback across four tiles. These measurements do not establish independent physical presentation times.

Run release-grid4 corrected the early main canvas size to 1122 × 631 with four concurrent 960 × 540 canvases in the published Windows preview. Four seeks repeated three times produced five gaps over 33 ms across 60 canvas traces. Its WebView2 instrumentation starts at canvas clear. Slint measures AfterRendering. Compare each against its own previous runs. No cross-engine FPS advantage has been established.

```powershell
node tooling/slint-reference-grid.mjs $pin ../fixtures.json ../media-fixtures.json ../release-repeat
./tooling/slint-viewer.ps1 -Manifest ../fixtures.json -Media ../media-fixtures.json -Interleave -Output ../mayday-repeat
./tooling/slint-viewer.ps1 -Manifest ../fixtures.json -Case serious -Interleave -Output ../dense-repeat
python tooling/slint-trace-report.py ../mayday-repeat/timer ../mayday-repeat/pump ../dense-repeat/timer ../dense-repeat/pump
```

Use the reference folder returned by the pinning script for `$pin`. Manifests contain local paths and hashes. Keep them and all raw outputs outside the repository. Use `-Pump -Audible -Trials 1` in place of `-Interleave` on a separate Mayday run to check device callbacks.
