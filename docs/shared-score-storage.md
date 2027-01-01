# Shared score history across desktop apps

Install Toolbox or standalone Score Explorer first. Import once from **Library & settings**. A second app opens the same saved plays without a new scan. Both can stay open. **Close library** affects only the current window's choice to reopen. Choose **Open imported scores** to return.

**Global Settings** in Toolbox, **Library & settings** in Explorer and **Settings** in Chart use the [same installation panel](../packages/api-bridge/src/Installations.svelte). Adding or removing a folder affects future scans in every app. Removing a folder keeps saved plays. Toolbox starts [background checks](score-explorer.md#update-saved-scores) from Home. [App updates](updates.md) share one policy. Each app verifies its own package.

## Default osu! username

Open **Global Settings** in Toolbox, **Library & settings** in Score Explorer or **Settings** in a standalone app. Enter a name under **Default player** and choose **Save username**. Clear the field and save to remove it everywhere. Return to another window to refresh its saved name. If another app changed the name while you were editing, review its value before replacing it or discard your draft.

The optional name starts blank, even with imported scores. It stays on this device in the shared folder as `username-v1.json`, separate from update preferences and credentials. Saving works offline and never looks up an account or links scores.

## First launch after an upgrade

Close previous versions of both apps before transferring a history. The new version checks only managed profiles from the Toolbox generation. If it finds saved scores, it shows the originating app and linked play count. Pick the history to **copy**. When both are populated, compare the counts before choosing. The app preserves both originals and uses the selected copy going forward. Older binaries still write their own private stores. Changes made with an older binary after the copy are separate.

The transfer preserves plays, game-provided aliases, stable/lazer links, cached calculations and pending work. Retry pins, notes, saved searches, manually grouped player names, themes and view preferences remain in each app's WebView. Credentials stay in OS secure storage.

## Storage contract

For local Windows testing against an already imported library, run `pnpm build:desktop` and open `target/release/osu-toolbox.exe`. All optimized builds with the registered bundle IDs share the same production data regardless of the folder containing the executable. Debug executables, including Tauri builds made with `--debug`, deliberately use an isolated profile. If the installation list looks empty, check which executable is running before adding folders or starting a scan. A release build will not transfer edits made in a debug session.

[The shared path resolver](../crates/toolbox-storage/src/lib.rs) maps registered desktop bundle IDs to a sibling of [Tauri’s app-specific data directory](https://v2.tauri.app/reference/javascript/api/namespacepath/#applocaldatadir). The existing directory name avoids moving the folder registry or catalog. On Windows the release root is `%LOCALAPPDATA%\dev.acrawford.osu-toolbox.folders`. Development builds use `dev.acrawford.osu-toolbox.development`. Unregistered identifiers stay isolated.

| Data                                                   | Owner                                                              |
| ------------------------------------------------------ | ------------------------------------------------------------------ |
| Approved installations                                 | `game-folders-v1.json` via `score_engine::FolderRegistry`          |
| [Beatmaps, songs and collections](beatmap-catalog.md)  | `beatmaps-v1.sqlite`                                               |
| [Versioned Toolbox collections](collection-manager.md) | `collection-copies-v1.sqlite` via `Profile::collection_copy`       |
| Default player                                         | `username-v1.json` via `api_bridge::username`                      |
| [Medal catalog and progress](medal-browser.md)         | `medals-catalog-v1.json` and per-player `medal-progress-v1-*.json` |
| [Official medal pictures](medal-browser.md)            | `medal-pictures-v1` via `api_bridge::medals`                       |
| Shared history                                         | `score-explorer-v1/library.sqlite` via `Profile::open_suite`       |
| Update settings and product-specific staging           | `updates-v1` via `api_bridge::updates`                             |

Use a native allowlist of bundle IDs and send only counts and opaque selection tokens for migration. Never accept database paths from a WebView. The [engine](../crates/score-engine/src/profile/suite.rs) serializes initialization and adoption. It rechecks the selected history while holding the private profile lock, copies a consistent [SQLite backup](https://www.sqlite.org/backup.html) to a staging directory on the same volume, and verifies database integrity, record counts, links, calculator settings and the bounded desktop projection before publishing the directory. A stale choice or invalid copy cannot overwrite the target. Shared ownership markers and schema version checks prevent private openers and incompatible writers. The shared root survives removal of individual app directories. Never delete it from a host uninstaller.

[SQLite WAL](https://www.sqlite.org/wal.html) readers can browse committed results during an import. The job lock follows the owning worker, including calculator restarts. Only the owner can control its active scan. Each observer uses the same long-lived SQLite connection for `PRAGMA data_version`. The UI refreshes on focus and polls open histories, deferring full reloads until the writer is idle and score details are closed. After process termination the survivor checks the persisted checkpoint even when the last commit preceded its initial snapshot.

Settings only require the registry. The music player and verifier can browse the published map catalog using disposable indexing space before a history is chosen. They never adopt a score profile or start PP calculations. The CLI retains its own exclusive profile.

## Verification

Run `cargo test --locked -p score-engine --test suite` and `cargo test --locked -p score-bridge --lib -- --skip verifier`. After `pnpm build`, run `pnpm exec playwright test tests/global-settings.spec.ts`. These checks use disposable profiles and mocked desktop interactions. Release checks still include OS-specific backup recovery, disconnected drives, independent app upgrades and uninstall/reinstall with real installers.

## History schema 3

Update all installed score hosts together. Older writers refuse schema 3. Read-only inspection accepts versions 1 and 2. The first writable session takes the bootstrap, job and catalog locks. Version 1 records first gain indexed or virtual columns derived from the stored JSON. An identity mismatch rolls back that conversion.

The suite keeps private changes and absent maps in the history database. For an exact published match, it records a path reference in the catalog before discarding the redundant private record. The catalog saves the prior value on the first peer change. This preserves the suite snapshot while another media app publishes. Private changes override either copy. A completed refresh retires the superseded versions. SQLite retains free pages for reuse.

The [overlay](../crates/score-engine/src/catalog/overlay.rs) shares entire equal beatmap rows between the suite and one current publication. Its receipt, pins and previous values belong to a single suite. Keep disposable publishers independent unless each retained snapshot has its own references, with cleanup that survives interrupted readers, publishers and restores.

The [three-publisher fixture](../crates/score-engine/tests/suite.rs) changes one of two files between publications. The suite retains revision A, the second publisher retains B and the third publishes C at the same path. Three of the four private rows in the two additional publishers match the current catalog across all six columns. Only the two unchanged copies and C could share those rows. Reusing the suite's pin for B would return A instead. With the synthetic installation offline, the reopened history still identifies A. Run `cargo test --locked -p score-engine --test suite -- independent_publishers` to repeat the check. Actual disk savings depend on publication overlap, row sizes, reference overhead and SQLite page reuse.

Back up and restore the whole shared directory with all hosts closed, including any WAL files. The two databases share a random receipt for the current set of references. If the catalog is missing or the receipts disagree after a partial restore or interrupted cleanup, history remains readable and those references are ignored. Refresh beatmaps with the original game drives connected to rebuild the index. A paired backup preserves unavailable maps. The independent published catalog retains its six-column map format.
