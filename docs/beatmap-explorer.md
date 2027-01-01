# Beatmap Explorer

## Toolbox copies

Open **Filters → Collection** and select a saved version under **Toolbox copies**. Use the list-plus button beside Collection to create an empty copy. Choose **Add to copy** on the difficulty inspector to append the exact revision, including a repeat, or start a copy with that difficulty.

The atlas and list show each matching installed difficulty once. Installation, mode, search and tag filters still apply. Missing and duplicate entries stay in [Collection Manager](collection-manager.md). Returning to the window refreshes available versions. Choose a newer version explicitly to change the filter. A conflicting save requires reloading the choices and confirming the destination again. Game collections and playback stay separate.

See [Map layout and pan performance](atlas.md) for how tags get their positions, what changes between libraries and how to reproduce the drag benchmarks.

The December 19 decision pairs [A’s full map](beatmap-explorer-design/A.png) with [B’s difficulty inspector](beatmap-explorer-design/B.png) in an on-demand dialog. Those two images are design previews using fictional data. The implemented [workspace](../modules/beatmap-explorer/src/Workspace.svelte) is shared by Toolbox and the [standalone host](../apps/desktop/beatmap-explorer).

## How locations are chosen

The same-day correction keeps the approved full map, colors, controls and optional inspector. [Beatmap Explorer’s geography](../packages/score-queries/src/beatmap-regions.ts) is computed from installed revisions. Score Map keeps its original coastline. Earlier measurements below used the first shared-coastline build unless otherwise noted.

1. Modes are placed by population. Each has space for its own coastline, including small modes. The curve follows the relative size and order of the tag regions. Its roughness is decorative.
2. Within a mode, the first supplied tag is a grouping key. Its position in a tag list does not indicate confidence. Other tags on the same revision connect that group to neighboring groups. The layout visits strong links first, weighted by shared occurrences divided by the geometric mean of group counts. Untagged gets its own space. Distances between individual circles have no gameplay interpretation.
3. The worker partitions the resulting grid and places one point per revision in catalog order. Identical inputs give identical positions. Search and ordinary filters mask points. Changes to the population or the estimates toggle can reshape the map. When zoomed in, the camera follows the retained revision or its first matching replacement.

On the same disposable copy of 63,869 revisions used below, the updated Windows layout produced 90 regions including estimates and 86 with community tags only. Three worker runs took 100.9, 99.5 and 100.6 ms with estimates and 101.7, 104.6 and 93.8 ms without. These times cover creation of the production layout worker through receipt of the transferred geometry in WebView2. They exclude the native database read and canvas painting. The measurements used a hidden development host to isolate the catalog. The [regression suite](../packages/score-queries/tests/beatmap-atlas.test.ts) compares different populations at the same size and checks deterministic placement and 250,000 distinct point positions.

The marker moves immediately on selection. Keep the last complete card mounted until the matching sibling lookup resolves. The inspector and audio are unavailable for the previous selection during this interval. The aligned metric columns keep the canvas height independent of tag lengths, installation counts and action labels. Test both the CSS and backing dimensions during a delayed lookup.

## Browse without importing scores

