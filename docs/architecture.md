# Architecture

Toolbox is the desktop product. Each app is a module in the launcher. Add new functionality there and reuse the existing window, shared services and settings. [The catalog](catalog.md) lists the current Tauri routes, app guides, components and tests. [UI development](ui-development.md) explains how to share one live frontend while editing.

| Boundary                                                                                                   | Responsibility                                                                                                                                      |
| ---------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| [Toolbox](../apps/desktop/toolbox/)                                                                        | Tauri window, app identity, permissions, command registration and launcher navigation.                                                              |
| [Feature modules](../modules/)                                                                             | One app’s workflow, domain state, selection and navigation. The Svelte frontend lives in `src/` and Slint views and adapters live in `native/`.     |
| [Shared Svelte controls](../packages/ui/src/index.ts) and [Slint library](../packages/ui/native/README.md) | Each frontend owns its toolkit, styles and reusable interactions. They can use common data services without sharing UI state.                       |
| [Tauri bridges](../packages/) and [Slint host](../apps/native/)                                            | Translate each host’s events into typed operations and return displayable results. Validate inputs at the boundary. Slint is a separate executable. |
| [Rust crates](../crates/)                                                                                  | Reusable algorithms, source-specific readers, storage and domain services. Find owners with [backend discovery](../BACKEND.md).                     |

Resolve the [shared storage root](shared-score-storage.md) independently of bundle directories for game folders, scores, map data and [update preferences](updates.md).

The Toolbox [Home screen](toolbox.md) owns layout preferences, the app catalog and launcher navigation. The carousel animates a bundled preview only. Older per-app Tauri hosts remain on disk for compatibility. They are outside the normal build and test matrix. Before retiring them, account for existing profiles, update feeds, file associations and deep links. Verify migration or recovery with disposable data. The developer showcase exercises reusable UI.

Use [screenHistory](../packages/ui/src/screen-history.svelte.ts) for program navigation. Record each meaningful page, tab or detail once. Keep query edits and scroll position on that entry. The launcher owns hash changes, and **Back to Toolbox** is an explicit link. Side buttons should step through the actual pages visited in either direction. Store only opaque IDs in browser history. Keep search and selection metadata in the window, release it when the entry expires and revalidate native grants before revisiting an older selection.

Use the shared `MediaCard` with `disabled` while a selection is being read. `MediaCover` supports `size="preview"` for mapset cards and `size="banner"` for the selected set. Reuse the `lazer-mapset-page` and `mapset-artwork` capabilities for page metadata and bounded artwork reads. Load covers for visible items, release object URLs after use and keep artwork out of history.

## Example path through Tauri

1. [Replay search](../modules/replay-viewer/src/ReplaySearch.svelte) composes [LibrarySearch](../packages/ui/src/components/LibrarySearch.svelte). The [feature state](../modules/replay-viewer/src/library.svelte.ts) owns the request, selection and cursors.
2. The [score bridge](../packages/score-bridge/src/managed/viewer.rs) resolves the active profile and translates the request into a search scope. [Score engine](../crates/score-engine/src/replays/search.rs) verifies recordings and fills the page.
3. Check the [viewer](../tests/replay-viewer.spec.ts), comparison slots, [Skin Studio](../modules/skin-studio/src/Program.svelte) and other consumers when changing that workflow. Check both frontend adapters when a shared Rust interface changes. See [planned search behavior](search.md).

## Background library checks

[Toolbox](../apps/desktop/toolbox/src/App.svelte) and [standalone Score Explorer](../apps/desktop/score-explorer/src/App.svelte) start the [score watcher](../packages/score-bridge/src/updates.ts) on mount. It combines focus and visibility events and schedules a separate maintenance pass. [The command adapter](../packages/score-bridge/src/managed.rs) selects automatic or maintenance mode. [The profile](../crates/score-engine/src/profile.rs) coordinates the writer lease, change detection and catalog publication.

