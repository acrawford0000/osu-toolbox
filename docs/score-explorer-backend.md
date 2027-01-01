# Score Explorer backend migration

The [original Tauri application](https://github.com/acrawford0000/osu-score-explorer/tree/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c) is the reference. The [v0.12.1 release](https://github.com/acrawford0000/osu-score-explorer/releases/tag/v0.12.1) and the pinned main snapshot share the backend. The original author and the optimization author both identified this Rust implementation as the source of truth. The desktop experiments reviewed during the migration shared the same `src-tauri` tree, `0df846a2ac64d33cecb8ea612722a6e3c953ea81`.

Both [desktop hosts](score-explorer.md) run the managed importer, query worker and [approved layouts](score-explorer-design.md). Both reopen the shared history without a database picker. The desktop bridge exposes individual operations and keeps filesystem selection native. Both hosts use the [shared osu! connection](shared-api.md).

## Shared game folders

Use `Profile::open_suite` for the [shared score store](shared-score-storage.md) and `FolderRegistry::open` for settings. The CLI uses a private `Profile::open`. The native bridge supplies the approved release roots. The same client and resolved root count once. A prior custom Songs path wins over an inherited default. A subsequent user selection takes priority. Two different custom paths for the same root retain the first shared choice. Removed IDs prevent a later upgrade from restoring a removed folder. No scores or credentials are stored in this file.

Only **Detect installations** checks the following known locations. Review the resolved folders before adding. Neither the detector nor the folder picker imports scores automatically.

| Platform | stable                                                                      | lazer                                                                         |
| -------- | --------------------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| Windows  | Local AppData `osu!` and registered stable client associations              | Roaming AppData `osu`                                                         |
| macOS    | The osu!.app Wine bundle under system or user Applications                  | Application Support `osu`                                                     |
| Linux    | Standard Wine prefix or WINEPREFIX, including the user Local AppData folder | XDG data home, `~/.local/share/osu` and the sh.ppy.osu Flatpak data directory |

The detector reads one bounded local `FullPath` in [lazer storage.ini](https://github.com/ppy/osu/blob/670af6679e8effa40d08fde85ab6344343d09f19/osu.Game/IO/OsuStorage.cs#L63-L66). Use the picker for other [stable](https://github.com/ppy/osu-wiki/blob/master/wiki/Client/Program_files/en.md) or [lazer](https://github.com/ppy/osu-wiki/blob/master/wiki/Client/Release_stream/Lazer/File_storage/en.md) locations. Selected junctions and symlinks resolve to their destination once. Linked database files, linked descendants and changed destinations are rejected. Stored paths must be representable as Unicode. The webview receives display paths only in installation settings and submits IDs for confirmations and removal.

## Try the complete offline path

Use the [workspace prerequisites](../CONTRIBUTING.md#build-from-source). Start with a new directory outside any game or original app folder. The first command refuses to overwrite an existing folder.

```powershell
cargo run --locked -p score-engine --example synthetic -- ../fictional-stable 200
pnpm library ../toolbox-data add stable ../fictional-stable
pnpm library ../toolbox-data scan
pnpm library ../toolbox-data status
pnpm library ../toolbox-data scan
```

Expect 200 visible plays on the first scan and zero new plays with `skipped true` on the second. The fictional map has 16 objects, a placeholder thumbnail and a track reference. Its media files are lookup fixtures. For the existing viewer, wait for the command to exit, then open `../toolbox-data/score-explorer-v1/library.sqlite` in either window. Do not remove SQLite sidecars. A second application cannot write to this profile while another owns it.

For actual imports, supply an explicitly selected installation directory containing `scores.db`. Append a separate Songs path after the stable root if needed. Repeating `add` updates an existing installation. For lazer select the data directory containing `client.realm`.

```powershell
pnpm library ../toolbox-data add lazer "D:\Games\osu-lazer"
pnpm library ../toolbox-data scan
```

Both clients use local Rust adapters. The [Realm reader](../crates/osu-lazer/README.md) works on a private copy. Close the game before importing.

| Command following the data home         | Behavior                                                                                                                                                             |
| --------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `status`                                | Count visible plays and enumerate configured clients without printing private folder names.                                                                          |
| `scan` or `force`                       | Refresh all sources or explicitly recheck them. Wait for the selected background calculation. Partial errors produce a nonzero exit and preserve successful folders. |
| `resume` or `discard`                   | Continue a saved interrupted batch or clear that queue. A completed scan with a failed folder needs a new scan.                                                      |
| `remove 2`                              | Stop scanning the second folder. Preserve imported history.                                                                                                          |
| `calculator rosu` or `calculator lazer` | Switch between original rosu-pp results and the versioned community lazer overlay. New profiles default to lazer.                                                    |

Treat the data home as private application state. A new profile never adopts a supplied SQLite file. A user with write access to that folder must be trusted. Keep it separate from downloads and game directories. The CLI uses explicit paths. The importer does not contact osu!, transfer credentials or install maps. The separate native API for online services and map recovery requires an explicit action from a trusted host.

## Find the owner

Run `pnpm capability beatmap`, `pnpm capability replay` or `pnpm capability scores.db` before adding code. The [extraction list](extraction.json) only lists remaining gaps.

| Job                                               | Owner and contract                                                                                                                                                                                                                                                                                                             |
| ------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Stable database, map catalog and replay container | [osu-stable](../crates/osu-stable) preflights counts, sizes, field widths and dates before using osu-db 0.2.1. Raw replay frames and lazer extensions stay opaque.                                                                                                                                                             |
| Lazer scores and media                            | [osu-lazer](../crates/osu-lazer) uses a bounded, cancellable Rust reader for unencrypted Realm file format 24. It checks an isolated copy before publishing results.                                                                                                                                                           |
| Beatmaps, artwork, audio and path checks          | [osu-media](../crates/osu-media) reads bounded map bytes, preserves the revision MD5 and extracts metadata and references. Score-specific choices stay in the engine.                                                                                                                                                          |
| Hit counts, client, ruleset and performance keys  | [osu-scores](../crates/osu-scores) owns the portable types and cache format. Both the importer and [score-cache](../crates/score-cache) use these keys. A calculator mismatch invalidates an overlay.                                                                                                                          |
| Scan, index, identity and performance             | [score-engine](../crates/score-engine/src/profile.rs) owns one session, a coordinated scan with one shared media index, duplicate linking, interruption state and the background calculator. Never run a blocking operation on the UI thread.                                                                                  |
| Per-play and optional online actions              | [Native services](../crates/score-engine/src/services.rs) cover accounts and aliases, audio lookup, artwork, replay checks, export, launcher settings, API credentials and missing-map recovery. Expose individual operations with native file selection. Never expose this entire dispatcher to JavaScript.                   |
| Filtering and analysis                            | [score-queries](../packages/score-queries) owns one complete history per worker, account changes, advanced filters, pages, score and group comparisons, attempt history, retry suggestions, progression, CSV and clipboard data. Preserve the original 120 ms search delay in the host. Invalidate derived data after patches. |
| Presentation                                      | The current small viewer remains a separate compatibility path. The full worker requires `Profile::snapshot()` as UTF-8 bytes. Its score IDs, map hashes, player identities, status and calculator fields matter. `compact()` omits repeated aliases and artwork flags for native catalog users.                               |

## Lazer calculator

The **Lazer 2026** setting uses [ParseCore 1.0.1](https://crates.io/crates/parsecore/1.0.1) for the cases below. The [chart adapter](../crates/osu-scores/src/native.rs) checks the original mode, timeline, object count and slider complexity before calculating difficulty. Decode the original chart once and use the played ruleset for mods and conversions.

- **Native standard, taiko and mania** support NM and the checked default combinations of HD, HR, DT, NC, NF, FL, SO and HT. Legacy gameplay uses Classic scoring.
- **Configured lazer plays** support one configured mod on a native chart. Standard accepts fixed DT or NC rates, a single Difficulty Adjust change to AR or CS, and Barrel Roll spin speed. Taiko accepts fixed DT, NC and HT rates, including HT pitch adjustment. Preserve the recorded rate exactly. Settings that would round or clamp go to Gemini.
- **Catch** uses ParseCore for native maps and standard converts with NM or checked combinations of EZ, HD, HR, DT, NC, HT, NF and FL at default settings. It matches lazer's 24 ms offset on charts before file format v5. The score already combines fruit and droplet misses. Count them once and validate fruit, droplet and tiny droplet totals against the playable chart.
- **Standard converts** also use ParseCore for checked taiko and mania combinations, including supported key counts and Dual Stages. Lazer mania counts hold releases. Legacy mania counts the converted heads. Never store a conversion as a native no-mod rating.
- **Gemini** handles Random, conversions with custom settings, unsupported combinations and charts declined by the adapter. Automation stays unavailable. The [Score Explorer settings](score-explorer.md#choose-your-data) offer only Lazer 2026. Keep the original rosu-pp dependency for the importer, legacy projections, replay playback and gameplay classifier. The developer CLI can still select either engine for comparisons.

Use the recorded accuracy, combo and legacy points for an actual play. Lazer standard also needs slider judgements. Some older scores count slider ends as ticks. If those counts are short, accept them only with a matching combined maximum and the original accuracy. For the hypothetical **if FC** result, repair misses, restore combo and slider judgements and recalculate accuracy. Catch retains missed tiny droplets. Native mania counts hold releases. A play with missing required statistics or incompatible object counts has no result.

Keep the score overlay, played star previews, catalog and verifier in sync. Change `osu_scores::LAZER_OVERLAY` when score inputs or results change. Change `ratings::CALCULATOR` when the shared difficulty calculation changes. Update the rating and details policies when eligibility checks change. The queue repopulates stale results from exact map revisions. The original scores stay intact.

The synthetic DT tests in [calculators_tests.rs](../crates/score-engine/src/calculators_tests.rs) use the official [2026.1223.1-lazer](https://github.com/ppy/osu/tree/2026.1223.1-lazer) rulesets as a reference. When updating, pass the same chart bytes, mods, statistics, accuracy and combo to the game's difficulty and performance calculators. Check both perfect and imperfect plays. Use the same projected judgements for comparisons of hypothetical FC results.

## Review decisions and bounds

- **Input validation** follows `api-parse-dont-validate`, `num-overflow-explicit` and `err-result-over-panic`. Stable files are capped at 256 MiB for scores, 512 MiB for the catalog and 64 MiB for replays. Map reads stop at 20,000,000 bytes. Display metadata is limited to 4,096 bytes per field. Managed score data has a 100,000-record limit before linking, 64 KiB per serialized row and a 128 MiB aggregate limit. The closed reader also limits the SQLite file to 512 MiB and the current bridge limits the response to 64 MiB. Other tables, aliases and serialized responses can grow independently.
- **Ownership and recovery** follow `test-fixture-raii` and `obs-no-sensitive-data`. The owner marker and OS lock prevent accidental profile adoption. A writable SQLite connection remains open through the final projection so SQLite can checkpoint on close. Score rows, installation stamps and duplicate links commit together per source. Map indexes and reusable calculations can be checkpointed separately. Already completed sources survive cancellation. Never log worker snapshots, API secrets or raw paths.
- **File checks** reject linked files and traversal, revalidate configured roots and match map revisions. Preserve an old score when a map, identity or replay is unavailable. Metadata-only freshness checks cannot detect a deliberate replacement with identical size and modification time. Directory checks cannot exclude all races with another process that controls the parent.
- **Concurrency** follows `async-spawn-blocking` and `conc-atomic-ordering`. Profile changes exclude competing imports, downloads and settings edits. Pause, resume and cancel remain callable from another thread. A scan waits for in-flight calculation writes, then restarts the selected calculator. Visible play IDs take priority and status returns up to 1,000 updates per call.
- **Opt-in services** use per-process pacing with backoff, a persistent queue and three concurrent download slots with a single writer. Verify the requested revision in staging before publishing a new folder. Publication and the SQLite commit have rollback handling, but a crash between the two can leave a new folder on disk. 300 MiB is an archive acceptance limit. Progress-based cancellation cannot impose a strict network byte limit. Unattended downloads remain disabled in the CLI. Online credentials use a Toolbox-specific OS keyring entry. A copied standalone database cannot choose a keyring identity. No updater or release credentials are inherited.

## Scan performance

Use the [on-disk Realm fixture and timing example](../runtime/lazer/fixtures-dotnet/README.md#time-a-scan-with-files-on-disk) to measure the full import. The format 24 reader runs on an immutable snapshot. Filesystem work accounted for most of the elapsed time with actual beatmaps, covers and audio on disk.

- `perf-profile-first`, `conc-rayon-par-iter`, `own-arc-shared` — run independent checks in the existing one-to-six-worker pool. Check cancellation between batches of 512 paths or songs and 256 plays. Preserve the link, traversal, hash, size and revision checks. Keep SQLite cursors and writes on the scan thread.
- `perf-collect-once`, `mem-reuse-collections`, `perf-entry-api` — index the inventory once per scan, defer the full calculation map until a changed stable source needs it, and reuse its latest change set. A lazer-only import looks up fallback metadata by indexed hash in SQLite. Resolve canonical roots once for music, retaining the approved root for each file check. Reuse prepared statements inside each transaction.
- `test-fixture-raii`, `test-no-tautological`, `obs-no-sensitive-data` — disposable synthetic profiles test duplicate audio across batches, rollback, SHA-only plays and cross-host folder changes. The profiler reports aggregate counts and timings. This exercises file access and database commits end to end, so an isolated Criterion benchmark and compiler black boxes would measure a different workload. No new runtime, async task, file format, public service, wire contract or dependency is needed.

- `api-parse-dont-validate`, `num-overflow-explicit`, `mem-with-capacity` — account for every stable collection slot, omit only nulls, and cap the initial allocation by the available wire bytes. Keep the most recent valid index on malformed input.
- `perf-profile-first`, `own-borrow-over-clone`, `mem-drop-order`, `err-question-mark` — check existing map stamps before decoding and skip the separate probe for new or forced reads. Reuse the confined file handle for a bounded read, then check identity, length, modification time and canonical path before using its metadata. Each worker releases the handle before parsing. Keep the `maps-3` stamp layout, media references and SHA verification intact.

- `conc-scoped-threads`, `mem-reuse-collections`, `err-result-over-panic` — check one batch of up to 1,024 maps in the existing Rayon pool while the scan thread commits the preceding batch. Keep two reusable vectors and no queue. A checkpoint precedes each write including the final partial batch. Joining the scope after a transaction ends also drains the outstanding read on a write failure. Test rollback, interruption and retry against a clean index.

## Evidence and next checks

Run `pnpm verify` for integration. The [Rust to worker contract](../tooling/score-engine.test.mjs) generates 180 plays, calculates performance, links a player, transfers the complete snapshot and checks two ordered pages. [Profile tests](../crates/score-engine/tests/profile.rs) exercise a second writer, changed files, partial failure, rollback, media, calculator switching, closing and reopening through the old reader. The [Realm tests](../crates/score-engine/tests/realm.rs) use a [developer-only fixture generator](../runtime/lazer/README.md). All fixtures are generated. No personal history or credentials are required.

On Windows x64, a release-mode comparison used 61,206 distinct synthetic plays on one exact stable revision, a new cache for each importer and rosu-pp 4.0.1. SQL comparison found identical scores, calculations and artwork entries, including their IDs and serialized values. The index stamp differs by design from maps-2 to maps-3. A separate Windows native picker check displayed two stable rows and a Unicode lazer row from a generated managed profile without changing its checksum, modification time or sidecars.

| One synthetic run                      | Original Tauri inspect-library | Toolbox score-library |
| -------------------------------------- | -----------------------------: | --------------------: |
| First import, process wall time        |                         4.84 s |                5.50 s |
| First import, sampled peak working set |                        253 MiB |               237 MiB |
| Unchanged scan, process wall time      |                         662 ms |                 92 ms |

Three further runs alternated importer order and compared the saved rows after rescanning each profile. Scores, calculations, score links and artwork matched in all three comparisons. Median first import took 4.33 seconds in the original and 5.28 seconds in Toolbox. Median unchanged scans took 638 ms and 62 ms respectively.

The Toolbox CLI only returns a summary. The original also builds the display projection. These measurements exclude desktop rendering, use one repeated map and are unsuitable for predicting mixed-library startup. For `perf-profile-first`, repeat on identical mixed fixtures with multiple maps and record CPU time, memory, cancellation latency and time to the first usable page before changing concurrency. Treat the cold import cost as an open optimization target.

### Before retiring the original app

1. **Protect history.** Compare an explicitly supplied, sanitized fixture across released schemas, installations, link aliases and calculators. Check old player IDs, local-only plays and changed revisions. Review [Realm schema compatibility reports](https://osu.ppy.sh/community/forums/topics/2268789?start=10385102). Keep the original app available for saved work and unsupported profiles.
2. **Preserve the play-first workflow.** Retain dense score browsing, cross-page selection, visible calculator state, replay availability and recovery from a missing map. A missing replay must not hide the score. See this [osu! replay report](https://github.com/ppy/osu/issues/35746). Test unknown, absent and temporarily unavailable states separately.
3. **Review private operations separately.** Validate the [osu! API](https://osu.ppy.sh/docs/index.html), OS credential stores, user-confirmed destination selection and release packaging with disposable test accounts. The automatic suite uses fixtures and loopback servers. Existing settings, goals, saved searches and account associations need explicit transfer and recovery tests before retiring the standalone app.
4. **Later reuse.** Test another consumer against the shared media and database crates before extracting more interfaces. [Collection Manager's release notes](https://github.com/Piotrekol/CollectionManager/releases/tag/v1.3.0) are useful for future collection workflows. Collection writes, cross-profile sync and a replacement updater remain separate work.
