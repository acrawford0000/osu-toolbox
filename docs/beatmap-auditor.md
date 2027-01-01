# Beatmap Auditor

Open **Beatmap Auditor** in Toolbox or launch **osu! Beatmap Auditor** separately. Both use the same [local beatmap catalog](beatmap-catalog.md) and approved installations. Checks work offline and leave game files untouched. Opening the app starts no scan, playback, account lookup or score import.

## Check before refreshing

1. Add a stable or lazer installation through **Global Settings** if needed. With no shared index, choose **Refresh library** once. This updates shared maps, songs and collections from available folders. A first index can reveal missing audio for existing maps. It cannot show an .osu file that was already gone.
2. When an index exists, choose a check scope and **Check files** first. It reads each indexed .osu location in that scope, even when another copy works. For each verified map, it checks whether the referenced audio file is present. **Refresh library** is independent of the check scope and may remove vanished entries from the index. Disappearing after refresh does not confirm a repair.
3. Press **/** to search title, artist, difficulty, revision or the displayed audio label. A match on any affected difficulty keeps the whole audio group available. Narrow the report by finding or source and sort by finding or title. Clear filters to return to the report. The check scope determines what gets read. Source filters only narrow the results.
4. Dalton approved **B · List** as the default with a top switch to **A · Cards**. Open a List row for inline evidence. Cards keeps a side inspector on wide screens and opens a dialog on compact screens. Use Enter or Space to inspect and Escape to return. Switching views retains the selection, query, filters and page. Each host remembers its choice in `beatmap-auditor.view.v1`. A blocked preference store leaves the current session usable.
5. **Recheck audio** checks all indexed maps linked to that asset in the report scope. **Recheck copy** updates only the named observation. **Retry unchecked** examines unresolved files again. Other observations keep their own check times. Cancel or retry after another writer finishes. A failed job cannot publish half a report. Reconnect unavailable installations and check again. If the catalog no longer covers a folder, refresh after reconnecting and run a new check.

## Interpret a finding

Search by [original title or romaji](search.md#japanese-song-titles). The title preference changes the display of findings and affected difficulties. Sorting, revision IDs and file evidence keep the original data.

| Finding         | Evidence                                                                                                                                                                                                                                               |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Missing .osu    | The committed location was absent under an accessible, authorized parent. A missing parent, unmounted drive or inaccessible path is inconclusive.                                                                                                      |
| Missing audio   | An indexed map still matches its revision, but the audio file is absent from an accessible folder. Expand the finding for the source, audio label and affected difficulties with their revisions.                                                      |
| Changed         | Current bounded file contents no longer match the indexed revision or lazer digest.                                                                                                                                                                    |
| Matching copies | Distinct checked occurrences in one installation have the same indexed revision and verified content digest. Choose **Cross-installation matches** for informational comparisons between sources. Shared storage can make a space estimate misleading. |
| Unchecked       | Access, safety, file size, unsupported source or work limits prevented a conclusion. Incomplete source coverage is shown separately, even if there are no indexed rows.                                                                                |

Choose **Missing audio** to see one finding per missing asset in each installation. Stable shows the audio filename. Different mapset folders can use the same filename. Lazer shows a short identifier for the indexed store object, which can serve multiple mapsets. Identical copies of a difficulty appear once in audio evidence. **Matching copies** still lists each occurrence. The summary counts indexed map occurrences, including a map under **Unchecked** if its audio reference is inconclusive.

For stable, check the filename in osu! and restore the audio from a trusted local copy if available. For lazer, check the mapset in the game and leave the object store untouched. Refresh the library after changes to lazer mappings, then check again. An absent or unsafe reference, a missing parent folder, a link or blocked access leaves the audio unchecked. A missing or changed .osu file cannot establish missing audio.

The check confirms audio file presence only. It does not decode audio, verify audio contents, check optional artwork or certify playability, unindexed files or an entire mapset. Matching online IDs or collection names alone prove nothing about file contents. There is no cleanup, repair, download or report upload.

## Ownership and limits

The [feature](../modules/beatmap-auditor/src/Program.svelte) uses AppShell, shared playback and Global Settings. The [desktop adapter](../packages/score-bridge/src/auditor.ts) calls the five [auditor commands](../packages/score-bridge/src/managed/auditor.rs) for state, check, page, cancellation and progress. Explicit refresh uses the shared beatmap refresh commands.

[score-engine](../crates/score-engine/src/catalog/audit.rs) reads the committed inventory from beatmaps-v1.sqlite. It releases the database snapshot before checking files, validates grants before each read and checks publication and folder state again before serving results. It never uses the fallback reader to certify a location. Stable uses the approved Songs roots. Lazer checks the Realm revision header and the indexed file’s SHA-256 and .osu MD5. The [audio check](../crates/score-engine/src/catalog/audit/audio.rs) uses each occurrence’s published reference. Stable requires a safe relative asset beneath that map’s folder. Lazer requires the exact SHA-256 store path from the indexed Realm mapping. The audit does not rebuild current Realm membership. Windows grouping ignores case, with each distinct spelling checked separately. Other platforms group by exact path. Overlapping grants are flagged as incomplete when checking all sources. Check one installation at a time to disambiguate.

The session keeps native locations private. Reports use source aliases and opaque IDs scoped to a run. Only the view preference persists. Navigation history uses opaque screen IDs. Changes to authorization or the catalog invalidate the result. Limits include one million entries, a 256 MiB inventory accounting budget, 20,000,000 bytes per file and 32 GiB per run. A failed read conservatively consumes a full file allowance. Retry unchecked to continue. Search accepts 32 words and 1,024 bytes. Native paging returns up to 50 findings and 16 copies or affected difficulties per finding at once.

## Verification

- `cargo test --locked -p score-engine --test beatmap_audit --test beatmap_catalog` exercises synthetic publication, per-copy checks, scope, shared revisions, changed bytes, paging, recovery, revocation and cancellation.
- `cargo test --locked -p score-engine --lib catalog::audit::tests` checks stable path rejection, synthetic lazer object paths, audio presence, map digest and unsupported headers. The test does not create a real Realm library.
- `cargo test --locked -p toolbox-storage --lib install_order_and_development_isolation` checks release identifiers and isolated development storage.
- [Browser cases](../tests/beatmap-auditor.spec.ts) exercise the Toolbox route with synthetic IPC, including grouped audio search, paging and recheck, keyboard navigation, view persistence, narrow evidence, stale results and cancellation. Set `AUDIT_EVIDENCE` to an existing external directory for captures. Use `AUDIT_TOOLBOX_PORT` to target a dedicated Toolbox preview.
- Native webview integration, a complete supported Realm fixture, large-library timing and the combined launcher baselines remain integration checks. No live game files were used.
