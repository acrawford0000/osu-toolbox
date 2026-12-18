# Score map design review

The user chose **A, the full map**, on December 18, 2026. Use its compact selected-play strip and show attempts on request. The previews use 61,206 fictional plays and the existing 1500 × 960 Explorer Dark shell.

## Goal

Open **Score map** immediately below **Retry list**. Find an individual play in a spatial view of the entire library. The [Map of Reddit](https://github.com/anvaka/map-of-reddit) reference uses labeled, irregular adjoining regions, outlying islands and zoom. Its [region label request](https://github.com/anvaka/map-of-reddit/issues/4) and [small-node report](https://github.com/anvaka/map-of-reddit/issues/2) support named neighborhoods and ways to reach an exact play by typing.

## Choices

- [A](A.png) and [close-up](Zoom.png) give the map the most space. The strip leaves room for an optional attempts table.
- B makes nearby plays and other attempts persistently visible at the cost of map width.
- C makes comparing retries easiest at the cost of map height.

## Shared workflow

Keep the shell, player, return navigation and theme. Start with search, then player and mode. Keep the view toggle immediately before Back to scores. Start at all players and modes independently of Explore presets, paging and best-per-map filters. Keep the gameplay tag analysis, provenance and filter controls. Preserve the selected play ID and camera when inspecting a score or navigating back.

The current graph counts distinct map revisions and limits the number of neighbors. The proposed map counts canonical plays. Represent every actual retry, including missing-map, untagged, converted, no-PP and unrated scores. Count linked stable and lazer copies once. Assign one location to each play even when several tags apply. Neighboring plays share mode and gameplay traits. Keep secondary tags searchable. Converted plays cannot inherit native tags from a different mode.

## Implementation checks

Use the existing score worker and lookup by play ID, compact numeric buffers and a shared point renderer with spatial hit testing. Avoid all-pairs comparisons and per-score DOM or artwork. Provide keyboard navigation, search, a synchronized list and a way to fit all plays. Verify the exact set of IDs, dense retries, label placement, camera restoration, narrow layouts, themes and both hosts. Measure frame times and memory on a real-sized library. The static designs do not establish runtime performance.

## Implementation and verification

The worker partitions a fixed coastline by game mode and first available tag, with area proportional to play count. The first tag uses the ordering already supplied by the gameplay tag index. A Hilbert traversal keeps plays of a revision near one another. The layout uses no random sample, synthetic plays or persisted coordinates. Colors separate districts. They do not imply a numeric skill rating, and distance does not measure exact similarity between two scores.

Filtering and highlighting operate on indices into the same dataset. A spatial grid handles hit testing and view culling. The full map reuses a rasterized overview for panning. Close zoom draws the visible points, highlights matching attempts and adds song titles. The list and map share the selected play. See the [user guide](../score-explorer.md#score-map).

To reproduce the larger review on Windows, run `pnpm build` and then the following from the workspace root.

```powershell
$env:SCORE_MAP_CAPTURE = '../Score-map-actual'
pnpm exec playwright test tests/score-map.spec.ts --workers 1
Remove-Item Env:SCORE_MAP_CAPTURE
```

On the development machine the 61,206-play fictional fixture opened in about 0.4–1.1 seconds across Toolbox and standalone preview runs. The stopwatch covers the sidebar click through seeing the canvas and selected play. The median frame interval during scripted panning was 16.7 ms. A page heap snapshot after opening ranged from 17 to 24 MiB. This snapshot excludes worker memory, native allocations, canvas surfaces and GPU memory. These diagnostics are machine-dependent. The tests also exercise keyboard and pointer selection, region jumps, linked copies, a conversion, a missing map, secondary tags, estimate changes while zoomed, paging and restoring the camera. A separate hidden Windows WebView2 smoke test used the built-in fictional score library.
