# Score Explorer working brief

**Stage** Integration handoff · **Owner** Shared collections

## Shared Toolbox copies

The approved incremental collection filter uses the [shared picker](../../packages/ui/src/components/CollectionPicker.svelte) and existing version database. Filter by immutable ID and version, preserve all ordered entries when appending and require a deliberate retry on conflict. See the [app guide](../score-explorer.md) and both-host cases in [Playwright](../../tests/score-explorer.spec.ts). Integration should run the native collection_copies and beatmap_atlas tests with the exchange workstream's create-from-hashes API.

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
