# Collection Manager

Open **Collection Manager** in Toolbox or run the standalone app. Both use the same Toolbox copies, shared game folders and offline [beatmap catalog](beatmap-catalog.md). Dalton approved [C · Change review](briefs/collection-manager-C.png). The desktop editor keeps the proposed entries beside the changes and backup details. Compact windows stack the controls below the list.

## Make and edit a copy

1. Choose **Game collections**. Use **Add installation** to grant access in Global Settings. **Refresh all sources** indexes approved game folders, including stable collection.db and [supported lazer snapshots](../runtime/lazer/COLLECTIONS.md). Cancel or retry from this screen. Offline or unsupported folders can leave an older index available. Opening the app alone never starts a scan.
2. Choose an installation and collection by name and position. **Preview collection** shows the original membership. Name the copy and choose **Create local copy**. A changed game revision requires a new preview. Game collections remain read-only, including during restore.
3. **Group difficulties** starts expanded. Each distinct revision in a known local mapset appears together, with position numbers retained. Activate the difficulty count with Enter or Space to collapse or expand. Repeating one difficulty alone never creates a group. Unresolved hashes remain separate. The copy’s original installation takes precedence when a revision exists in multiple installations.
4. Sort by artist, title or difficulty name and change direction. These are display choices. **Show collection order** reveals the true sequence. Select a numbered occurrence to remove it or move it in unfiltered, expanded, ascending collection order. **Undo** reverses one edit. Inspect an entry for its exact MD5. Missing files never cause automatic removal.
5. **Add beatmap** searches exact installed revisions. Use **/** to focus search. Filter by installation or collection, sort before paging, play a song with the shared player or open the difficulty in [Replay Viewer](replay-viewer.md) with Auto. **Back to Collection Manager** restores the browser. Adding appends an occurrence to the draft even if it already exists.
6. Review changes and choose **Save local copy**. Drafts stay in the window across launcher visits and copy switches. Closing with pending edits requests confirmation. While dirty, the native app holds a shared work lease that prevents an exclusive update install. Unsaved edits do not survive a crash.

## Find and replace missing difficulties

**Missing only** counts every missing occurrence in the copy, including repeats. Search narrows the visible rows while the count stays copy-wide. Numbers always show positions in the draft. If details could not be read, the count is unavailable.

After installing a difficulty, choose **Game collections** → **Refresh all sources** and reopen the copy. The shared catalog checks exact MD5s across stable and lazer for open drafts and their Undo history. Finding the original restores its details without editing the copy. A different revision with the same title stays separate.

To use a different difficulty, select the numbered missing entry and choose **Replace…**. Search installed beatmaps, choose a candidate and compare both MD5s and the position. **Cancel** returns to search. **Back to copy** leaves the draft untouched. **Replace entry** changes only that occurrence. If the original has returned or the candidate is unavailable, replacement stops. Review the change or **Undo** before saving.

## Backups and recovery

**Copy history** opens the current copy. **Backups & restore** includes a copy picker. Choose a previous version by timestamp, inspect its ordered rows, then cancel or **Restore local copy**. Save or discard a draft first. Restore appends a new version and preserves the prior head, so you can restore it again. A stale version, failed write or damaged backup blocks replacement. Keep the draft open to retry a transient failure. Reloading a newer version from another window requires discarding your local changes.

The dedicated shared database `collection-copies-v1.sqlite` stores immutable snapshots with metadata, ordered 16-byte hashes and a SHA-256 checksum. A SQLite immediate transaction checks the expected head and verifies the previous and new snapshots before committing. The history protects against editing mistakes. It cannot recover a lost database, missing audio, deleted beatmap files or identity-free null slots. No game export, synchronization or .osdb interchange is included.

## Owners and limits

- [Program](../modules/collection-manager/src/Program.svelte) owns AppShell navigation. [Session](../modules/collection-manager/src/session.svelte.ts) preserves drafts and controls native requests. [Draft](../modules/collection-manager/src/draft.svelte.ts) separates occurrence identity from presentation, including filters, ordering, grouping and paging. Both [Toolbox](../apps/desktop/toolbox/src/App.svelte) and [standalone](../apps/desktop/collection-manager/src/App.svelte) inject the same bridge and viewer.
- [Native commands](../packages/score-bridge/src/managed/copies.rs) run on the managed media profile. [Ordered reads](../crates/score-engine/src/collection_copies.rs) pin source revisions and resolve optional catalog metadata. The existing distinct member API still serves filters. On older catalogs refresh all sources to build the artist and difficulty sort indexes. Sorting uses difficulty labels, not calculated star ratings.
- [Version storage](../crates/score-engine/src/collection_copies/store.rs) lives outside the disposable catalog. Limits are 10,000 copies, 10,000 versions per copy, 100,000 entries per version and 256 UTF-8 bytes per local name. The bridge pages game memberships in batches of 500 and resolves up to 100 distinct revisions per request.

## Verification

Run `cargo test --locked -p score-engine --test collection_copies --test catalog_identity` for synthetic cross-host recovery, conflicting mapsets, catalog publication, stale concurrent saves and rollback. Run `cargo test --locked -p score-bridge --lib hidden_dirty_copy_blocks` for lock exclusion without an updater. Run `pnpm test:affected` with the [Collection Manager browser spec](../tests/collection-manager.spec.ts) selected by the changed files. Set `COLLECTION_CAPTURE` to an output directory for both hosts’ screenshots. The browser fixture exercises shared playback with silent PCM, Auto preview, grouping, ordered duplicates, a retained missing map, keyboard controls, failed saves and restore in both directions.

Browser IPC is simulated. Native tests exercise real SQLite with synthetic inputs. OS dialogs, packaged executables, platform webviews, large personal libraries and live update installation need separate validation. Standalone signing and feed setup remain release work.
