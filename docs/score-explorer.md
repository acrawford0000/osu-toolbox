# Score Explorer

See [Map layout and pan performance](atlas.md) for how tags get their positions, what changes between libraries and how to reproduce the drag benchmarks.

Open **Score Explorer** in Toolbox or start the independent executable. Both render the [same feature](../modules/score-explorer) and follow the [approved design](score-explorer-design.md). In the combined app, **Back to Toolbox** returns to the launcher. Open Score Explorer again to resume the current session.

## Choose your data

**Library & settings → Performance calculator** shows Lazer 2026 for new libraries. If your shared history still uses rosu-pp, choose **Use Lazer 2026** to switch. Opening the library leaves that choice alone. The switch keeps your scores. PP and stars can disappear until the exact map is installed and a matching result is available. Score Explorer no longer offers a switch back. Play details still identify the calculator that supplied a saved result.

With **Lazer 2026** selected, Toolbox recalculates PP and stars in the background after a calculator update. It needs the exact installed map revision. The calculator supports fixed custom speed changes and standard maps played as taiko, catch or mania. The **if FC** estimate repairs misses and restores combo while keeping lower judgements. In catch it restores missed fruit and droplets but keeps missed tiny droplets, which affect accuracy without breaking combo. See [how the calculator chooses a ruleset](score-explorer-backend.md#lazer-calculator).

- **Try sample** uses fictional scores. Browser previews use this path.
- Choose **Import scores → Detect installations** or open **Library & settings**. Review the resolved paths and click **Add** for each installation you want. Use **Add installation** to choose another stable or lazer folder or a separate stable Songs directory. Multiple stable folders and lazer work together. After you add a folder, Toolbox or standalone Score Explorer starts checking it automatically. Neither client needs a separate runtime or [API credentials](shared-api.md).
- A **library** is the shared searchable index of imported plays. Original game files stay in place. Linked copies of the same stable and lazer play appear once. Removing a folder stops future reads and keeps the imported scores. Use **Open imported scores** to return to saved plays directly. **Close library** lives in **Library & settings** and keeps scores and folders intact. It closes the library for this session. The next launch reopens saved scores, even if you last viewed a sample.
- [Shared score history](shared-score-storage.md) works in either installation order. On upgrade, choose the existing history to copy. Both apps can stay open during a scan. The music player uses the shared index. [Beatmap Explorer](beatmap-explorer.md) can populate it before any score import.

## Update saved scores

Toolbox starts checking approved installations on Home, even if you never open Score Explorer. Entering Score Explorer or returning to the window also requests an update. Standalone Score Explorer checks on startup and return. Saved results open immediately. If a check cannot start, the window retries once after five seconds. If osu! is still saving or an installation is offline, completed imports remain available. Close the game and use **Scan scores** to retry. A pending interrupted import waits for **Resume** or **Discard**. One writer can scan the shared history at a time.

- **Scan scores** checks stable scores.db, stable collection.db and the lazer Realm revision. The first import builds the shared media index. Later checks use the saved map revisions and load the maps required by new or changed plays. The window schedules a separate inventory 15 seconds after a successful background check, at most once every five minutes per window. Returning to the window keeps the original deadline. If a check is running then, the inventory follows it. This pass reconciles edited, removed and restored maps, lazer collections and audio files that arrived separately.
- **Force rescan** rechecks all configured installations, map revisions and score records. The stable calculator can still reuse results for identical plays. Check **Library & settings → Score library** for the last scan time, duration, checked and skipped folders, new scores, unchanged plays in updated folders, calculations and error count.
- **Import score file** opens a native file picker for a single stable scores.db, including renamed copies. The importer validates the selected file by content. It keeps new plays, skips duplicates and adds no installation. To update a shared copy later, select the newer file again. This import can use beatmaps already in your library.

### Verify the update path

After [preparing the synthetic Realm reader](../runtime/lazer/README.md#prepare-and-test), run `cargo test --locked -p score-engine --test realm --test music -- --include-ignored home_` for the small paired fixtures. The mixed stable and lazer case compares every score, map, song and collection with **Force rescan** after a map edit and a membership change. The Songs-only case checks publication rollback, retry, disconnection and missing audio through a second reader. [Browser coverage](../tests/playback.spec.ts) uses simulated desktop commands on Home.

Run the [synthetic Realm setup](../runtime/lazer/README.md#prepare-and-test) once and use `cargo test --locked --release -p score-engine --test realm compare_warm_updates_with_a_repair -- --ignored --nocapture`. This creates temporary stable and lazer installations, imports 35,000 plays, adds three stable and two lazer plays, then compares every projected play with **Force rescan**. The benchmark removes the lazer revision cursor before the update to simulate an older library.

One Windows release run with the rosu calculator took 3,568 ms for the first import, 34 ms for a warm **Scan scores**, 6 ms for the unchanged startup check, 1,698 ms to import five additional plays and 5,848 ms to force a rescan. The update preserved 35,000 plays and calculated three new stable results. The synthetic lazer rows have no stored map files. All 35,005 score projections matched after repair. These are importer times excluding fixture creation, background calculations and rendering.

## Combine previous usernames

Open your imported scores and go to **Library & settings → Player names**. Choose the **Display name** to keep and a **Previous username**. Check the combined play count and choose **Link names**. Repeat for additional names. Use **Unlink** to split them again.

Capitalization variants and names already associated with the same account are grouped automatically. In **Library & settings → Player names**, choose the display name and a previous username, check the combined play count and select **Link names**. This groups all local plays from the selected entries, even when a former username now belongs to a different osu! account. Use **Unlink** to separate them again.

Manual links affect browsing, progression, comparisons, retry lists and replay searches in Replay Viewer and Skin Studio within the same Toolbox profile. They preserve original play records, account IDs, replay ownership and CSV names. Links stay in this app's managed history. Sample data and external read-only libraries stay separate. Links follow the exact selected entries. If a later import replaces a name-only entry with a known ID, the old link becomes inactive. Select the new entry explicitly to group it.

## Nearby plays

In Toolbox, open an earned medal in [Medal Browser](medal-browser.md#find-plays-near-an-award) and choose **View nearby plays**. Check the award time, player and numeric osu! ID. Score cards show local plays across all modes, closest to the award time first. Each card shows the time before or after the award. Equally close plays are marked **Tied closest**. Select a card to inspect the score, check online or export a replay. **View Replay** on a card opens an available local replay directly. Both UTC endpoints are included. Change **Time before and after** from 5 minutes to 12 hours on each side. **Back to medal** returns to the selected medal.

This search uses the account ID assigned by the local score engine. That assignment may come from historical names. Display links under Player names do not expand the search. Unassigned plays, including some stable imports, and sample scores are excluded. A nearby play cannot prove what earned the medal.

If no scores are open, choose **Open imported scores** or use **Library & settings** to add installations and scan. If several saved histories are available, choose which one to copy first. Return with browser Back. If the account has no local matches, check your installations. For an empty interval try a wider range.

The [worker query](../packages/score-queries/src/scoreStore.ts) uses the existing snapshot and keeps regular Explore filters separate. Run `node --test packages/score-queries/tests/nearby.test.ts` and `pnpm test:affected --spec tests/nearby-plays.spec.ts` for synthetic account, time and navigation checks.

## Search by difficulty

Managed histories also support [Japanese title search](search.md#japanese-song-titles). Switching between original and romaji in Global Settings updates the open list, details and score map. It preserves IDs, search terms and the stored spelling used for copies and CSV.

Choose **Filters** to expand the controls across the page below the search bar. Results update while you edit. **Done** or Escape in the panel closes it and keeps the filters. **Reset filters** clears them.

Choose a result preset under **Discover**. In the panel, switch between **Includes mod** and **Strict match** without losing the selected [mod boxes](search.md#mod-filters). The stars, PP and accuracy limits each have their own paired inputs. Remove an active filter with its chip, including limits restored from older saved searches.

Open **More mods** to select individual lazer Fun mods. Picking BR and AD together requires both. If a restored filter requires **Any Fun mod**, clear that condition before choosing **Strict match** or **No Mod**. This keeps the individual choices in place.

Try `ar>10 stars>5`. Approach rate uses the play’s mods and clock speed. AR9 with 1.5× Double Time plays at about AR10.33. Stars use the selected calculator’s result for that play. The AR, OD, CS and HP fields edit the search text. Min and max limits are inclusive and combine with any typed comparisons. See [played difficulty](search.md#search-played-difficulty-in-toolbox) for aliases and missing values.

## Compare attempts

With a verified local replay, use **View replay** on a score card or table row to open it in Replay Viewer. **Back** restores the same results and focuses the play's Inspect button. **Export replay** saves a separate copy. Both actions work offline. If no local replay is available, open play details for online options.

Choose Cards or Table and open a play. The popup contains the cover, difficulty, judgments, PP, FC estimate, retry and available replay actions, and the attempt comparison. Go to another play using the controls at the top or select an earlier attempt in the history. The comparison can include a play outside the current filters. Escape or Close returns focus to the opener without rearranging the page.

Choose **Open score page** to send the official osu! address for the selected imported play to your default browser. Play details stays open. Toolbox resolves the ID locally. The browser needs a connection to load the page. A successful handoff does not verify that the score or replay is still public.

**Copy score link** works offline, even if the browser cannot start. If clipboard access fails, the dialog shows the link for manual copying. Both actions prefer a unified score ID and fall back to a ruleset-specific legacy ID. Neither requires an API connection. A local-only play can lack both IDs. Its details and any available local replay still work.

Use the selector beside the page numbers to adjust the page size. Explore starts at **36**. Choose 12, 24, 36, 48, 72 or 96. The choice persists locally across Cards and Table. The offline sample has 73 matching one-miss plays so you can test a partial last page.

**Progression** plots filtered monthly or yearly averages and retains the period table. Save searches, copy a page or export filtered results as CSV. Missing media leaves the play available.

**Retry list** ranks PP or SS opportunities. Select the question mark beside Recommendations for the eligibility rules and the factors that affect rank. Pin a play to track it on the right.

**Compare players** puts search first, then the two players and the mode. Cards show the date of each play in UTC and the PP lead on the higher-scoring side. Switch to List for more rows. Retry and Compare each start at 20 results, with choices from 10 to 50 in steps of 10 beside the page numbers.

## Score map

In the sidebar below **Retry list**, open **Score map**. Each circle represents one play. Linked stable and lazer copies count once. Retries have their own circles. The map starts with all players and modes, independently of the filters in Explore.

Drag to pan and scroll to zoom. Select a circle to see that play below the map. Zoom buttons move in toward the selected play. Use the region picker to jump between neighborhoods. Use the arrow keys to move between plays, Enter to inspect a score and Home to fit the map. For a crowded area, search or use **List**, select a play and return to **Map**. The attempts button shows the same player's attempts on that revision and mode across mods.

The map groups by mode and the first available gameplay tag. Secondary tags remain searchable. A play without a matching tag appears under **Untagged**. Run **Analyze local maps** to fill in available tags. Turning off **Include estimates** regroups estimated plays under Untagged. Ordinary searches keep positions fixed. Colors distinguish neighboring districts and carry no performance rating.

## Explore gameplay tags

Open **Gameplay tags** above the imported score results. Select a player and mode. **Analyze local maps** checks all four modes and saves results for every player. Turn off **Include estimates** to see only community labels. Select a circle to explore related tags, then **Filter scores** to browse the plays with the center tag. [How counts, sources and estimates work](gameplay-tags.md).

The [untagged map breakdown](gameplay-tags.md#check-which-maps-lack-labels) shows played star ranges and reasons for missing labels in the selected mode. Choose **Analyze local maps** to distinguish unavailable files from maps the model checked but could not label.

## Filter by collection

In **Filters → Collection**, choose **Toolbox copies** to include or exclude a saved version. The list-plus button beside Collection creates an empty copy. In **Play details**, choose **Add to copy** to append this difficulty or create a copy with it. Copies are shared with [Replay Viewer](replay-viewer.md) and [Beatmap Explorer](beatmap-explorer.md).

Saved filters keep the copy ID and version. Returning to the window refreshes the choices while the filter stays pinned. Repeated entries match a play once. A missing file can still match a known score hash. Both **Copy page** and **Export CSV** check for newer versions. Select the latest version in Filters or clear the collection to resume export. If a save conflicts, reload the list and confirm the destination again. See [copy storage and recovery](collection-manager.md).

Open **Filters → Collection**. Choose the list and include or exclude its exact difficulty revisions. The client and folder number distinguish duplicate names. The same selection applies to counts, searches, pages, summaries and export. Use **Refresh collections** to pick up edits without rescanning songs or scores. A saved selection whose contents changed must be reselected or cleared before export. Filtering leaves the music queue alone.

## Slint play details

Click a play or press Enter on its card. Use Left and Right to browse the filtered results across pages. Escape returns to the card. **Play details** shows the cover, modded rating, calculated PP and full-combo estimate, accuracy, combo and hit judgments. The Beatmap panel adjusts available difficulty values for the recorded settings. A dash indicates missing data, including variable rates without a single difficulty. Choose **All mods** to compare attempts outside the current mod combination.

## Listen while browsing

**Browse music** is also available in the Toolbox launcher. [Start from an unplayed song or a collection](music.md), then open a score to change the track. Use **Previous song** to return to the interrupted queue.

Open a play and choose **Play song**. A successful load closes the popup. Managed imports use the local game files. The fictional sample includes a short original keyboard tune.

The player is always in Score Explorer's sidebar. Expand it for seeking and volume, or use **Float music player** to move it within the window by dragging the handle or using the arrow keys. Dock it to restore the sidebar controls. Narrow windows put the sidebar in the navigation drawer. The playing or paused track follows you back to Toolbox and into any other app in that window. Stop releases it. A new selection or Stop supersedes any pending track change. Standalone processes have separate players.

The original app remains the fallback for preferences, old saved work and unsupported profiles. See [remaining work](../TODO.md).

## First closed-library milestone

This section records historical work. The read-only viewer and its picker have been retired from both apps. Its review and closed-file benchmark follow. Native import and calculation have separate [limits and tests](score-explorer-backend.md).

## How this design was chosen

| Review                     | Evidence                                                                                                                                                                                                                                                                                                                                                                                    | Decision                                                                                                                                                                           |
| -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Usage first                | The [guide](https://github.com/acrawford0000/osu-score-explorer/blob/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c/docs/guide.md) emphasizes switching sources, finding near misses and reviewing progress.                                                                                                                                                                                      | One library, visible coverage, a compact comparison table and a secondary monthly view. Expose selection and recovery early.                                                       |
| Screenshot pass            | The original [chokes view](https://github.com/acrawford0000/osu-score-explorer/blob/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c/docs/images/ss-chokes.png) makes result presets and judgments easy to find. [Progression](https://github.com/acrawford0000/osu-score-explorer/blob/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c/docs/images/progression.png) puts time and sample size in context. | Keep those presets and the hit breakdown. Label the number of plays behind each metric. Defer artwork and charts until local assets and accessible chart interactions have owners. |
| Component review           | Two windows need the same semantics and focus behavior.                                                                                                                                                                                                                                                                                                                                     | Use the shared header and mark, labeled Select, filter layout, Metrics, wrapping Table cells and a contextual Dialog. Keep domain calculations in the feature or Rust.             |
| Product and project review | [Local Profiles](https://github.com/jonathant09/osu-local-profiles) supports offline exploration. [Players have asked for portable local history](https://github.com/ppy/osu/discussions/38973). The old library already contains linked attempts and calculator versions.                                                                                                                  | Make a closed cache the first native input. Keep attempts visible without PP. Distinguish native game ingestion and future export work on the [roadmap](../TODO.md).               |
| Backend review             | Upstream reports a [61,206-play comparison](https://github.com/acrawford0000/osu-score-explorer/blob/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c/docs/desktop-comparison.md).                                                                                                                                                                                                                  | Test that record mix, check client identities before merging, bound reads and encode the response once in a background worker.                                                     |

The table fits more comparable information in one view and works without local artwork. The Toolbox sidebar identifies Score Explorer and provides **Back to Toolbox**. [Dark](../tests/score-explorer.spec.ts-snapshots/explorer-dark-win32.png) · [Light](../tests/score-explorer.spec.ts-snapshots/explorer-light-win32.png)

## Reuse, safety and performance

- [osu-scores](../crates/osu-scores) supplies a portable score model and stable accuracy with widened integer arithmetic. [score-cache](../crates/score-cache) validates a snapshot and projects saved plays. Lazer accuracy stays unknown when absent. Saved calculator overlays must match their engine and inputs. The closed-file reader does no fresh PP calculation. The player filter uses saved display names. Account profiles and aliases still need migration.
- [rusqlite 0.44](https://github.com/rusqlite/rusqlite) exposes [SQLite byte-image reads](https://sqlite.org/c3ref/deserialize.html) and query limits. SQLite only sees a private in-memory image. Changes to WAL header bytes apply to that image alone. A read-only connection to the original path can still involve sidecars. The adapter refuses non-regular files, symbolic links, multiple hard links, active sidecars, conflicting identities, malformed rows and ambiguous aliases.
- The retired desktop reader used a native dialog with one cancellable read at a time. Current desktop commands open the managed profile directly.
- Bounds are 512 MiB for a closed file, 100,000 raw rows and 100,000 links, 128 MiB of selected inputs, 64 KiB per SQLite record, 1,024 bytes per display string and 64 MiB for the complete JSON response. Unusually complex inputs can also hit the SQL work budget. Rejection leaves the previous results in place. The frontend currently holds the whole projected library in memory and renders one page of results at a time.

## Reproduce without real scores

```sh
cargo run -p score-cache --example fixture -- target/sample-library.sqlite
cargo test --release -p score-cache --test library -- --ignored --nocapture
```

The fixture command requires a new file path. Open it from Score Explorer in Toolbox. Expect four plays from five stored rows, including Skyline under either client. Search for Yoake, inspect mania judgments, press Escape, then cancel a replacement. Check the source hash and directory contents before and after.

The synthetic benchmark creates a 44,732,416-byte library with 52,113 stable and 20,384 lazer rows. It merges 11,291 aliases to 61,206 plays and separately tests oversize rejection. A Windows release run measured 265–277 ms for three reader passes. The test process peaked around 143.5 MiB of working set, including fixture generation and the rejection test. Input contents, cache state and hardware matter. These figures exclude IPC, WebView parsing, indexing and rendering. They do not measure parity against an installed release.

### Length in score details

The shared beatmap panel keeps native details at full precision. On a score, it applies that attempt’s difficulty settings and fixed clock rate to the displayed stats, tempo and duration. AR, CS, OD and HP show one decimal and the calculated stars show two. Unknown speeds and unavailable conversions keep an explicit base label. Duration spans the first playable object to the last playable end across all objects, including holds, spinners and repeated sliders. It excludes audio lead-in and outro, and includes breaks. Missing map data stays unavailable. The cached details lookup uses the existing bounded replay decoder for slider tails without a database migration.

## Score Downloader

See the [Score Downloader guide](score-downloader.md) for player scores, leaderboards, replay downloads and game imports.
