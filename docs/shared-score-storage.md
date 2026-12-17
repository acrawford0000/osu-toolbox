# Shared score history across desktop apps

**Planned.** Someone who imports in standalone Score Explorer should be able to install Toolbox later, open Score Explorer and see the same plays immediately. The reverse should work too. No Toolbox installation, account, duplicate import or background service should be required to create the first library.

## What works today

The [native bridge](../packages/score-bridge/src/managed.rs) resolves a per-user folder registry and [beatmap catalog](beatmap-catalog.md) for release apps. Standalone Score Explorer and Toolbox use the same engine and score schema, but each still owns a private score database and lock. The app opens its saved plays directly. The file picker for the original, pre-Toolbox Score Explorer is retired.

## Implementation order

1. Give release apps a shared data directory independent of installation order. Resolve it in Rust from the platform’s local application data directory. [Tauri’s default app path](https://v2.tauri.app/reference/javascript/api/namespacepath/#applocaldatadir) includes the bundle ID. Preserve each host’s identifier, window settings and caches. Keep development and test profiles isolated.
2. Keep stores separate by purpose under the same root. Retain the existing registry and beatmap catalog, and give apps that use scores a versioned score store. An app that only needs maps should never create a score history or launch calculations. Check schema compatibility before writing. An older app must leave newer data intact.
3. Separate read access from job ownership. The [current profile](../crates/score-engine/src/profile.rs) holds its lock for its lifetime. Sharing that path as-is would block a second app. Allow simultaneous readers of committed snapshots. Use one cross-process owner for scans, migrations, calculations and interrupted job recovery. Keep write transactions short. [SQLite WAL](https://www.sqlite.org/wal.html) supports concurrent local readers and one writer, but the apps still need to coordinate jobs. Publish a revision after commit so open views can refresh.
4. Offer a verified transition from **current Toolbox-generation profiles only**. If two populated profiles exist, show their counts and ask which to use. Copy a selected source into an empty store with the [SQLite backup API](https://www.sqlite.org/backup.html). Verify play counts, links and calculation state before switching. Preserve originals for recovery. Never silently merge, overwrite, or remove another app’s data on uninstall. Keep credentials in secure storage.
5. Decide separately which user-created items should follow the library. Retry pins, notes, saved searches and username links currently use host-local web storage. Copying the database alone cannot transfer them. Keep per-view preferences such as page sizes independent.

## Release checks

- Install either host first, import once, install the other and open the same history without scanning. Verify identical play IDs and counts.
- Open both hosts while a scan runs. Verify one writer, useful reads in both, and refreshed results after commit.
- Exercise interrupted imports, rollback, a newer schema, existing populated profiles, uninstall and reinstall, and an offline game drive.
- Verify map-only consumers never load scores and release apps cannot see test data.
