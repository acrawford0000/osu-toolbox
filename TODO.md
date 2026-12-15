# Toolbox roadmap

Checked items have working code or a recorded review. Update this list when a capability moves, and link its owner from Cargo metadata.

## Foundation and consistency

- [x] Separate desktop hosts, Svelte features, shared UI, Rust libraries and platform adapters in one repository.
- [x] Use Tauri 2 with Svelte 5 and Vite, pnpm and Cargo workspaces, pinned tools and lockfiles.
- [x] Ship a program generator, shadcn-svelte controls, an internal showcase, nine named themes and System, keyboard and visual checks.
- [x] Configure product, project, workflow, component, backend and Svelte roles. Verify the local MCP servers.
- [x] Provide a stable/lazer input distinction, searchable Rust capability metadata, blocked dependency directions and automatic portable WASM compilation.
- [ ] Verify native webviews on Linux X11, Wayland and macOS, including high DPI and assistive technology.
- [ ] Rehearse a collection-manager change in a fresh agent session. Confirm it locates map, path, audio and database owners before generating code.

## First migration · [Score Explorer](https://github.com/acrawford0000/osu-toolbox/issues/1)

- [x] Pin upstream source, map candidate capabilities and compare usage-first with screenshot-led UI recommendations.
- [x] Deliver a first read-only saved-library workflow in both hosts, with shared branding, filters, linked-source membership, sorting, paging, detail and failure recovery.
- [x] Share [Score Explorer’s](docs/score-explorer.md) monthly table and per-metric sample counts. Enforce a bounded snapshot and IPC response. Measure an upstream-sized synthetic projection.
- [ ] Validate compatibility with installed release fixtures across schema versions, profile aliases and unsupported calculator revisions. Compare a complete 61,206-play native launch with the original. Profile worker-based search indexing and paged IPC before increasing bounds.
- [x] Build independent stable and lazer ingestion adapters with valid, malformed and versioned fixtures. Keep the Realm reader on an app-owned snapshot. Preserve separate installation roots and Songs folders.
- [x] Extract reusable beatmap metadata and hash lookup, checked file resolution and audio discovery. Validate local artwork, replay availability and export without modifying originals.
- [x] Reproduce PP and FC estimates with pinned calculation versions, mod settings and invalidation. Verify alias merging, duplicate plays and unavailable metrics.
- [x] Port the headless search and analysis worker and exercise it with a real [Rust import](docs/score-explorer-backend.md). Include progression, account linking, comparison, retry, filtering, CSV and clipboard data.
- [x] Run usage-first and screenshot reviews against the Tauri original. Prepare [three same-data mockups](docs/score-explorer-design.md).
- [x] Record the [approved design](docs/score-explorer-design.md) with B as default, A when closed and C as the table view.
- [x] Connect the approved views to the native snapshot, source picker, background controls, advanced filters, saved searches, keyboard selection, retry list, comparison, progression table, audio and artwork, CSV and copy workflows.
- [x] Return to the launcher from the combined app without losing the session. Keep the standalone program independent. Exercise both Windows hosts with synthetic imports.
- [ ] Finish progression charts, richer retry lists, account linking and missing-map recovery. Keep the progression table accessible and preserve the local workflow when offline.
- [ ] Transfer existing history and saved work only through an explicit preview and verified recovery path. Never migrate credentials automatically. Keep the legacy reader.
- [ ] Validate pause, cancellation, resume, partial failures, offline operation, downloads, credentials, privacy and transfer of existing settings before retiring any old path.
- [ ] Compare native cold startup, idle RAM, scan throughput, time to first results, large-library scrolling, memory and binary size. Use the same fixtures and hardware. Record unsupported behavior and regression thresholds.

## [osu! Chart migration](docs/osu-chart.md)

- [x] Pin the Wails reference, review the original workflow and screenshots and present three distinct same-data proposals.
- [x] Add typed player lookup, separate osu!track history and explicit updates, all 13 metrics, nearest saved observations, per-player modes, cache limits and stale-response tests in Rust.
- [ ] Wait for the user's explicit layout choice. Record it before starting any frontend, launcher entry or standalone app.
- [ ] Connect the native adapter and both hosts after approval. Use the shared chart component and settings, retain nearest per-player dates, and omit ECharts and Contact.
- [ ] Verify the desktop interaction, real APIs, public update confirmation, screen readers and large histories before claiming parity.

## Additional programs and distribution

- [x] Share [one optional osu! connection](docs/shared-api.md) across desktop programs and register its commands in the new-program template.
- [ ] Test live authentication and credential rotation across two processes with a disposable account. Measure aggregate request pacing and coordinate quotas before enabling simultaneous bulk requests.
- [x] Build independent Windows release executables for Toolbox and Score Explorer.
- [ ] Redesign the Toolbox launcher for a large program catalog. Review navigation, quick search, favorites and recent programs with three mockups before choosing a layout.
- [ ] Use Collection Manager as a second consumer of the game readers. Reuse beatmap lookup and database adapters. Preview edits, back up before writes and test restore.
- [ ] Consider a replay viewer, skin editor, beatmap explorer, practice tools and playstyle analysis as independent programs. Validate demand separately.
- [ ] Add shared preferences and module management when real workflows require them. Preserve program-specific databases by default. Integrate features directly without launching separate executables.
- [ ] Establish independent and full-suite release workflows. Test Windows and Linux package formats and macOS signing and notarization. Plan signed updates, rollback and opt-in channels.
- [ ] Keep the original Go apps available while their approved migrations are verified.

## Experiments after parity

- [ ] Build a Slint version for native performance. Compare it against the same Svelte/Tauri workflow and existing egui/Nuklear experiments. Measure startup, idle memory, 20,000 maps, filtering, charts, accessibility and development effort.
- [ ] Trial a command palette when the catalog grows. Measure time to find an unfamiliar tool.
- [ ] For a web edition, share the feature packages with a static SvelteKit host. Run Rust/WASM in workers with local file selection and IndexedDB. Test native/browser output parity before publishing. Keep accounts and sync optional.