1. Choose **Open Beatmap Explorer** in Toolbox. Add any missing game folders in **Global Settings**. Choose **Refresh library** to index new folders or upgrade an old index with missing mode or mapset information. An existing index works offline. The app never starts a scan or an analysis on launch.
2. Each circle represents an exact installed difficulty revision, even with no scores, no tags or missing audio. Identical stable and lazer copies share a circle and retain their locations. Two edits of the same online ID remain separate. Regions represent native mode and primary gameplay tag. Choose **How the map works** for the in-app explanation.
3. Pan and zoom or **Jump to region**. Search with **/** for title, artist, mapper, difficulty and gameplay tags, including secondary tags. Choose installation and mode in the toolbar. **Filters** opens collection and tag controls directly below it. **Done** or Escape closes the panel and keeps your filters. Filtering leaves the geography in place. **List** offers a keyboard-accessible route to every revision. Its page size is next to pagination. Mouse Back restores the previous view.
4. Select a circle, then open the difficulty count on the compact strip. The inspector shows the cover, mapper, mode, source, revision, tag origin and related difficulties for the chosen installation. You can switch difficulties or explicitly clear filters to reveal a hidden sibling. Escape returns focus to the opener. **Play audio** uses the shared player and can keep playing while you switch apps.
5. **Analyze local maps** is optional. It processes unplayed maps too, reuses cached work and saves finished batches on cancellation. Community labels take priority. Turn off **Include estimates** to treat local predictions as untagged. A missing tag never removes a map from the library.

A mixed-drive refresh publishes only available locations. Reconnect missing folders and refresh again to restore those maps. Cancel before publication to keep the previous index. When a second host changes installations or publishes maps, collections or tags, returning focus revalidates the snapshot. Native queries check the current grants and reject expired tokens independently.

### Search base difficulty

Open **Filters** and choose **Index base difficulty**. This optional job checks all installed revisions, including unplayed maps and maps outside your filters. **Cancel indexing** preserves completed batches. Run it again to reuse them. **Analyze local maps** remains a separate job for gameplay tags.

Try `streams stars>5 stars<=6 ar>=9`. The map and list use the same results. Stars, AR, OD, CS and HP use the native ruleset with no mods. A single value in the field means equality. Type both bounds in the search box for a range. Editing that field replaces its comparisons. **Done** or Escape keeps the filters. **Reset filters** clears them.

Only indexed values can match. The skipped count covers maps that meet the other text, tag, mode, collection and installation filters but lack a required value. It can include unavailable or unsupported files. Unknown values also fail `!=`. Clear the comparisons to see those maps again. Search can use cached values offline. Opening a difficulty still requires a verified local copy.

## Shared implementation

- **UI** — The module reuses the branded `AppShell`, global settings, media controls, `AtlasWorkspace`, `PointAtlas`, `MediaRow`, `Modal`, `ComparisonPanel`, `Table` and `Pager`. Beatmap Explorer and Score map share [point placement and contour tracing](../packages/score-queries/src/atlas.ts), [spatial index](../packages/ui/src/components/atlas/view.ts) and [canvas painter](../packages/ui/src/components/atlas/paint.ts).
- **Identity** — [Catalog publication](../crates/score-engine/src/catalog/identity.rs) keeps native mode and verified installation-specific set membership from the existing stable and lazer readers. A direct stable set folder or a live lazer set ID establishes membership. Ambiguous, nested or unknown relationships stay visible without invented siblings. Older published indexes load with unknowns until refreshed. The shared [metadata reader](../crates/osu-media) accepts the [documented v128 file header](https://osu.ppy.sh/wiki/en/Client/File_formats/osu_%28file_format%29) in either client.
- **Memory** — The [Rust atlas API](../crates/score-engine/src/catalog/atlas.rs) streams one 20-byte record per revision plus a tag dictionary. Each record holds the exact 16-byte digest, mode, provenance and tag-list index. The [layout worker](../modules/beatmap-explorer/src/layout.worker.ts) transfers the buffer and coordinates. The webview keeps no duplicate title list or score history. Search returns a four-byte mask per record. Zoom labels, list pages, a single cover and at most 100 sibling records load separately.
- **Interaction** — The painter reuses a cached overview and requests software-backed 2D caches for dense maps (32,000 points and above). On supported hardware, [WebGL2 draws dense groups of dots](atlas.md#dense-dot-rendering) into those caches. Canvas handles small updates and fallback. A filter change releases the old overview. Leaving the app terminates outstanding layout work and drops graph data. The shared player has its own lifetime.

## Windows benchmark with four local folders

An optimized Rust build read three registered stable folders and one lazer folder. The test used a temporary copy of the folder registry and tag cache with an empty score history. The original game folders were read only. Initial timings use the existing tag cache. This was a fresh catalog with a warm OS file cache.

| Measurement                   | Result                                                                        |
| ----------------------------- | ----------------------------------------------------------------------------- |
| First catalog publication     | 33.92 s, 137.9 MiB sampled peak working set for the indexing process          |
| Indexed locations             | 55,396 stable and 51,284 lazer                                                |
| Distinct difficulty revisions | 63,869, including 42,512 shared between clients                               |
| Native modes                  | 44,018 standard, 7,473 taiko, 1,447 catch, 10,931 mania                       |
| Set membership                | 63,790 with a verified set and 79 retained without one                        |
| Gameplay tags                 | 12,538 tagged and 51,331 untagged                                             |
| Shared media                  | 16,557 songs and 99 collections                                               |
| Packed atlas                  | 1,398,922 bytes (1.33 MiB)                                                    |
| Rust median of three reads    | 364 ms for the atlas, 27.35 ms for search, 2.66 ms for the first selected set |

The first pass surfaced one aggregate scan warning. Auditing headers recovered 101 v128 files (28 stable and 73 lazer). The final stable scan skipped 17 files, comprising 15 empty files, one malformed header and one with blank artist and title. The earlier pass took 123 seconds on a less warm filesystem. The difference cannot be attributed to the parser change.

### Opening the Windows desktop app

From the already-running Toolbox launcher to a drawn map with a selected difficulty, three visits took **906, 757 and 696 ms**. Entering `hard` through the search field took **273, 261 and 273 ms**, including the 150 ms debounce. Opening the inspector for the current selection took **32, 18 and 21 ms** with the sibling page already fetched. The 95th percentile for a cached pan at 150% zoom was **3.3, 3.2 and 3.4 ms**. This measures the pointer event through drawing the cached overview and a pixel readback, excluding final labels, compositing and display latency.

The benchmark ran in a hidden release Tauri window at 1500 × 960 via WebView2 automation. The canvas was 1203 × 668 pixels. Each visit included search, clearing search, opening and closing details, five pan warmups, 30 measured moves and returning to Toolbox. Entry includes polling, two animation frames and a pixel readback. The native indexer included v128 support. The display benchmark used the optimized renderer on that published catalog before the final focus revalidation, cover reuse and placeholder adjustments.

| Aggregate memory across Rust and WebView2                        | Working set | Private committed memory |
| ---------------------------------------------------------------- | ----------: | -----------------------: |
| Launcher                                                         |   335.6 MiB |                217.3 MiB |
| First map                                                        |   459.0 MiB |                335.1 MiB |
| Peak over three visits                                           |   574.3 MiB |                650.0 MiB |
| After closing the third map and requesting JS garbage collection |   457.4 MiB |                560.0 MiB |

In a longer check across ten visits the combined working set peaked at 626.1 MiB and fell to 484.2 MiB after collection and five idle seconds, compared with 346.0 MiB on its launcher. Private commit peaked at 836.5 MiB and ended at 695.4 MiB. This run included two screenshots. It confirms buffer cleanup but does not establish a ceiling for very long sessions.

The Rust desktop host peaked at 29.8 MiB. WebView2 backing storage rose from 0.97 to 3.97 MiB on the first map and returned to 0.97 MiB after collection. WebView2 and graphics caches retain additional memory. Working sets summed across processes can count shared pages more than once. Values include debugging overhead. Private commit and working set measure different things.

### After optional local analysis

**Analyze local maps** took 44.1 seconds in the disposable profile with other development work running. The Untagged filter returned 31,683 with estimates enabled and 56,867 without estimates. This gives **7,002 community-tagged** and **25,184 locally estimated** revisions for 32,186 total (50.4% coverage, up from 19.6%). These counts measure tag availability. Classifier accuracy was outside the scope of this benchmark.

In a second three-visit series after compilation finished, the classified atlas was 1,400,146 bytes and took a median of 631 ms to prepare in Rust. Launcher-to-map times were 1,074, 950 and 960 ms. Median search took 255 ms, opening the inspector took 19 ms and the median pan p95 was 3.1 ms. The whole process tree rose from 346.1 MiB at the launcher to 468.9 MiB on the first map, peaked at 559.8 MiB and ended at 458.7 MiB after collection. Peak private commit was 659.7 MiB. A separate run during compilation took 2.44 seconds on first entry. These are small samples on a single Windows machine.

The muted WebView2 also played a real song from the inspector, continued after returning to Toolbox and stopped using the shared player.

To repeat the Rust measurements, prepare a disposable directory containing a `scratch-atlas` marker and a `folders` subdirectory with a copy of the folder registry. Run `cargo run --release --locked -p score-engine --example beatmap_atlas -- <scratch-directory> refresh`. Omit `refresh` to time only reads. Never target a live app profile. The [browser tests](../tests/beatmap-explorer.spec.ts) cover the Toolbox route using synthetic fixtures to avoid publishing private data.

## Isolated renderer measurements

The [earlier four-folder benchmark](beatmap-benchmark.md) counted 63,768 distinct revisions at 106,579 locations. Its 6.4 ms timing covered a page and count. Use 64,000 points as an approximate scale and 250,000 as a stress case.

Measured on Windows with headless Chromium 160.0.8195.19 at commit `783156a`. Each case used three fresh pages and synthetic data only. The experiment exercised the existing Score map geometry, spatial index and painter at 1218 × 668 CSS pixels and device scale 1. The reference retained an ID and a title landmark for each revision. The second case dropped both arrays after layout and before constructing the scene. Neither case includes a database or desktop host.

| Revisions | Overview       | JS heap delta | External backing delta | Layout | Index and selection | First draw | Cached pan draw p95 |
| --------: | -------------- | ------------: | ---------------------: | -----: | ------------------: | ---------: | ------------------: |
|    64,000 | IDs and titles |     14.13 MiB |               3.46 MiB | 145 ms |               17 ms |     108 ms |              3.3 ms |
|    64,000 | Geometry only  |      2.50 MiB |               3.46 MiB | 148 ms |               13 ms |     107 ms |              3.1 ms |
|   250,000 | IDs and titles |     49.09 MiB |               6.28 MiB | 285 ms |               31 ms |     298 ms |              3.2 ms |
|   250,000 | Geometry only  |      3.64 MiB |               6.28 MiB | 292 ms |               19 ms |     301 ms |              3.1 ms |

Medians across three runs per case. Forced garbage collection before and after initialization, then measured changes with Chromium's `Runtime.getHeapUsage`. The two coordinates, group, tone, matches and presence buffers total 16 bytes per point and are already reflected in backing storage. Timings exclude fixture creation. First draw includes a pixel readback. Cached pan measures the 95th percentile of 30 draws at 130% zoom with a pixel readback, after five warmups. The pan timer starts after frame construction and excludes spatial lookup, input handling and display latency. The overview canvas PNGs matched at each size.

These early experiments motivated the compact overview. Use the native results above for the implemented app.

## Further work

- The [Map of Reddit](https://github.com/anvaka/map-of-reddit) and its [small-node discussion](https://github.com/anvaka/map-of-reddit/issues/2) informed the exact search and list fallback. [Tag population stutter in lazer](https://github.com/ppy/osu/issues/37210) and the [follow-up fix](https://github.com/ppy/osu/pull/37228) informed keeping tag work off the launch path.
- Profile a visible high-DPI window on other platforms. Consider a filter for **No imported play** with an explicit score scope. Missing history cannot prove a map was never played.

## Native search and results

Open **Details** and choose **Play audio** or **Pause audio**. The Slint player checks the selected difficulty again before playing. Leaving the inspector or changing selection cancels a pending song. A song already playing continues across apps. **Previous** returns to the current queue entry after a one-off selection. If the file has moved, reconnect the folder and refresh the library.

Press `/` to select the search query. Editing or clearing it schedules a filter after 280 ms. Enter applies the search immediately when the library is ready. Source, mode, collection and gameplay tag remain separate filters. List view starts with 20 difficulties per page. Choose 10, 20, 30, 40 or 50 to return to the first page without losing the inspected difficulty. The selection and details use the same installed background when available.
