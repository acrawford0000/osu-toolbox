# Search consistency

This is the target behavior for the [Tauri search backlog](../TODO.md#tauri-search-and-session-state). It distinguishes what exists from work still to do. Use the [component catalog](catalog.md#tauri-components) to find implementations and examples.

## Choose the boundary

**Share the language and the rules. Compose the controls for each task.** A search box handles input and keyboard behavior. A query parser translates supported comparisons into typed filters. The screen decides which fields its records support and how to query them. The surrounding session owns selections, paging, sorting and remembered text.

| Layer           | Responsibility                                                                      | Start here                                                                                                                                                        |
| --------------- | ----------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Public UI       | Text, clear, focus, selection, range fields, paging and disclosure                  | [UI exports](../packages/ui/src/index.ts), [design system](../DESIGN_SYSTEM.md#collection-workspaces)                                                             |
| Query semantics | Operators, aliases, units, limits, validation, missing values and active summaries  | [Score queries](../packages/score-queries/src), [score filters](../modules/score-explorer/src/Filters.svelte)                                                     |
| Feature         | Supported fields, record meaning, query state, action context and reset policy      | [Replay search](../modules/replay-viewer/src/ReplaySearch.svelte), [music browser](../packages/ui/src/components/MusicBrowser.svelte)                             |
| Data owner      | Validate typed input, apply constraints to the full eligible set, then page results | [Replay bridge](../packages/score-bridge/src/managed/viewer.rs), [engine search](../crates/score-engine/src/replays/search.rs), [map catalog](beatmap-catalog.md) |

Keep one interpretation for each comparison. A control and a token for the same field should edit the same logical constraint. Preserve strict versus inclusive operators. Do not translate `stars>5` into `stars>=5`. Count a paired range as one active filter. Query changes restart paging. Returning from a detail view restores filters, page, selection and focus when the underlying records still exist.

## Search played difficulty in Toolbox

In Beatmap Explorer, Score Explorer, Replay Manager and Replay Viewer, **Filters** expands across the page below the search row. Use **/** to focus search. A picker inside a dialog takes priority. Results stay on the page. Edit a value or type a comparison in the search box. Escape in the panel collapses it and returns focus to its button. Closing the panel keeps the query. **Reset filters** clears it.

| Example             | What must match on the same play                                                                     |
| ------------------- | ---------------------------------------------------------------------------------------------------- |
| `ar>10`             | AR9 with standard DT or NC matches at about 10.33. AR10 at normal speed does not.                    |
| `stars>5 stars<=6`  | The selected calculator’s rating for the play is above 5 and at most 6. `sr` and `star` are aliases. |
| `glass ar>10 od>=9` | Text and both effective difficulty conditions match. CS and HP also accept comparisons.              |

The [shared parser](../packages/score-queries/src/searchText.ts) separates recognized comparisons from words. [Score queries](../packages/score-queries/src/difficulty.ts) and [native recording search](../crates/score-engine/src/difficulty.rs) use the recorded settings, including custom clock rates and Difficulty Adjust. Compare before rounding for display. A missing value never passes a comparison, including `!=`. A variable clock has no single effective difficulty. Its known stars can still match a star comparison.

[Replay search](../crates/score-engine/src/replays/search.rs) checks verified calculator values and matched exports before ranking or paging. Unmatched exports can still be found by name. Auto maps have no recorded play, so played comparisons temporarily restrict the picker to recordings. Clear them to restore the previous Auto choice. The inventory in Replay Manager keeps client, source and filename constraints on the same copy.

## Apply filters by capability

| Surface                            | Current implementation                                                                                                                                                                                                                                 | Next behavior                                                                                                                                                             |
| ---------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Score Explorer                     | [Filters](../modules/score-explorer/src/Filters.svelte) combines paired limits, mod boxes and played comparisons.                                                                                                                                      | Search long player lists by stable ID.                                                                                                                                    |
| Replay Viewer and embedded pickers | [Recording requests](../modules/replay-viewer/src/library.svelte.ts) carry played comparisons, mods, client, collection and ordering.                                                                                                                  | Support separate base-difficulty searches on Auto maps when indexed.                                                                                                      |
| Replay Manager                     | [Inventory filtering](../modules/replay-manager/src/library.ts) applies mods and played comparisons before paging.                                                                                                                                     | Keep copy selection and batch actions safe as filters expand.                                                                                                             |
| Beatmap Explorer and map pickers   | [Map and list controls](../modules/beatmap-explorer/src/Workspace.svelte) share a selection.                                                                                                                                                           | Use base difficulty for map-only results, including unplayed maps. Update the map and list together. Check other difficulty pickers when they expose a meaningful rating. |
| Music library                      | [LibrarySearch](../packages/ui/src/components/LibrarySearch.svelte) narrows collection choices by client and preserves the song query. An ineligible collection returns to All songs.                                                                  | Verify updates from other windows and first indexing without scores.                                                                                                      |
| Skins                              | [SkinSearch](../modules/replay-viewer/src/SkinSearch.svelte) and [SkinPicker](../modules/replay-viewer/src/SkinPicker.svelte) use the same client choices. Linked pickers remember text and client within their window. Slot choices stay independent. | Treat comparisons as text. Check session changes with detached windows.                                                                                                   |

**Client** means stable or lazer. **Installation** identifies one registered folder. **Recording source** distinguishes score history from exports. **Collection client** scopes available collections, independent of the installation that supplies playable audio. Use a typed client value so that changing a display label cannot affect filtering. Keep exact revision matching and existing queue semantics.

## Mod filters

Score Explorer, Replay Manager and the Replay Viewer picker use [PlayedFilters](../packages/ui/src/components/PlayedFilters.svelte) to compose difficulty fields and [ToggleFilter](../packages/ui/src/components/ToggleFilter.svelte) with [shared mod choices](../packages/score-queries/src/modFilter.ts). Double Time and Nightcore share **DT / NC**. **More mods** reveals additional individual boxes. Selected boxes stay visible when collapsed. **No Mod** clears other selections. Choosing a mod clears **No Mod**. Switching match mode preserves the selection.

- **Includes mod** is the default. Require every selected box. Additional mods are allowed.
- **Strict match** requires exactly the selected boxes. Order does not matter. Treat DT and NC as equivalent in either mode. Count an NC recording encoded with both flags once.

| Selected boxes | Includes mod                     | Strict match |
| -------------- | -------------------------------- | ------------ |
| DT / NC        | DT, NC, DTHD, NCEZ, HDNC, HDDTHR | DT, NC       |
| DT / NC and HD | DTHD, HDNC, HDDTHR               | DTHD, HDNC   |
| DT / NC and EZ | NCEZ                             | NCEZ         |
| No Mod         | NM                               | NM           |
| None           | All plays                        | All plays    |

Use the same synthetic plays in each test, including NM and an HD-only play. Clearing all selections removes the constraint. **No Mod** is exclusive. Keep selections when reopening, show full names on focus, support Space to toggle and distinguish selection without relying on color.

The DT / NC grouping only affects filtering. Display, difficulty, playback and score identity use the original mods and settings. The [score matcher](../packages/score-queries/src/model.ts) preserves existing exclusions in saved searches. The [replay matcher](../crates/score-engine/src/replays/search/mods.rs) filters before sorting and paging. Unknown recordings never match an active mod selection, including **No Mod**.

**Fun mods in lazer.** Keep the individual choices under **More mods** for now. Selecting Barrel Roll (BR) and Approach Different (AD) requires both. **Includes mod** accepts a play with BR, AD and DT. **Strict match** accepts BR and AD alone, in either order. A strict subset such as BR alone excludes BR with any extra acronym, including an unrecognized one. An unknown recording never satisfies an active filter. The [score and recording tests](../packages/score-queries/tests/mod-filter.test.ts) and [native replay tests](../crates/score-engine/src/replays/search/tests.rs) check these cases.

**Shortcut proposal.** A group checkbox would need a separate “at least one” condition. Expanding the group into the current list requires every member. Keep other selected mods mandatory. Show a mixed indicator for an explicit subset and preserve its individual selections when switching modes. If the whole group is active, ask the user to pick specific mods or clear the group before entering Strict. Never silently expand the group or discard a saved filter. Before exposing this shortcut, verify a ruleset-specific catalog, changes of ruleset, saved search compatibility, keyboard access and filtering before paging on both backends.

## State and recovery examples

The [shared browser fixture](../tests/search-session.ts) checks Beatmap Explorer, Score Explorer, Replay Manager and Replay Viewer. Focus **Filters**, press **/** and type `glass`. Press Escape inside the filter panel and check that **Filters** regains focus without clearing the query. Go to Home and navigate Back. **Reset filters** should clear the restored query and put the cursor in search.

The [viewer tests](../tests/replay-viewer.spec.ts) also open a taiko preview in a separate browser window. The main picker searches for `artist` on stable and the preview searches for `editor` on lazer. Escape returns focus to each picker. Loading another primary replay clears only the main search. Repeat with native windows and four slots before signing off on desktop behavior.

- **Stars.** With ratings 4.99, 5.00, 5.50, 6.00, 6.01 and unknown, `stars>5` finds 5.50, 6.00 and 6.01. The inclusive range 5–6 finds 5.00, 5.50 and 6.00. Unknown ratings return when the bound clears. Try reversed bounds, both sort directions and a change of calculator.
- **Sparse results.** Put the only match at candidate 257. The current replay engine can return an empty group with a continuation after 256 candidates. Keep Next reachable and distinguish filtered results from unreadable files.
- **Skins.** Compare four taiko replays. Type `taiko` once, choose a client and select four different skins. Reopening a slot keeps the text and client. Escape leaves that slot’s selection intact and returns focus. Resetting the main comparison clears its search. Detached windows keep their own search until closed.
- **Music.** Create stable and lazer collections called Practice with different members. A client switch never silently selects the other Practice. Play all and Shuffle use the chosen collection and search. Removing the setup row must leave no manual music refresh action anywhere.
- **Background updates.** Start Toolbox on Home. Change only collection membership, then add an unplayed song, then add a score. Verify the open library observes each successful publication without a score import prompt. Cover first launch with zero scores, another window publishing, an offline drive and an interrupted job. Keep usable data on failure. See [current startup behavior](score-explorer.md#update-saved-scores).

Give each scenario one synthetic fixture and reuse its expected outcomes across the relevant Toolbox routes. Start with [score comparisons](../tests/score-explorer.spec.ts), [recordings](../tests/replay-viewer.spec.ts), [linked sessions](../tests/replay-session.spec.ts), [playback](../tests/playback.spec.ts) and [startup](../tests/global-settings.spec.ts). Record what was actually tested, especially where mocks replace desktop commands.
