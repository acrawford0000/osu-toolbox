# Shared score history across desktop apps

Install Toolbox or standalone Score Explorer first. Import once from **Library & settings**. A second app opens the same saved plays without a new scan. Both can stay open. **Close library** affects only the current window's choice to reopen. Choose **Open imported scores** to return.

**Global Settings** in Toolbox, **Library & settings** in Explorer and **Settings** in Chart use the [same installation panel](../packages/api-bridge/src/Installations.svelte). Adding or removing a folder affects future scans in every app. Removing a folder keeps saved plays. Scanning scores is an Explorer action. [App updates](updates.md) share one policy. Each app verifies its own package.

## First launch after an upgrade

Close previous versions of both apps before transferring a history. The new version checks only managed profiles from the Toolbox generation. If it finds saved scores, it shows the originating app and linked play count. Pick the history to **copy**. When both are populated, compare the counts before choosing. The app preserves both originals and uses the selected copy going forward. Older binaries still write their own private stores. Changes made with an older binary after the copy are separate.

The transfer preserves plays, game-provided aliases, stable/lazer links, cached calculations and pending work. Retry pins, notes, saved searches, manually grouped player names, themes and view preferences remain in each app's WebView. Credentials stay in OS secure storage.

## Storage contract

For local Windows testing against an already imported library, run `pnpm build:desktop` and open `target/release/osu-toolbox.exe`. All optimized builds with the registered bundle IDs share the same production data regardless of the folder containing the executable. Debug executables, including Tauri builds made with `--debug`, deliberately use an isolated profile. If the installation list looks empty, check which executable is running before adding folders or starting a scan. A release build will not transfer edits made in a debug session.

[The shared path resolver](../crates/toolbox-storage/src/lib.rs) maps the three known bundle IDs to a sibling of [Tauri’s app-specific data directory](https://v2.tauri.app/reference/javascript/api/namespacepath/#applocaldatadir). The existing directory name avoids moving the folder registry or catalog. On Windows the release root is `%LOCALAPPDATA%\dev.acrawford.osu-toolbox.folders`. Development builds use `dev.acrawford.osu-toolbox.development`. Unregistered identifiers stay isolated.

| Data                                                  | Owner                                                        |
| ----------------------------------------------------- | ------------------------------------------------------------ |
| Approved installations                                | `game-folders-v1.json` via `score_engine::FolderRegistry`    |
| [Beatmaps, songs and collections](beatmap-catalog.md) | `beatmaps-v1.sqlite`                                         |
| Shared history                                        | `score-explorer-v1/library.sqlite` via `Profile::open_suite` |
| Update settings and product-specific staging          | `updates-v1` via `api_bridge::updates`                       |

Use a native allowlist of bundle IDs and send only counts and opaque selection tokens for migration. Never accept database paths from a WebView. The [engine](../crates/score-engine/src/profile/suite.rs) serializes initialization and adoption. It rechecks the selected history while holding the private profile lock, copies a consistent [SQLite backup](https://www.sqlite.org/backup.html) to a staging directory on the same volume, and verifies database integrity, record counts, links, calculator settings and the bounded desktop projection before publishing the directory. A stale choice or invalid copy cannot overwrite the target. Shared ownership markers and schema version checks prevent private openers and incompatible writers. The shared root survives removal of individual app directories. Never delete it from a host uninstaller.

[SQLite WAL](https://www.sqlite.org/wal.html) readers can browse committed results during an import. The job lock follows the owning worker, including calculator restarts. Only the owner can control its active scan. Each observer uses the same long-lived SQLite connection for `PRAGMA data_version`. The UI refreshes on focus and polls open histories, deferring full reloads until the writer is idle and score details are closed. After process termination the survivor checks the persisted checkpoint even when the last commit preceded its initial snapshot.

Settings only require the registry. The music player and verifier can browse the published map catalog using disposable indexing space before a history is chosen. They never adopt a score profile or start PP calculations. The CLI retains its own exclusive profile.

## Verification

Run `cargo test --locked -p score-engine --test suite` and `cargo test --locked -p score-bridge --lib -- --skip verifier`. After `pnpm build`, run `pnpm exec playwright test tests/global-settings.spec.ts`. These checks use disposable profiles and mocked desktop interactions. Release checks still include OS-specific backup recovery, disconnected drives, independent app upgrades and uninstall/reinstall with real installers.

## History schema 2

A v1 suite opens for inspection. Its first writable session holds the bootstrap and job locks and upgrades in one transaction. Path, root and revision now come from each private metadata record through indexed or virtual SQLite columns. The migration compares old identities, retains row IDs and absent maps, and rolls back mismatches. Older suite writers refuse schema 2. Update all installed score hosts together. The independent published catalog retains its six-column map format.

Test this branch with temporary profiles. A release build uses production storage. Closing the app or switching Git branches cannot reverse a committed migration. Keep an offline backup of the entire shared profile before manually testing an upgrade. SQLite can reuse freed pages. Existing files may grow during migration and need additional temporary space.

Run `pnpm db:audit` on Windows, or supply an absolute parent of app data directories. The command inspects known profile markers, sizes and WAL files without opening the databases. Old private histories may contain unique scores or serve as a recovery source. No profile is automatically removed.
