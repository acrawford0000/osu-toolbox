# Collection Manager

Open **Collection Manager** in Toolbox. It uses Toolbox copies, shared game folders and offline [beatmap catalog](beatmap-catalog.md). Dalton approved [C · Change review](briefs/collection-manager-C.png). The desktop editor keeps the proposed entries beside the changes and backup details. Compact windows stack the controls below the list.

## Make and edit a copy

**Find an entry** accepts [original and romanized titles](search.md#japanese-song-titles) in the collection preview and the local copy. Changing the title preference leaves positions, sorting and the saved sequence intact.

1. Choose **Game collections**. Use **Add installation** to grant access in Global Settings. **Refresh all sources** indexes approved game folders, including stable collection.db and [supported lazer snapshots](../runtime/lazer/COLLECTIONS.md). Cancel or retry from this screen. Offline or unsupported folders can leave an older index available. Opening the app alone never starts a scan.
2. Choose an installation and collection by name and position. **Preview collection** groups the installed difficulties in each mapset, even across batches. The numbers show the original positions. Play or preview any installed entry here. Name the copy and choose **Create local copy**. A changed game revision requires a new preview. Game collections remain read-only, including during restore.
3. **Group difficulties** starts expanded. Each distinct revision in a known local mapset appears together, with position numbers retained. Activate the difficulty count with Enter or Space to collapse or expand. Repeating one difficulty alone never creates a group. Unresolved hashes remain separate. The copy’s original installation takes precedence when a revision exists in multiple installations.
4. Sort by artist, title or difficulty name and change direction. These are display choices. **Show collection order** reveals the true sequence. Select a numbered occurrence to remove it or move it in unfiltered, expanded, ascending collection order. **Undo** reverses one edit. Inspect an entry for its exact MD5. Missing files never cause automatic removal.
5. **Add beatmap** opens installed difficulties to the right of your copy. Compact windows show them below. Press **/** to search the catalog. Combine text with [base difficulty comparisons](beatmap-explorer.md#search-base-difficulty) such as `glass sr>=5 ar<10`. The installed picker uses native, unmodified values and shows how many revisions lack a requested value. Filter by installation or collection and sort before paging. **Add** appends one occurrence, including repeats. The results stay open at the same position, and filters and collapsed groups on the left stay in place. Choose **Review changes** to see the changes and save controls.
6. On an installed entry or search result, choose **Play song** for the shared player or **Preview map** for that exact difficulty in [Replay Viewer](replay-viewer.md) with Auto. **Back to Collection Manager** restores the draft and the preview button. Returning from Toolbox Home also preserves the search and list positions.
7. Review changes and choose **Save local copy**. Drafts stay in the window across launcher visits and copy switches. Closing with pending edits requests confirmation. While dirty, the native app holds a shared work lease that prevents an exclusive update install. Unsaved edits do not survive a crash.

## Find and replace missing difficulties

**Missing only** counts every missing occurrence in the copy, including repeats. Search narrows the visible rows while the count stays copy-wide. Numbers always show positions in the draft. If details could not be read, the count is unavailable.

After installing a difficulty, choose **Missing only** → **Refresh & recheck** in the editor. The result counts recovered occurrences across the entire draft, even with a search active. **Game collections** → **Refresh all sources** also rechecks open copies. The shared catalog checks exact MD5s across stable and lazer for open drafts and their Undo history. Finding the original restores its details without editing the copy. A different revision with the same title stays separate.

To use a different difficulty, select the numbered missing entry and choose **Replace…**. Search installed beatmaps, choose a candidate and compare both MD5s and the position. **Cancel** returns to search. **Back to copy** leaves the draft untouched. **Replace entry** changes only that occurrence. If the original has returned or the candidate is unavailable, replacement stops. Review the change or **Undo** before saving.

### Download missing maps

Choose **Missing only → Download missing maps** to review the entire draft, including entries hidden by search. **Choose folder & download** opens a native picker. Select a folder outside the game. Cancelling the picker leaves the draft and files untouched. Offline editing and manual replacement remain available without a connection.

Each batch checks up to 32 distinct MD5s. Toolbox checks the installed catalog and locally known mapset IDs first. Unknown hashes go to the [shared osu! connection](shared-api.md). Only mapset IDs go to the [enabled mirrors](toolbox.md#choose-beatmap-mirrors). Requests follow their saved order. A transfer covers all requested difficulties in that set. If some exact hashes are missing, enabled fallback providers can supply those revisions in another package. The downloaded .osz files can contain additional difficulties. A newer difficulty never replaces a missing hash in your copy.

The native worker validates set IDs, chart bytes, audio references and archive paths before saving. Packages omit videos. Existing files are never overwritten. Each batch saves at most 1 GiB, with a 300 MiB archive limit. For larger copies, repeat the action for the next batch. The score download queue stays separate.

Inspect an entry to see a saved filename or failure reason and retry that difficulty. **Cancel** stops pending work and keeps completed packages. **Retry failed or stopped** uses the current mirror settings. Progress stays with the open draft across Home and ordinary saves. Reloading the draft or restarting Toolbox clears this temporary status.

Import saved packages into osu! yourself. Choose **Refresh & recheck** after import. A saved package stays marked missing until the approved catalog contains the exact revision. The editor never installs a package or writes to a game folder.

## Backups and recovery

**Copy history** opens the current copy. **Backups & restore** includes a copy picker. Choose a previous version by timestamp, inspect its ordered rows, then cancel or **Restore local copy**. Save or discard a draft first. Restore appends a new version and preserves the prior head, so you can restore it again. A stale version, failed write or damaged backup blocks replacement. Keep the draft open to retry a transient failure. Reloading a newer version from another window requires discarding your local changes.

The dedicated shared database `collection-copies-v1.sqlite` stores immutable snapshots with metadata, ordered 16-byte hashes and a SHA-256 checksum. A SQLite immediate transaction checks the expected head and verifies the previous and new snapshots before committing. The history protects against editing mistakes. It cannot recover a lost database, missing audio, deleted beatmap files or identity-free null slots. There is no game write or synchronization.

## Import difficulty IDs

Open **Backups & restore** → **Import ID list**. Choose one indexed installation. Paste a list or open a UTF-8 text, CSV or TSV file without a header. Use one positive online difficulty ID per line, optionally followed by its 32-digit MD5 separated by whitespace or a comma. Blank lines are ignored. The list can hold 512 entries and up to 64 KiB.

**Check installation** verifies each ID against the selected installation. A single verified revision works even when its audio is missing. Conflicting revisions or sets produce an ambiguous ID. A missing or ambiguous ID without an MD5 blocks creation. Use **Edit list** to return to the first such line, or select another installation. A supplied MD5 always takes precedence. Review any unverified hashes carefully. An unavailable revision is kept even if the same ID has a newer local revision.

**Cancel** during a check or recheck waits for the current batch of up to 32 IDs, then discards the results. Retry with the same list, preview, page and name. **Cancel import** closes the import and clears its list.

**Create new Toolbox copy** rechecks the matches before saving. A change requires another review. The new copy keeps ordered hashes and repeats and omits IDs. The editor can find matching hashes across all indexed installations. The original list stays in memory through a visit to Home until you cancel, create the copy or close Toolbox. Keep the source file for future checks. Once the copy is saved, cancelling while map details load leaves the copy intact. Use **Refresh & recheck** to load details again.

## Portable backups

In **Backups & restore**, choose **Import backup** even on a new PC without a game installation. Pick a CollectionManager v8 full or minimal .osdb file or an osu!stable collection.db backup. Toolbox reads only the selected file. For a file with multiple collections, choose one by position and name. Inspect the ordered entries and edit the proposed name if needed. **Create new Toolbox copy** starts a separate history at version 1, even if another copy has the same name. The original, existing copies and unsaved drafts are untouched. Repeat for additional collections. The preview counts installed and missing entries by exact MD5. Missing hashes remain in the copy. Without a catalog, map details may be unavailable.

Use **Export .osdb** beside any saved version. Review the name, version and entry count, then **Choose folder** outside osu!. Toolbox creates a new file and reports its filename. If it already exists, choose another folder. Export includes one saved name and all MD5 occurrences in order. It excludes draft changes, history, installation links, comments, metadata, online IDs, beatmap files and audio. Toolbox preserves repeated and unresolved hashes in the file. Other apps can reorder or collapse them when loading or resaving. Keep the original backup.

Cancel the picker, stop file processing or cancel the preview before confirming creation. The final SQLite transaction is atomic. Errors never replace an existing copy or backup. A malformed hash rejects the file. A stable backup with a null entry is rejected in full because that slot has no revision to preserve. Limits are 16 MiB on disk, 32 MiB expanded, 1,000 collections and 100,000 entries across the file, 64 KiB per string and 1,024 bytes per source name. Older .osdb formats require conversion to v8 before import. The Slint picker still lists .osdb only.

### Compatibility

The [v8 reader and writer](https://github.com/Piotrekol/CollectionManager/blob/d3b2bf6c080783c5d4d9d6556da215b78d88e980/CollectionManager.Core/Modules/FileIO/FileCollections/OsdbCollectionHandler.cs) define the repeated version marker, gzip body, .NET strings, optional full map metadata, trailing hash list and footer. The upstream writer uses a set for hash-only entries. Toolbox writes every occurrence in the v8 minimal hash list. The [stable reader](../crates/osu-stable/src/collections.rs) decodes collection.db separately. Both paths apply the same exchange limits before sending the preview to the editor. No compatible bounded .osdb reader surfaced in the workspace, Score Explorer or Rust package search. The [exchange module](../crates/score-engine/src/collection_copies/exchange.rs) uses the workspace’s locked flate2 for gzip and the shared revision validator. No upstream implementation was copied.

Run `cargo test --locked -p score-engine --test collection_exchange` for independent .NET BinaryWriter and GZipStream samples with duplicate names, mixed map records and hashes, a multi-byte comment length, Unicode and an empty collection. The export comparison normalizes only the save timestamp against an independent uncompressed .NET body. This checks wire compatibility. A third-party app’s own collection model can still discard repeats.

## Owners and limits

- [Program](../modules/collection-manager/src/Program.svelte) owns AppShell navigation. [Session](../modules/collection-manager/src/session.svelte.ts) preserves drafts and controls native requests. [Draft](../modules/collection-manager/src/draft.svelte.ts) separates occurrence identity from presentation, including filters, ordering, grouping and paging. [Toolbox](../apps/desktop/toolbox/src/App.svelte) injects the bridge and viewer.
- [Native commands](../packages/score-bridge/src/managed/copies.rs) run on the managed media profile. [Ordered reads](../crates/score-engine/src/collection_copies.rs) pin source revisions and resolve optional catalog metadata. The existing distinct member API still serves filters. On older catalogs refresh all sources to build the artist and difficulty sort indexes. Sorting uses difficulty labels, not calculated star ratings.
- [Version storage](../crates/score-engine/src/collection_copies/store.rs) lives outside the disposable catalog. Limits are 10,000 copies, 10,000 versions per copy, 100,000 entries per version and 256 UTF-8 bytes per local name. The bridge pages game memberships in batches of 500 and resolves up to 100 distinct revisions per request. Game previews check the same revision on each page and group after reading the complete list. Cancel stops between requests.

## Verification

Run `cargo test --locked -p score-engine --test collection_copies --test catalog_identity` for synthetic cross-host recovery, conflicting mapsets, catalog publication, stale concurrent saves and rollback. Run `cargo test --locked -p score-bridge --lib hidden_dirty_copy_blocks` for lock exclusion without an updater. Run `pnpm test:affected` with the [Collection Manager browser spec](../tests/collection-manager.spec.ts) selected by the changed files. Set `COLLECTION_CAPTURE` to an output directory for Toolbox screenshots. The browser fixture exercises shared playback with silent PCM, Auto from both panes and game previews, a mapset spanning entries 7 and 501, ordered duplicates, a retained missing map, keyboard controls, a Home round trip, failed saves and restore in both directions.

Browser IPC is simulated. Native tests exercise real SQLite with synthetic inputs. OS dialogs, packaged executables, platform webviews, large personal libraries and live update installation need separate validation.

## Native search and results

Select an installed difficulty in the visible list and choose **Play song**. In **Add beatmap** this plays the highlighted candidate, even if another entry is selected for replacement. **Pause song** controls that revision in the shared Slint player. Selecting another entry during loading discards the pending track. Playback leaves the draft, list order and queue position intact.

Choose **Preview map** to open the highlighted difficulty in Auto, even if the song is missing. If a replay is open, confirm the replacement first. A changed or unreadable chart leaves the existing replay and draft in place. **Cancel** discards a pending preview. Use **Back to Collection Manager** in the Viewer navigation to return to the same entry and focus **Preview map**.

Press `/` to select the search query. Typing edits a draft. Enter or Search applies it. The clear button applies an empty query and keeps the other filters. While the worker is busy the query is read-only and Cancel stays available. Entry positions, titles and details come from the active copy. Choose 20, 40 or 80 entries per page in the editor or beatmap browser. The editor shows this control above 20 entries. Each view keeps its own size. Changing it returns to the first page without changing the copy. The thumbnail uses the installed map revision. Missing and unreadable artwork shows a music symbol.
