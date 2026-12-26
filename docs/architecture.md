# Architecture

A program has a reusable feature and a thin host. The same feature can appear inside Toolbox or a standalone window. Give each host a distinct identifier, capabilities, version, data directory and release process. Shared UI changes ship when a host is rebuilt. Resolve the [shared storage root](shared-score-storage.md) independently of the bundle directory for game folders, scores, map data and [update preferences](updates.md).

The Toolbox [Home screen](toolbox.md) owns layout preferences, the app catalog and launcher navigation. The carousel animates a bundled preview only. Standalone entry points keep their own shell.

Use [screenHistory](../packages/ui/src/screen-history.svelte.ts) for program navigation. Record each meaningful page, tab or detail once. Keep query edits and scroll position on that entry. The launcher owns hash changes, and **Back to Toolbox** is an explicit link. Side buttons should step through the actual pages visited in either direction. Store only opaque IDs in browser history. Keep search and selection metadata in the window, release it when the entry expires and revalidate native grants before revisiting an older selection.

Use the shared `MediaCard` with `disabled` while a selection is being read. `MediaCover` supports `size="preview"` for mapset cards and `size="banner"` for the selected set. Reuse the `lazer-mapset-page` and `mapset-artwork` capabilities for page metadata and bounded artwork reads. Load covers for visible items, release object URLs after use and keep artwork out of history.

```text
Standalone window ─┐
                   ├─ Svelte feature ── @osu-toolbox/ui
Toolbox window ────┘         │
                      typed operations supplied by host
                             │
                 Tauri commands and OS adapters
                      ↙                 ↘
           stable/lazer readers     portable Rust crates
```

## What exists today

- [Mapset Verifier](mapset-verifier.md) runs in the Toolbox host. The shared [mapset loader](../crates/score-engine/src/mapsets.rs) opens authorized saved folders and delegates to [lazer manifests](../crates/osu-lazer/src/realm/mapsets.rs). It requires no score cache. [verifier-core](../crates/verifier-core/src/lib.rs) consumes logical names and bounded bytes without OS access. The [bridge](../packages/score-bridge/src/managed/verifier.rs) holds only the current selection and report for recheck and editor handoff. [The Svelte module](../modules/mapset-verifier/src/Program.svelte) derives three views from the same report. Future apps should reuse these readers and grants.

- Cargo discovers `crates/*`, `apps/desktop/*/src-tauri` and the `packages/score-bridge`, `packages/chart-bridge` and `packages/api-bridge` IPC libraries. Central versions, lints, the Rust edition and the release profile live in the [workspace](../Cargo.toml). Each binary owns only its entry point. Toolbox registers both [Score Explorer commands](../packages/score-bridge/src/lib.rs) and [Chart commands](../packages/chart-bridge/src/lib.rs). It owns return navigation and the playback session across apps. Each standalone binary registers its own app commands and can ship independently. All three hosts use the [shared connection](shared-api.md). Native pickers supply file and folder paths. The webview has no general filesystem permissions.
- [Source](../crates/osu-source/src/lib.rs) distinguishes differently typed stable and lazer inputs. Its doctest uses arbitrary in-memory samples. [osu-scores](../crates/osu-scores) supplies the shared ruleset, hit data and score projection. Both portable crates compile for WebAssembly. [score-cache](../crates/score-cache) owns the native SQLite reader.
- [score-engine](../crates/score-engine) is the native session owner for imports and related work. [osu-stable](../crates/osu-stable), [osu-lazer](../crates/osu-lazer) and [osu-media](../crates/osu-media) can serve other programs without bringing in Score Explorer. A generated native snapshot feeds [score-queries](../packages/score-queries), the worker and domain library. See the [contract test](../tooling/score-engine.test.mjs).
- [chart-engine](../crates/chart-engine) coordinates player history, [chart-data](../crates/chart-data) owns portable series and nearest-point queries, and [osu-track](../crates/osu-track) handles tracking requests. See the [Chart guide](osu-chart.md) and [contract test](../tooling/chart-engine.test.mjs).
- pnpm discovers desktop hosts, the showcase, shared packages and `modules/*`. Svelte 5 and Vite are pinned centrally. `mountApp` initializes the shared CSS and theme before mounting. All views consume the public package. The showcase is a separate build and is absent from the desktop bundle.
- The [verification workflow](../.github/workflows/verify.yml) runs on Windows, macOS and Linux. It builds every frontend and Rust workspace member, exercises Chromium and checks the portable boundary. Platform webviews need a native check before release.

## Where new work belongs

1. Put a program’s pages, filters, selection and domain-specific interactions under `modules/<slug>`. Accept typed operations from the host. Keep filesystem paths, credentials and WebView globals out of shared components. A module can own its layout through composition. A shell renders the module directly.
2. Keep the desktop adapter narrow. Validate command inputs, limit permissions per window and return typed results. Add shared TypeScript contracts when real payloads exist. Avoid separate copies of a wire format. Use background work for expensive scans with bounded progress, cancellation and cleanup.
3. Move tested algorithms into named Rust crates by capability. Operate on values or input bytes. Introduce a shared abstraction when two real consumers benefit. Avoid Tauri, platform storage, UI and process dependencies in portable crates. Classify every crate following [BACKEND.md](../BACKEND.md) for automatic WASM checks. Keep OS discovery and native storage in adapters with independent fixture tests.
4. Treat stable and lazer as separate sources. Define support per operation. Distinguish missing installations, unsupported versions, partial reads and empty libraries. Prefer read-only access. Future writes need explicit intent, a preview, validated backups and recovery tests. Use synthetic fixtures.
5. Use application-specific local storage by default. If a cache needs SQLite, share migration and schema code and keep ownership explicit. Never assume independently installed programs can safely update a common file. User preferences like themes are currently stored per webview origin.
6. Follow the [Score Explorer module](../modules/score-explorer) when adding a second feature. Test each entry point. Defer module management until real programs demand it. Keep existing projects independent until their migrations are approved.

## Future surfaces

For a hosted version, use a separate SvelteKit static frontend consuming the same Svelte feature and UI packages. Provide browser file selection, worker-hosted Rust/WASM and optional IndexedDB. Keep calculations on the user's machine. There is no server, account dependency, synchronization service, deployment or standalone release pipeline in this foundation.

For a native UI experiment, benchmark a representative program against the same fixtures on each OS before committing to another frontend. Track launch-to-interactive, idle memory, scrolling, filtering, accessibility and bundle size.