An unchanged score check can finish before inventory maintenance. A successful check alone does not prove the open music browser received a new catalog revision. See the [startup tests](../tests/global-settings.spec.ts) and [remaining verification](../TODO.md#automatic-library-updates).

## What exists today

- [Mapset Verifier](mapset-verifier.md) runs in the Toolbox host. The shared [mapset loader](../crates/score-engine/src/mapsets.rs) opens authorized saved folders and delegates to [lazer manifests](../crates/osu-lazer/src/realm/mapsets.rs). It requires no score cache. [verifier-core](../crates/verifier-core/src/lib.rs) consumes logical names and bounded bytes without OS access. The [bridge](../packages/score-bridge/src/managed/verifier.rs) holds only the current selection and report for recheck and editor handoff. [The Svelte module](../modules/mapset-verifier/src/Program.svelte) derives three views from the same report. Future apps should reuse these readers and grants.

- [Cargo](../Cargo.toml) centralizes versions, lints and profiles. The [score](../packages/score-bridge/), [chart](../packages/chart-bridge/) and [API](../packages/api-bridge/) bridges serve the Tauri hosts. Native pickers provide files and folders. The webview has no general filesystem permissions. Use the [shared connection](shared-api.md) for account access.

- [Source](../crates/osu-source/src/lib.rs) distinguishes differently typed stable and lazer inputs. Its doctest uses arbitrary in-memory samples. [osu-scores](../crates/osu-scores) supplies the shared ruleset, hit data and score projection. Both portable crates compile for WebAssembly. [score-cache](../crates/score-cache) owns the native SQLite reader.
- [score-engine](../crates/score-engine) is the native session owner for imports and related work. [osu-stable](../crates/osu-stable), [osu-lazer](../crates/osu-lazer) and [osu-media](../crates/osu-media) can serve other programs without bringing in Score Explorer. A generated native snapshot feeds [score-queries](../packages/score-queries), the worker and domain library. See the [contract test](../tooling/score-engine.test.mjs).
- [chart-engine](../crates/chart-engine) coordinates player history, [chart-data](../crates/chart-data) owns portable series and nearest-point queries, and [osu-track](../crates/osu-track) handles tracking requests. See the [Player Progress guide](osu-chart.md) and [contract test](../tooling/chart-engine.test.mjs).
- pnpm discovers desktop hosts, the showcase, shared packages and `modules/*`. Svelte 5 and Vite are pinned centrally. `mountApp` initializes the shared CSS and theme before mounting. All views consume the public package. The showcase is a separate build and is absent from the desktop bundle.
- The [verification workflow](../.github/workflows/verify.yml) runs on Windows, macOS and Linux. It builds every frontend and Rust workspace member, exercises Chromium and checks the portable boundary. Platform webviews need a native check before release.

## Where new work belongs

1. Put a program’s pages, filters, selection and domain-specific interactions under `modules/<slug>`. Accept typed operations from the host. Keep filesystem paths, credentials and WebView globals out of shared components. A module can own its layout through composition. A shell renders the module directly.
2. Keep the desktop adapter narrow. Validate command inputs, limit permissions per window and return typed results. Add shared TypeScript contracts when real payloads exist. Avoid separate copies of a wire format. Use background work for expensive scans with bounded progress, cancellation and cleanup.
3. Move tested algorithms into named Rust crates by capability. Operate on values or input bytes. Introduce a shared abstraction when two real consumers benefit. Avoid Tauri, platform storage, UI and process dependencies in portable crates. Classify every crate following [BACKEND.md](../BACKEND.md) for automatic WASM checks. Keep OS discovery and native storage in adapters with independent fixture tests.
4. Treat stable and lazer as separate sources. Define support per operation. Distinguish missing installations, unsupported versions, partial reads and empty libraries. Prefer read-only access. Future writes need explicit intent, a preview, validated backups and recovery tests. Use synthetic fixtures.
5. Use application-specific local storage by default. If a cache needs SQLite, share migration and schema code and keep ownership explicit. Never assume independently installed programs can safely update a common file. User preferences like themes are currently stored per webview origin.
6. Follow the [app lifecycle](new-program.md) to add a feature. Keep the guide, launcher registration and test routes consistent. Test the normal path, navigation back to Home and return to the same state.

## Future surfaces

For a future web edition, assess whether the Svelte features can use browser file selection, workers, portable Rust/WASM and local storage. Keep calculations on the user’s machine and document any capability that requires a desktop host.
