# Score Explorer working brief

**Stage** Integration handoff · **Owner** Shared collections

**[Tauri search](../search.md)** Use PlayedFilters with Replay Manager and Replay Viewer. Keep score ranges, date bounds and legacy exclusion handling here. A score publication also updates the shared music browser.

## Tauri background checks

Cards and table rows share the existing local replay availability check and Toolbox viewer callback. The offline fixture verifies a specific score ID, separate export, keyboard return to Inspect, the retained query and compact card fit. It stops at the viewer request, without exercising playback.

The performance settings retain a one-way switch for legacy rosu-pp histories. The keyboard fixture switches a managed history to Lazer 2026 and checks player retention. Shared imports, caches and CLI comparison paths keep both engines.

The [Fun mods filter](../search.md#mod-filters) keeps individual controls under More mods. The synthetic saved-search check covers keyboard clearing of a supplied group, retaining HD, applying an older Strict subset and recovering conflicting conditions or exclusions. Group activation remains a separate UI decision.

**Open score page** and **Copy score link** use the existing native score URL service on demand. Recheck aliases against the selected result. More than 64 aliases, conflicting IDs or stale results must never choose an arbitrary alias. Only an explicit open request launches the OS browser. The bridge accepts the local score ID and intent and obtains the URL from the resolver. The synthetic fixture checks keyboard activation, duplicate suppression, browser failure and recovery using isolated browser and clipboard mocks. The real browser handoff remains a native integration check.

The [gameplay breakdown](../gameplay-tags.md#check-which-maps-lack-labels) uses the selected player and ruleset. The worker groups each revision once and keeps conversions, unavailable files and unprocessed maps separate from model abstentions. Synthetic tests exercise the counts, verified reads and cancelled analysis. No conclusion about real low-star prevalence follows from fixtures alone.

Home owns the launch and return checks. Music also watches the shared publication token, independently of score decoding and calculator progress. The delayed inventory can run in disposable media storage while a history choice is pending. An interrupted import still requires explicit recovery. See [the update guide](../score-explorer.md#update-saved-scores) for the small stable and lazer comparison and [Music](../music.md#when-the-library-changes) for the listening workflow.

Synthetic Rust and browser checks cover publication rollback, a competing writer and process interruption, startup on Home and changes to songs or collections without a new play. The remaining desktop check needs two actual Tauri windows and disposable installations.

## Shared Toolbox copies

The approved incremental collection filter uses the [shared picker](../../packages/ui/src/components/CollectionPicker.svelte) and existing version database. Filter by immutable ID and version, preserve all ordered entries when appending and require a deliberate retry on conflict. See the [app guide](../score-explorer.md) and both-host cases in [Playwright](../../tests/score-explorer.spec.ts). Integration should run the native collection_copies and beatmap_atlas tests with the exchange workstream's create-from-hashes API.

## Slint parity pass

- Dalton selected the released Tauri layout. Compare identical 123-row preview data, first page of 73 Nori one-miss scores, full and compact standalone and Toolbox. Keep the original small test fixture for regression cases. Generate the released fixture with tooling/score-preview.mjs.
- Reuse the native searchable picker, pager, media cover, artwork worker and rail. Score Explorer reads an explicitly requested shared snapshot passively, without adopting or upgrading old databases. Folder scans and new imports still live in the session. Older libraries require upgrading in Tauri.
- Current checks include player IDs across searches, first-page and last-page counts, two other matching attempts, cancellation, passive reads and mode filters. Verify the matched memory report separately from frame timing. Further gaps include Score Map, cross-player comparison, complete navigation history and full artwork parity.

## Slint migration

User approved the released Toolbox layout for Toolbox and standalone and waived the A/B/C pause. Preserve newer behavior, accessibility and offline use. The score-explorer workstream owns the module. Parent owns the host, verification and sign-off.

- Reuse History, calculations, Viewer and the shared native controls.
- Import safe scores and page, filter, export and return. Check cancellation, restart and failure recovery.
- [Workflow evidence](../slint-workflows.md) and [integration status, revisions and reviews](../slint-port.md). Native parity is pending.

### Compiled evidence

- Run hosts15, ff44def, Toolbox and standalone, WGPU and software. The callback checks passed with temporary data. 16 sample scores page as 12 then 4. Outcome index 5 yields three rows.
- Next release comparison against v0.10.1, a1b3b61. Import fixture scores, filter by a saved collection revision and compare exported IDs with all matched pages.

### Native saved searches and filters

- Both hosts use **Saved searches & filters** (**Filters** in narrow windows). Apply edits to refresh from page one, or save the draft with the current query, player, mode, source, outcome and sort. Cancel discards unapplied edits. Open returns to Explore. Remove deletes the named search.
- The existing score worker reads and updates up to 50 unique names in the native data directory under a shared lock. Invalid files are left untouched. Player selections use the current native roster name. Missing players block saved search restoration. A same-library import keeps the active filters, view and clamped page and reselects the player after roster sorting.
- Verify on synthetic data in both hosts. Set June 21–27, 2026 inclusive on the sample, save, reset and reopen. Expect sample-0 and sample-1 in a date-descending CSV. Check duplicate rejection, removal and restart. Rust tests and native captures await parent verification.
- Remaining gaps include linked player IDs, webview storage migration, collection and tag filters, hiding later full combos, per-map result limits and full navigation history. Imported scores remain session-only.

### Nearby plays in Toolbox

- The Medal Browser shortcut opens the current shared player’s award in Score Explorer. Check the name against Preferences on entry and while open. Query only imported session scores by assigned numeric ID, across all modes, with both UTC endpoints included. The six released intervals start at ±15 minutes. Results are newest first with 12 per page.
- Use synthetic histories to verify a midnight award, offset timestamps, mismatched and unassigned IDs, missing imports, sample exclusion, changed default player, scan cancellation and a second page. Return to the filtered medal and reopen Explore to check the previous search. Standalone has no shortcut.
- The native host keeps its own window’s preferences and session imports. Cross-window player updates, persisted managed histories and restoring keyboard focus to the originating medal need integration review. Parent owns compiled checks and captures.

### Native navigation and report comparison

- The native history keeps up to 64 screens in memory. Check the selected play, page, page size, filters, and scroll offset after Back and Forward. Opening a new screen discards the forward branch. Changing libraries or rebuilding the roster clears history.
- Use `./tooling/slint-library-check.ps1 -Run scoreReports` for matched standalone and Toolbox screenshots at 480 and 1440 logical pixels. Add `-LocalScores` to check a temporary copy of the installed database. Keep the comparison report synthetic.
- The first compiled navigation pass restored a selected play and scroll position on page two through Progression, a period drill-down, two Back actions and two Forward actions. The four synthetic host and size cases and the local snapshot passed.
- The Windows software-renderer run checked cross-page details, Back and Forward through the popup, period drill-down, zoom state and selection, pan, Fit map and List paging. Score Map re-entry restores the previous list or camera. The chart uses clipped paths because software rendering ignored rotated rectangles. The comparison checks the sample curve’s vertical extent. Native grouping uses rulesets and revisions until gameplay tags are available.

- Evidence runs `scoreReports` and `scoreLight` each matched eight synthetic states across four Windows host and size cases. The offline overlay and navigation checks passed. The optional installed-history run found an approved local cover on page two and restored a different selected play and the map camera. It produced no screenshots. Use `-LocalArtwork` with a current debug build to repeat.
- Still open for Tauri parity are the audio shortcut, gameplay tag grouping, linked-player behavior, exact shared select styling and the remaining rail destinations. Compare the narrow map strip by scrolling to its actions.

### Native play search and details

Reused MediaCover, added MetricGrid, and shared PlayFilters with both replay searches. Compare the Play details stage with the Tauri reference. Song playback from the dialog, online replay actions and BPM lookup remain open. Run `tooling/slint-library-check.ps1 -Artwork` for the synthetic comparison matrix.
