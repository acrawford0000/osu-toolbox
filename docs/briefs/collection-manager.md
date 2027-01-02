# Collection Manager working brief

**Updated** 2027-01-01 · **Stage** Integration handoff · **Owner** Collection Manager

**Next action** Check copy visibility across windows after import, replacement and restore. Keep dirty drafts intact when a newer version exists.

## User goal and scope

- Manage offline Toolbox copies from read-only stable and lazer collections. Keep missing revisions and repeats. Restore verified versions without writing to game files.
- Support both desktop hosts with shared storage, player and Replay Viewer Auto handoff. Portable .osdb v8 exchange is available from Backups & restore. No game sync, signing or release.

## Decisions

- **Dalton approved [C · Change review](collection-manager-C.png) before scaffolding.** Follow-up requests put expanded mapsets first, preserve true positions, offer presentation sorting, and prioritize Play and Preview over manual movement. The [guide](../collection-manager.md) records the workflow and limits.
- **Reuse** AppShell, SplitCollection, MediaRow, LibrarySearch, player and Replay Viewer. Use a separate ordered read and checked version history in score-engine. A native shared work lease protects dirty drafts while hidden.
- **Reviews** Project, product, backend, workflow, components, design and visual coverage informed the implementation. Follow-up fixes pin ambiguous mapsets to the copy source, prevent off-page edits, serialize the initial draft lock, restore pane positions, and expose compact save failures.

## Current work

- **[Missing-map recovery](../collection-manager.md#download-missing-maps)** uses the common downloader and explicit external-folder grants. Disposable loopback checks cover same-set grouping, fallback for partial archives, exact revisions, game folder rejection, cancellation and existing filenames. The Toolbox fixture covers a filtered dirty copy, disabled mirrors, folder cancellation, retry, saved progress across Home and Save, and rechecking after a simulated install. The native WebView picker, actual provider availability and post-import game checks remain open. Keep the private score recovery queue independent.

- **Toolbox editor** The approved C split keeps the selected local copy beside installed-map search. Add keeps the filtered results open. Review changes restores the save panel. Game previews use the same grouped projection as copies. The targeted browser fixture covers independent collapse across source batches, exact Auto from both panes, a Home return and save with recovery. Physical desktop checks remain open.
- **Installed-map search** The picker sends typed base comparisons with the existing order and scope. The Toolbox browser fixture covers numeric terms, missing values, sorting and clearing with an open draft. The separate draft text search keeps its existing semantics.
- **Fresh discovery rehearsal** Before editing, an isolated reviewer traced `Profile::beatmaps` and `Profile::collection_maps`, `osu_media::safe_file` and `open_file`, `Profile::song_bytes`, the stable and lazer collection readers and `Profile::collection_copies`. Search for `collection` as well as `database` to find all owners.

- **Done** Editor, source preview, sorting, playback, Auto return, verified version storage, restoration, both hosts and synthetic tests. Development port 1428 and registered browser preview 4428. Isolated runs use 16941 and 16942.
- **Missing difficulties** The approved C editor now filters missing occurrences and confirms individual replacements in the existing browser. Shared catalog refresh includes pending edits and Undo history. No storage or bridge changes. Dedicated fixture ports 16961 and 16962, evidence in the external missing-difficulties folder.
- **Difficulty lists** Toolbox uses the existing installation-specific checker in batches of 32 and the immutable copy writer. [Import rules](../collection-manager.md#import-difficulty-ids) cover ambiguity and retained pins. Disposable browser cases on port 1431 exercise file input, mismatched revisions, a failed second batch, repeated entries, changed results, Home and filtered rechecks with Undo. The opt-in score-engine tournament test `collection_ids_cancel_between_batches_in_disposable_catalogs` passed with the prepared Realm fixture runtime. It feeds three batches of disposable stable and lazer results into the production list checker. Browser cancellation also passed during a failed lookup, the last pre-save batch and post-save details. Native Toolbox file selection and WebView integration remain open.
- **Portable exchange** Toolbox can import stable collection.db alongside .osdb v8. The preview keeps exact hashes and rejects imports with identity-free slots. Native file selection and the Slint picker remain separate checks. Reuse the immutable copy database and shared folder checks. Preview one collection at a time, create a fresh identity with `createFromHashes(name, hashes)`, and export a verified saved version. See [compatibility and limits](../collection-manager.md#portable-backups) and [.NET fixture checks](../../crates/score-engine/tests/collection_exchange.rs). Isolated browser ports 16976 and 16977.
- **Open** Combined integration and platform-specific verification. No unapproved live game access.

## Acceptance and verification

- [x] Group two distinct Paper Planets difficulties while keeping both Blue Hour occurrences and an unknown revision. Exercise keyboard collapse and true-order editing. Add Kitefall from the other installation and restore 6 → 7 → 6 → 7.
- [x] Exercise stale import, failed backup, corruption, concurrent writes, an abandoned edit during a delayed lock and hidden update exclusion on fixtures.
- **Evidence** [Browser cases](../../tests/collection-manager.spec.ts) and [engine cases](../../crates/score-engine/tests/collection_copies.rs). The external collection-manager evidence folder has both hosts’ PNGs and verification notes.
- **Unverified** Installed app dialogs, actual updater operations, platform webviews, large libraries and real game snapshots. The integration owner runs the full suite.

## Slint migration

User approved the released Toolbox layout for Toolbox and standalone and waived the A/B/C pause. Preserve newer behavior, accessibility and offline use. The collection-manager workstream owns the module. Parent owns the host, verification and sign-off.

- Reuse Collections, catalog, Viewer and the shared native controls.
- Edit membership, undo and return from Auto. Check cancellation, restart and failure recovery.
- [Workflow evidence](../slint-workflows.md) and [integration status, revisions and reviews](../slint-port.md). Native parity is pending.

### Compiled evidence

- Slint Play song uses the active list's visible occurrence and the shared transport. Catalog candidates and draft targets are separate. Synthetic tests cover duplicate rows, a collapsed group, missing audio and a candidate without artwork. Actual device playback remains open.
- Slint Preview map prepares an exact installed revision on the collection worker. A headless standalone test submits a synthetic chart, rejects stale, cancelled and busy handoffs, then checks Back, Forward and the explicit return command. The unsaved name, query, page, occurrence and keyboard focus survive. Exercise the replacement dialog and installed-file access on desktop in both hosts.

- Run hosts15, ff44def, Toolbox and standalone, WGPU and software. The callback checks passed with temporary data. Adding one hash enables undo. Save version 1, check clean state and reopen the ordered copy.
- Next release comparison against v0.10.1, a1b3b61. Edit the same copy in two windows. Save one and verify the stale save preserves the other draft without overwriting.

### Shared search and results

Dalton selected Tauri v0.10.1 (a1b3b61). See the [native interactions](../collection-manager.md#native-search-and-results) and [shared gallery](../../packages/ui/native/results-gallery.slint). Check draft versus applied search, clear, undo and paging without changing collection membership. The standalone workflow and synthetic Slint event checks passed. Compared both hosts at 480 × 800 and 1200 × 760 in dark mode. Light mode was checked in Slint previews. Windows accessibility tree and light desktop captures remain open.

Run shared artwork and paging checks with the [library evidence script](../../tooling/slint-library-check.ps1) and its `-Artwork` switch against a current debug build. It uses temporary approved folders with synthetic charts and covers.
