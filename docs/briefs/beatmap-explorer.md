# Beatmap Explorer working brief

**Stage** Integration handoff · **Owner** Shared collections

**[Tauri search](../search.md)** The inline FilterPanel adds [base comparisons](../beatmap-explorer.md#search-base-difficulty) beside collection and tag filters. Explicit indexing reuses the existing detail cache. Synthetic fixtures cover an interrupted job, missing data, strict bounds, list paging, keyboard focus and Home return. The Slint adapter keeps its previous text-only scope. A real large-library timing comparison remains open.

## Shared Toolbox copies

The approved incremental collection filter uses the [shared picker](../../packages/ui/src/components/CollectionPicker.svelte) and existing version database. Filter by immutable ID and version, preserve all ordered entries when appending and require a deliberate retry on conflict. See the [app guide](../beatmap-explorer.md) and both-host cases in [Playwright](../../tests/beatmap-explorer.spec.ts). Integration should run the native collection_copies and beatmap_atlas tests with the exchange workstream's create-from-hashes API.

## Slint migration

User approved the released Toolbox layout for Toolbox and standalone and waived the A/B/C pause. Preserve newer behavior, accessibility and offline use. The beatmap-explorer workstream owns the module. Parent owns the host, verification and sign-off.

- Reuse Catalog, media and the shared native controls.
- Filter local maps, inspect revisions and restore selection. Check cancellation, restart and failure recovery.
- [Workflow evidence](../slint-workflows.md) and [integration status, revisions and reviews](../slint-port.md). Native parity is pending.

### Compiled evidence

- Run hosts15, ff44def, Toolbox and standalone, WGPU and software. The callback checks passed with temporary data. Reject excess search terms, filter the atlas and publish two collection revisions with the pinned copy preserved.
- Next release comparison against v0.10.1, a1b3b61. Clear the error, select an atlas point and filter by collection. Verify the surviving point keeps its coordinates.
- 005eb54 and 571f965 added the selected map soundtrack. The shared player now rechecks the request during read and decode and commits revision identity only on success. Headless tests exercise superseded and stopped requests, queue position and missing or changed files. Check real device playback, navigation during loading and keyboard retry on each desktop.

### Shared search and results

Dalton selected Tauri v0.10.1 (a1b3b61). See the [native interactions](../beatmap-explorer.md#native-search-and-results) and [shared gallery](../../packages/ui/native/results-gallery.slint). Check one request after Enter, delayed clear, list boundaries and retained source and collection filters. The standalone workflow and synthetic Slint event checks passed. Compared both hosts at 480 × 800 and 1200 × 760 in dark mode. Light mode was checked in Slint previews. Windows accessibility tree and light desktop captures remain open.

Run shared artwork and paging checks with the [library evidence script](../../tooling/slint-library-check.ps1) and its `-Artwork` switch against a current debug build. It uses temporary approved folders with synthetic charts and covers.
