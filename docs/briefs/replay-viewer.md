# Replay Viewer working brief

**Stage** Verification · **Owner** Main agent

**Next action** Keep replay judgement and score logic reusable. Check stable spinner and drum bonuses, mania hold breaks and fractional lazer inputs against independent client event logs.

## User goal and scope

Compare the shared [replay renderer](../../crates/replay-renderer/README.md) with the shipping WebView path using the [isolated Tauri probes](../../tooling/native-grid/README.md). Keep native, WebGPU, WebGL2 and CPU measurements separate.

Use Rust for stable and lazer gameplay across standard, taiko, catch and mania. Keep both desktop hosts in sync and support [Score Downloader](score-downloader.md) entry.

## Decisions

- Tauri GPU bindings attach sparse object judgements to each attempt. Catch receives the converted drop stream and plate contacts once. The existing viewer compositor shares skin effects and grades with Canvas. Native chart-only callers retain their independent rendering paths.
- The viewer projects standard stacks, flips, circle size and approach timing once per binding. It also supplies taiko velocity and mania lane order, then samples mania speed from the current clock. The shared GPU batch draws complete slider-ball sequences in object order. Special blend layers, animated follow rings and oversized sequences use the existing viewer compositor, which also handles spinner art and cursor expansion. Preserve the original chart, replay frames, audio clock and independent Canvas fallback.
- Check the same timestamps with the packaged viewer using the [Windows parity probe](../../tooling/native-grid/README.md). Include paused Hidden inspection, mania lighting and numbered fallback keys, taiko target geometry, catch rotation, late standard hits and device recovery. The 60-frame Mayday animation uses 31 unique images. Verify that the probe reports all frames batched. Test Stepmania 4K with an asymmetric lighting sprite, both diamond judgements and a held key. Worker ImageBitmap uploads ignore WebGL unpack flipping, so the shared sprite shader flips rows in the active texture area for every source. Arbitrary skins and overlap order for composited effects still need per-skin verification.

- **Reuse** Keep osu-replay decoding and geometry, stable/lazer adapters, score-bridge playback, shared clock and existing viewer controls. Review official upstream rules separately by mode. No C# runtime.
- **Evidence** Review estimates in modules/replay-viewer/src/review.ts are insufficient for parity. Label emulation and distinguish recorded, calculated and unavailable HUD values.

## Current work

- **Judgement boundaries** — Fourteen frozen synthetic inputs covered mania cutoffs, regrips, releases and reversing sliders. Expected event grades matched 9/14 before changes, 13/14 after the mania fix and 14/14 after checking overdue slider checkpoints as a group. The eight two-note client and ruleset checks also passed. Keep these cases separate from the real recording score target. Recheck ambiguous fractional inputs and dense ScoreV2 holds with independent client traces.

- **HUD accuracy and rank** — Current accuracy and rank use client and ruleset judgements, including lazer slider ticks, repeats, tails and Classic tick weights. Imported minimum and maximum counters use a cached chart denominator. A synthetic recording with one 100 on a two-circle chart showed 33.33% current, 16.67% minimum and 66.67% maximum after its last frame. The browser check also covers reverse seek, completion and a failed status lookup label. No network lookup was made.

- **HUD timing and text** — Use the latest object end for progress widgets, including an earlier hold that outlasts the final tap. In a synthetic four-ruleset check the default counters and two playback info lines needed 23 width measurements on first draw, zero on an unchanged redraw and 15 after changing the counters. The focused browser fixture checks identical pixels on repeat. These are Canvas operation counts, with no inference about desktop frame rates or GPU utilization.

- **Detached results** — The main and detached event inspectors share final-result labels. Preserve explicit recorded zero PP and failed plays, mark missing PP and keep estimates separate. The owner sends formatted summaries without replay frames or score curves. Synthetic coverage compares both inspectors and checks missing, invalid and zero recorded PP.
- **Solo seek rail in Toolbox** — Use the recorded rate and native ruleset for bounded rosu-pp section peaks. Preserve event markers, seeking and the optional waveform. Density is the fallback for unsupported charts and remains the default for comparisons and detached timelines. The expand arrow owns only the native fullscreen transition it requested. The optional fullscreen rail defaults off, persists independently of collapse state and stays out of comparison and grid controls. Check browser behavior with synthetic recordings and the native boundary with a mock. Real multi-monitor, maximized and restored window bounds still need desktop verification.

- **Linked windows and playback in Slint** — Compare the same installed difficulty in A–B or A–D. Keep playback running across Viewer, Linked windows and All inputs. Preserve other slots when changing layout. The hitsounds level remains session-wide. Verify with the viewer-ui comparison script and the native viewer-pages scenarios.
- **Installed library in Slint** — Dalton chose the released Tauri layout for both contexts. Reuse the shared folder registry, exact-revision score engine reads and renderer skin loaders. Replays, Beatmaps and Skins must work without manual file export. Validate source revocation, partial or unavailable media, stale searches, keyboard recovery, Auto playback and replacing a linked track without disturbing other tracks. Native modded and converted replay playback remains a separate gap.

- **Replay search performance** — A separate metadata queue batches 16 visible revisions, revalidates 128 recent previews and ignores late replies. The native search index is scoped to one observed history version. Verify cross-host results, removal, refresh and repeated literal queries with the [card benchmark](../card-benchmark.md) and replay search tests.

- **Done** Native Rust score and health curves, map conversion for taiko and mania, sampled PP and optional ranked status. The viewer projects frame input to judgements. Timing, combo, health and failure are not a full port of either client.
- **Evidence** Against 551040b6, exact scores rose from 381 to 655 across 856 supported native recordings. Exact grade totals rose from 710 to 744 and peak combo rose from 646 to 804. Three previously exact lazer catch scores regressed. Another three failed decoding and five lacked simulation support. The latest stable slider changes recovered eleven scores and lost one in the fixed group. A local instrumented danser build matched 79/96 stable standard and 36/97 lazer standard scores alongside 79/96 and 58/97 in Toolbox. Independently check recorded totals, since two engines can agree and both be wrong. In the traces, 154 of 201 differences exceed a recorded total during simulation. The other 47 are only apparent at the end. Health was within one percentage point at 22,543 of 25,481 comparable samples across 507 recordings. Health samples are comparison data only. Use synthetic regression tests in the repository. Keep the official game clients external.
- **Open** Verify more mods, spinner and catch timing, simultaneous judgement order, health drain and failure, and profile ten-way comparisons.
- **Related** [Score updates](../score-explorer.md#update-saved-scores) already run on startup and return. Verify [catalog changes without new scores](../../TODO.md#automatic-library-updates) and check loose replay header reuse separately.

## Comparison controls

The Tauri [analysis cursor](../replay-viewer.md#reviewing-and-comparing) uses the existing solo options and Compare grid. The window receives only the extra frame arrays on selection or replacement, with per-attempt timing and colors on setup changes. The synthetic five-player check in `tests/replay-session.spec.ts` covers matching Hard Rock geometry, equal colors, backward seeking, removal, Home and four-game exclusion. Chromium evidence is from the Toolbox Vite route. Packaged Beam, physical refresh and native Slint remain separate checks.

**[Tauri search](../search.md)** Replay search shares PlayedFilters with Score Explorer and Replay Manager. SkinPicker keeps search text and game client together for all slots in a comparison window. Each slot owns its chosen skin. Detached windows have separate search state.

Auto only uses ComparisonFields and the shared catalog's base difficulty index. Recording filters still use played values. The unified Toolbox browser fixtures cover the query switch, missing values, paging, exact-recording return focus and four-mode discovery. The native catalog fixture covers partial indexing and ordered results without scores. Large-library latency and packaged picker behavior remain unverified.

The [Fun mods condition](../search.md#mod-filters) uses each recording's ruleset. Native fixtures cover the first match beyond the candidate limit and an export with missing, unique and ambiguous score evidence. Any active mod constraint limits the picker to recordings. Keep activation of the group separate from the individual mod boxes.

Keep the approved inspector and linked-window layouts. The comparison roster covers ten tracks including grid owners. Floating inputs use the whole app window at Dalton’s request. Verify via the synthetic session and viewer browser specs in both hosts. Check linked pairs, local timeline offsets, the independent Studio settings and the experimental standard overlay. Four-mode discovery requires verified audio alignment and uses Auto for missing recordings. Shared Standard and Catch fields request only the additional installed cursor or catcher assets. Full skins are restored for split views. Preferences migrate in place and Studio playback settings stay separate. Native desktop performance with ten independent recordings remains unverified. Screenshot review precedes any release decision.

## Dense standard Auto playback

The old 512-object window could contain only expired notes. Check overlapping heads and approach circles in back-to-front order, including individual alpha and simultaneous presses. The four-second input display keeps standard Auto transitions beyond 4,000 frames and uses a canvas for dense lanes. Compare continuous playfield updates with the same skin, input history and renderer. Include a full-object control when the baseline drops notes. Synthetic checks live in the renderer and both-host viewer specs. Native WebView2 timings remain unverified.

## Dense slider rendering

Mayday [2B] at 226959 ms exposed repeated eviction of cloned slider bodies across grid tiles. Short paths use exact geometry and visual variants for layer reuse. Separate grid tiles use bounded worker queues, one shared clock and transferable frames. At 230662 ms and 239950 ms, check both the layer count and pixel budget. Keep the visible set across frames within the 128-layer and 20-million-pixel burst limits. Preload at most one upcoming track or ball tint per warm draw without displaying it early. Include a continuous lead-in from 210000 ms with an animated combo-tinted slider ball. Check per-canvas gaps across the group transition as well as warm draws at each timestamp. Synchronous fallback tiles share a frame. Verify with the renderer, GPU and session specs in both hosts. For performance comparisons count completed draws, include cold startup separately and record the skin, graphics backend, dimensions and per-tile mix. In a 144 Hz WebView2 check with four different imported skins, one 1122 × 631 replay and four linked 960 × 540 tiles, the grid averaged 143.7 updates/s per tile over two 30-second runs. The longest interval was 49.7 ms in the lead-in. Include the short sliders at 211000–214000 ms in regression checks. Measure the linked windows in one Toolbox instance. Use `pnpm benchmark grid --webview2 --csv` with a current Windows executable for repeatable checks. Keep one session and storage partition in production. Isolated WebView2 profiles improved synthetic throughput with a test clock relay, but require a complete transport for setup, skin updates, controls, preferences and lifecycle before they can replace BroadcastChannel. Reject late frames after a seek or pause while allowing a slow tile to catch up during continuous playback. Physical 240 and 360 Hz presentation remains unverified.

In Chromium, size changes to the WebGL scratch canvas stalled overlapping slider transitions. Reuse a 576-pixel square surface for eligible speculative bodies and place their original pixels with transparent gutters in 1152-pixel square pages. Charge each page once across its track keys. Keep order, opacity, animation and fallback behavior unchanged across seeks and graphics resets. Copy reusable tints once to Canvas 2D. Avoid interpreting timer-driven 240 or 360 callbacks/s as display presentation. Check for renderer waits on the GPU queue even when individual workers finish drawing quickly.

## Live replay counters

Dense mania regression coverage now checks complete simultaneous chords at 1,366 and 4,097 instants. The Tauri viewer shares a checked ranked status only across the same revision in the active roster. The inspector and its detached window show the result. Recheck the native API with authorized data separately.

Display PP and UR at each attempt's current time in the HUD and inspectors. Keep full replay UR and recorded totals labelled separately. Recheck backward seeking, simultaneous notes, nested grades, playback rate and cancelled comparison loads. Resolve the same verified beatmap for playback and PP, including Score Downloader plays.

## Acceptance and verification

- [ ] Compare timing, judgements, combo, score, HP and failures for eight client and ruleset combinations including rate changes, seeking and linked windows.
- [ ] Verify HUD, input and playback on desktop in both hosts. Use synthetic fixtures in repo, no live game writes. Record any missing reference evidence.

## Shared Toolbox copies

The approved incremental collection filter uses the [shared picker](../../packages/ui/src/components/CollectionPicker.svelte) and existing version database. Filter by immutable ID and version, preserve all ordered entries when appending and require a deliberate retry on conflict. See the [app guide](../replay-viewer.md) and both-host cases in [Playwright](../../tests/replay-viewer.spec.ts). Integration should run the native collection_copies and beatmap_atlas tests with the exchange workstream's create-from-hashes API.

## Slint migration

User approved the released Toolbox layout for Toolbox and standalone and waived the A/B/C pause. Preserve newer behavior, accessibility and offline use. The replay-viewer workstream owns the module. Parent owns the host, verification and sign-off.

- Reuse osu-replay, media, Studio and the shared native controls.
- Validate ordered recordings, Auto, skins and linked clocks. Check cancellation, restart and failure recovery.
- [Workflow evidence](../slint-workflows.md) and [integration status, revisions and reviews](../slint-port.md). Native parity is pending.

### Native comparison workflow

Use private, hash-checked inputs and new output directories outside version control. Run the Tauri frontend with local command fixtures via `node tooling/viewer-ui.mjs <manifest> <media> <replay-probe> <reference-dir>` after building the frontend. Run the Slint desktop build with `pwsh -File tooling/viewer-ui.ps1 -Manifest <manifest> -Media <media> -Binary <toolbox-slint> -Output <native-dir>`. Optional `-Modes <cases>` adds the Taiko options check. Then use `node tooling/viewer-ui-report.mjs <reference-dir> <native-dir> <comparison.html>`. The report embeds the private screenshots. Keep it local.

The report includes playback, options, Linked windows and Search replays. For a combined check, add `-Probe <replay-probe> -Workflows` to the PowerShell command. The script produces `comparison.html` under the requested output directory, rejects repeated captures and checks for a loaded result, cover when supplied and base stats. Both search captures use the supplied recording. The native trace registers a temporary copy of the specified files and waits for actual library results. Use `--gpu` on the navigation script to require WGPU. The click checks cover the options dialog, Mute, Master and Close. Run `python tooling/slint-navigation.py <binary> viewer toolbox-viewer` to test populated search results and the actual rail in disposable profiles. The session screen uses the active recording and up to three secondary tracks in the existing four-view grid. The file roster remains separate. **Remove B–D and keep A** returns to a single play without resetting the clock. When all slots are occupied, use **Replace** on the destination track. Independent detached windows, split overlays and per-window audio mixing remain outside this implementation.

Both hosts use the same three Mayday recordings and decoded skins at 212 seconds, in light and dark layouts. This comparison covers display and layout, excluding audio playback, archive import and frame pacing. The native workflow separately exercises installed library playback, loop reset and reversible Auto.

### Compiled evidence

- Run hosts15, ff44def, Toolbox and standalone, WGPU and software. The callback checks passed with temporary data. Density width, midpoint seek, mute and paused resize from 1122 × 631 to 561 × 316 and back to 1122 wide.
- Next release comparison against v0.10.1, a1b3b61. Compare two synthetic attempts with an offset. Seek and verify both event positions, then replace A and check comparison clears.
- The official EXE ran in preview-only mode in release-grid4. Sizes matched on all 12 trials. Counts describe canvas updates only. Native 571f965 adds bookmarks and f992b7f updates fullscreen and floating input panels. Recheck the loaded 212000 ms frame and the exact three-recording plus Auto order.

### Native skin verification

The shared renderer uses a common list of positioned sprites for Vulkan, DX12 and software. Use the chart mode when installing a skin to avoid allocating texture space for unrelated artwork. Changing modes requires a new selection. Nonstandard skin validation covers real recorded input and does not imply judgment parity.

The private mode manifest has a cases array. Each row needs a unique id, chart time in milliseconds as time, and chart, replay and skin objects containing path and sha256. The chart and replay also carry the same numeric mode. Use a local dictionary of image files and skin.ini encoded as base64. Keep all fixture inputs and manifests outside Git.

```powershell
pwsh -File tooling/slint-mode-skins.ps1 -Manifest ../mode-skins26.json -Output ../mode-check
pwsh -File tooling/slint-viewer.ps1 -Manifest ../fixtures.json -Backend vulkan -Pump -GridOnly -MatchSurfaces -Trials 1 -EndMs 240271 -Output ../grid-vk
pwsh -File tooling/slint-viewer.ps1 -Manifest ../fixtures.json -Backend dx12 -Pump -GridOnly -MatchSurfaces -Trials 1 -EndMs 240271 -Output ../grid-dx
```

At b3c7ac7 the 69 renderer tests passed, including native GPU readback. Private 960 × 540 comparisons of taiko, catch, 5K and 7K drew 23, 15, 32 and 39 sprite instances respectively. The same unskinned inputs drew zero sprites. Independent review flagged taiko strike orientation. Revision 80e64bc mirrors the appropriate strikes, moving catcher and upside-down mania sprites. Remaining comparisons include taiko legacy offsets, judgment flashes, animated overlays, catcher movement and hold clipping in both hosts. Do not infer parity with released WebView2 from agreement between native paths.

### Desktop pacing and regression task

During GPU playback, press F8 in either window or choose **Viewer options → Display → Unlimited FPS**. This saved preference defaults to off. It enables continuous replay frame production with refresh-paced presentation. Use **Show render FPS** to distinguish GPU sets from Slint AfterRendering callbacks. Use **Uncap FPS** (Shift+F8) separately to request Immediate, Mailbox or FIFO fallback for presentation. This one resets on exit. Software rendering keeps its normal pacing.

The pinned desktop renderer in third-party/i-slint-renderer-femtovg exposes the presentation choice and preserves it across resizes. It leaves the shared playfield crate independent of Slint. Live textures use square clips so cached rounded layers cannot hide updated frames. At 524a495, all 71 renderer tests passed. The four local nonstandard mode fixtures each matched the software playfield to within a mean absolute RGB difference of 0.31 per channel on Vulkan, including default and installed skins.

Use an idle Windows desktop and keep the fixture manifests private. The quick task packages once in the shared Cargo target and runs the Mayday ending at 236000–240271 ms on matched surfaces with VSync and uncapped. Extra trials alternate order. Supply the path to a previous executable with -Binary to skip compilation. Output defaults to a new ignored folder under .toolbox-work.

```powershell
pnpm replay:check -Manifest ../fixtures.json -Trials 2
pnpm replay:check -Manifest ../fixtures.json -Binary target/release/toolbox-slint.exe -Backend dx12
pnpm replay:check -Manifest ../fixtures.json -Full -Media ../media-fixtures.json -ModeSkins ../mode-skins26.json -PngjsPath ../node_modules/pngjs
```

-Full adds solo and linked Mayday and Serious Auto. -Media adds muted playback and four seeks. -ModeSkins independently compares Vulkan with software on both windows, even when the pacing test uses DX12. Supply pngjs if Node cannot resolve it. A full-frame mean absolute RGBA difference above 1 on the 0–255 scale fails this fixture check. Inspect the side-by-side and difference images for smaller local defects.

Check results.csv for callback rates, tails and gaps above one and two 144 Hz periods. A callback just above budget does not prove a physical refresh was missed. Check run.json and the raw CSV and logs for binary identity, skew, audio and startup. Grid callbacks cover all four synchronized tiles together. An unavailable fast presentation mode fails the uncapped check.

### Live diagnostics and HUD follow-up

F9 toggles the performance overlay from the main Replay Viewer or linked playback window. In the main window, customize it in Settings. The profiler summarizes window render intervals, including p95, p99 and intervals over 50 ms. These gaps can include idle time. The linked overlay separately counts replay grid render callbacks, one per four-tile draw. F8 toggles the replay producer independently. The live diagnostics capture mode uses a readback, so exclude it from timing runs.

The host now loads legacy scorebar background, fill and markers once per skin change. Recorded life is sampled with each slot’s offset. A missing fill uses a procedural health track. The native HUD also shows timing decorations, per-slot badges and computed scores for supported standard no-mod lazer replays. An unavailable PP estimate stays blank or marked unavailable. Full serialized lazer HUD layouts, animated scorebar frames, mod coverage and exact released control styling remain open.

Release-candidate f5100f2 passed 38 host checks, 12 mode runs, 74 renderer tests, and all 20 real-skin and control comparisons in the selected local set. These comparisons establish GPU and software agreement. A separate comparison to Tauri v0.10.1 at 212000, 226959, 230662 and 239950 ms still shows differences in the HUD and grid labels. The performance task and synthetic offline trace checks are in tooling/replay-check.ps1 and tooling/replay-check.test.ps1.

### Linked HUD and multi-view renderer checks

The linked card now uses the release's 288 × 70 geometry, 32 px keys and a separate ruleset label. The meter anchors its UR value on the left. Add `-SnapshotWindowed` to a `tooling/slint-viewer.ps1 -SnapshotSeek` run for the normal 1120 × 700 linked window. Compare this with the default 1920 × 1080 capture. Preserve real player names, check truncation and confirm the corner cards clear the meter.

Run `pnpm slint probe` and then `pnpm replay:tiles <private-manifest.json> <fresh-output-folder> --trials 3`. A private manifest has taiko, catch and mania objects, each with chart and replay paths, begin and end in chart milliseconds, numeric legacy mods and a skins array of snapshot paths. Use eight identical paths for taiko, eight distinct snapshots for catch and four distinct snapshots for mania. The runner measures both halves of the catch roster separately and all eight together. It checks rates, timestamps and per-pass totals, records input hashes, reverses trial order and saves CSV and adapter logs. Keep all library paths and user files outside Git.

The Vulkan probe renders one recording on a shared chart clock into four or eight separate 960 × 540 textures with one submission per batch. It recognizes NM, taiko DT and catch NF+RX for these tests. DT scales the sampling clock. This is a playfield workload without mod-specific scoring, audio or presentation. The renderer supports more targets than the current four-tile UI. Timestamps span GPU passes. The wall interval includes the last work-done callback dispatch and can vary with scheduling. The three-trial local audit covered 38,880 samples and found no GPU pass batch above 0.189 ms. Do not extrapolate this to displayed FPS.

The Slint host and experimental Tauri native and WASM probes use checkout-relative paths. Compare the renderer tree and local edits before attributing a fix to both hosts. Require the same source revision, clean renderer diff, tested backend and matching inputs for cross-host timing. A shared Cargo target only reuses build artifacts. The released Tauri WebGL2 and Canvas code has a separate implementation.

## Tauri Unlimited FPS

The opt-in worker loop samples independent playfields against the transport.
Bound WebGPU work to three frames for one field or one set for multiple
fields. Keep only the latest completed set for the rAF presenter. Reject stale seek, pause and resize results. The overlay distinguishes
worker completion, display callbacks and aggregate draws. Check both hosts
with the Unlimited FPS and four-mode grid scenarios, then run Mayday in
WebView2 using matched backing sizes, recordings, skins and WASM bindings.
The WebGPU fence covers playfield work. HUD scanout is outside this metric.

## Shared renderer integration

Keep the native two-window Vulkan experiment separate from the default Tauri WebView
build. The latter draws the Rust playfield through WASM on the viewer canvas
and linked workers. See [build and verification](../../tooling/native-grid/README.md).
Continue to compare composed frames, check memory at eight tiles
and confirm modded replay behavior, loss recovery and resize costs on each host.

### Tauri WebGPU frame pacing

The WASM player now draws into the acquired surface. WebGPU caches the closest
slider segment per pixel and WebGL 2 uses the original segment loop. Compare
both with the [Mayday probes](../../tooling/native-grid/README.md#mayday-playback-and-frame-pacing).
At 2a82e37 plus the renderer edits, two local RTX 3070 trials on WebView2
159 reduced mean GPU pass time for five views from 1.26 to 0.56 ms. The probe
includes compute and composite work and excludes presentation, HUD and audio.
At 960 × 455, refresh-synced throughput varied between runs. A matched-clock
comparison measured 141.9 vs 142.3 updates/s per tile, with identical paused
captures at all four positions. Earlier runs were slower after the change.
In a 960 × 540 Unlimited experiment, overlapping WebGPU samples improved
main completions from 187 to 341/s and synchronized sets from 134 to 153/s.
Median age of a completed set rose from 7.1 to 13.1 ms with two sets in flight.
The shorter grid also lost throughput, so keep one set in flight. The final
worker transfers each WebGPU field before HUD composition to avoid Chromium’s
canvas-source snapshot. In the 540-pixel run this configuration completed
581 main frames/s and 156 sets/s with 6.4 ms median set age. Use `--solo`
to isolate the main playfield. Solo reached 1410 completions/s and 1331 distinct
chart times/s, with p99 gaps of 3.7 ms and a 19.4 ms outlier. The 455-pixel
grid still had a 40.7 ms stall. A completion is distinct from a visible canvas
update or physical scanout.

### Unlimited interval comparison

Two alternating Mayday comparisons on WebView2 kept the three-draw solo
pipeline and one synchronized grid set. Suppressing equal timestamps in
flight reduced distinct solo samples from 1142 to 775/s and from 1306 to
1210/s. Both 960 × 455 grid comparisons also favored the control for
throughput. Removed the guard. All 24 paired paused captures and 80 live
bitmap checks matched. The benchmark reports milliseconds per completion
and distinct timestamp plus animation callbacks inside the longest gap.
During the control's worst 69 ms grid gap eight callbacks ran. Trace worker
dispatch, transfer and queue acknowledgement together before changing the
synchronization boundary.

### Linked worker and presentation probe

Keep the four parallel workers. A benchmark-only single-worker probe reused
one device with four submissions and one combined bitmap. Across alternating
Mayday trials, median paired distinct grid throughput changed by −6.9% at
455 and −12.4% at 540. Main throughput improved while grid sample age and
long canvas gaps regressed. No shared Rust changes in this experiment.
At 455 the slowest tile in 899 late sets spent a median 10.4 ms between
bitmap creation and queue acknowledgement. This is wall time including
scheduling. PresentMon identified both swap chains using separate pulses,
but reported zero PresentId values. Match timelines by window and time only.
Keep present traces separate from timed trials. The grid benchmark also
reports canvas p99 and the fraction of complete intervals over 10 ms.

### Linked main queue contention

Temporarily suspending main rendering while keeping the window and clock
active raised diagnostic grid throughput from 129 to 243 sets/s at 455 and
144 to 258 at 540. Do not ship suppression. With both windows drawing, a
two-frame main queue improved grid throughput in 30 of 32 matched trials
but reduced main throughput in 27 and increased main completion p99 in all
four pooled comparisons. Display-paced refill lost main canvas updates.
Keep three outstanding solo/main frames and one parallel grid set. Both
the experiment and its scheduling hook were removed. No shared Rust edits.

### Native play search and details

The installed picker shares SearchField and PlayFilters. Its verified-page predicate runs after calculator selection and before the page fills. The continuation offset counts candidates, while the visible count only includes matches. Run `tooling/slint-library-check.ps1 -Artwork` for the synthetic comparison matrix.

### Beam playback

Tauri uses a shared WebGPU worker for compatible standard playfields in
both paced and Unlimited FPS playback. Each window requests one set at a
time in paced playback. Unlimited FPS allows two outstanding sets and
presents the newest completed bitmap on the next refresh. A packed grid
shares one ordered instance upload and four clipped texture regions.
Keep the single-view pipeline for other modes and for recovery on device
loss. Test both windows, backwards seeks, HUD composition and recovery
with the procedures in the native grid guide.

### Beam measurements

The experimental release built from the renderer at 7209f13 ran in Toolbox
WebView2 159 on an RTX 3070. Both test arms used the same executable,
four different skins, background art, HUDs, three recordings and Auto.
Use `pnpm replay:beam` with `-Order ABBA -Depth 2 -Layers -MainLayer -Artwork
-Live -ProfileGpu -Solo` and the private manifests, new output directory
and shared timing lock described in the native grid guide. This compares
the complete configuration including the separate main layers. It does
not isolate the cost of any single optimization.

Across 24 short windows per arm at 960 × 540, median distinct four-tile
sets per second increased from 188.5 to 522.6. Median canvas age fell
from 8.25 to 4.65 ms. The p99 completion gap fell from 8.25 to 4.1 ms,
but the worst increased from 16.8 to 23.1 ms. At 960 × 455, distinct sets
rose from 177.7 to 491.1 and median canvas age fell from 9.2 to 5.1 ms.
The 455 main-to-grid chart skew p95 increased from 6.2–6.6 to 8.5–8.9 ms.
Both configurations still drew about 143 canvas sets/s on this display.

A 30.6-second pass near 210000 ms at 540 produced 466.9 distinct sets/s
versus 186.9 with independent workers. The Beam main view reached 916.1
distinct times/s alongside the grid. Separately, the first skin alone
reached 1187.5 distinct times/s with 922 in the slowest rolling second
and a 17 ms completion gap. Recheck under system load. Exploratory runs
during compilation saw gaps above 300 ms.

Six held chart times at each height verified both active paths. The 540
grid stayed within two premultiplied channel levels. The lower-left 455
input label M1 had a recurring 63-pixel raster difference. Both arms had
minor changes on the return seek. Both windows recovered to independent
WebGPU workers after forced device loss. Recheck long gaps, HUD rasterization and
cross-window pacing when testing other hardware.

### Beam and linked monitor follow-up

The renderer uses the viewer projection and skin feedback from
9ceeb8c. Unlimited FPS on supported standard grids sends one synchronized
submission through WebGPU. Two outstanding sets bound queue age. Both main
and grid compose the destination-dependent feedback and HUD over the field
before transferring a complete bitmap. Visible draws stay on rAF. The optional
deferred overlay trial counts only playfields until the visible commit.
Report these boundaries separately and exclude diagnostic readbacks from timings.

Slint reuses the shared F9 overlay on the linked window. Sample the two
windows separately, share one process sampler and leave recordings on the
main window. The Windows renderer preference applies on restart to both.
Exercise the persisted preference and the actual backend, F9, live pop-out
captures and the native hardware tests before handing off. The native GPU
experiment reuses the dense slider cache on devices with sufficient storage
bindings. Cache fills precede any frame that may use their indices.

The WebView2 feedback task captures real graded events, additive mania
lighting and a return seek. The taiko note reaction uses the recorded
judgement time and the lane height. Keep captures and manifests local.

Native five-view tests now distinguish each window's AfterRendering rate
from full five-playfield GPU completions. The optional `--gpu-stream` producer
reuses the five skin atlases and a fixed pool of four target sets. Two
submissions can be in flight. The two window callbacks own the displayed
slot until both draws are submitted. Reject stale clocks after seeks and
settings changes. Keep the ordinary render path for bootstrap and fallback.
The HUD and chrome update on presentation. Recheck both backends and default
FIFO alongside uncapped windows. Compare input handling and sampled ages.

Native NoMod feedback is visual only. Reconstruct events off the UI thread
per recording, select the corresponding timeline on all five views and keep
the browser's own judgement feed authoritative on WebView2. Check procedural
taiko opacity, Stepmania additive lighting and the two 300 variants on actual
inputs. Use the same frames as the WebView2 captures via the optional feedback
directory on the existing Slint mode capture task.

The paired standard captures exposed a missing native Bloo 100. Select
the recorded standard grade with the shared review (classic slider tail or
modern head) and draw it above approaches and below the cursor. Check skin
animation, incomplete uploads, grade fallback and the zero-to-500 ms
lifetime. The standard native task now accepts the web feedback directory.

For the Slint background producer, serialize surface reconfiguration with
the full sequence of worker submissions, including slider cache fills.
Hold no surface guard while waiting for completion. Repeat cold starts
with both --gpu-stream and --uncapped on DX12 and Vulkan. Verify both
windows reach Immediate or Mailbox and recheck FIFO.

Use the same recorded sample, skin and offset when comparing the native
HUD with Canvas and WebGPU. The Stepmania checks cover the combo stars,
accuracy, 300 versus MAX, holds, lighting and the timing meter. Black
lighting texels contribute zero coverage. Check taiko at a strong paired
hit and after a backward seek with Flying notes enabled and disabled.
Standard NM uses the shared health calibration and judgement history.

Use the procedures in tooling/native-grid/README.md to separate completed
replay sets, linked-window callbacks and actual scanout. Preserve the
default paced path and the regular Slint HUD fallback. Check visible
player cards and F9 in both windows separately from timed trials.

For native catch and mania, install the full decoded NM input through
`set_replay_input`. Keep the recorded clock for playback, using the
decoder's sub-millisecond estimates only at judgement boundaries.
Use the same plate contacts for catch disappearance, catcher state and
live results. The mode fixture runner's `-CheckHud` option checks both
sides of judgement boundaries against the Canvas prefixes, including 7K
holds and catch direction changes. Recheck the strip and three counters
in both native windows when changing Viewer options or HUD visibility.

## Taiko tempo and layout reuse experiment

Keep timing and scroll separate. The Rust taiko timeline indexes heads,
overlapping rolls, Auto circles and measure sections once per chart. The
web adapter passes each recording's combo and preserves tempo anchors
under constant scroll. Cover 49/50 and 149/150 combo, an approaching tempo
change, dense inherited points, a fractional beat and a backward seek.
For a visible check, use two different face colors, 150 prior successful
hits, 500 ms beats from zero and 200 ms beats from 16350. At 16251 ms
the 16300 and 16400 heads should show frame zero and frame one respectively.

The standard distance shader can merge collinear runs in projected space.
Preserve corners, reversals and the raw path for timing. Check skinned
slider crossings in both the linked main and four-view grid. The DX12
Mayday grid and main captures at 228500 ms matched the v0.12.0 images
byte for byte on the test machine. One matching seek does not prove
equivalence across the chart.

Use `-CheckHudLayout` with the live GPU HUD and linked grid before timing.
It requires actual layout reuse and compares against fresh geometry in
all five views. Keep this flag out of performance runs. For queue depth
comparisons, run `-Stream -StreamDepth 1` and `-Stream -StreamDepth 2`
on the same executable. On WebView2 use `--current --unlimited` with
`--beam=1` or `--beam=2`. Compare the age of committed frames, callback
gaps and linked skew separately from completed sets per second.

For imported HUDs, keep prepared text in `skin-labels.ts`. The owner is
the recording and the drawable. Reuse line measurements, but draw glyphs
at their original position in the skin's order. A template can reference
`{BPM}` even if its selected attribute is the title. Preserve late status
and star updates, speed ramps and backward seeks. `playback-hud.spec.ts`
checks these boundaries, compressed text and split header reuse. With
eight text elements across four Taiko panels the repeated frame needed
zero measurements, then four at a BPM change. A separate surface per
label was slower in a software Canvas trial and was discarded. Native
custom layout support is narrower. The legacy artwork-only mode fixture
does not exercise imported player or map text.

### Mayday frame preparation and compositing

On the tempo test branch each chart shares cumulative lengths for
standard slider motion. Use the original path for ball direction,
reversals and Auto. Clip each projected draw cell to its padded segment
bounds, retaining a 32-pixel aligned origin for compute jobs. The shader
can skip the segment loop for a straight tile or a closest-segment hit.
Run the ignored GPU tests after changes. The cropped cache test abandons
a cold encoder, retries and compares with uncropped, unindexed geometry.

In Slint, prepare the five GPU HUD ranges before encoding. Upload the
pooled buffer once and draw each range at the end of that playfield's
pass in both the worker and the synchronous path. Keep the Slint widget
fallback and the worker's independent resources. A stalled playback
producer must leave both window callbacks running.

On the RTX 3070, two alternating headless Vulkan Mayday pairs measured
3,285–3,435 sets/s against 2,719–2,731 before. The last eight seconds
cost 203–221 µs median CPU encoding and 342 µs GPU time for five fields.
This probe excludes presentation and HUD. Separately, ten DX12 captures
after reverse seeks differed by at most one channel level. All 18 native
Mania and Taiko images matched the earlier branch. These controls measure
changes against the prior renderer. Absolute gameplay fidelity is a
separate check.

The follow-up keeps the cumulative distance samples within 2 MiB per
chart, plus the per-object offsets. Oversized charts use a wider stride
and scan the original segments between checkpoints. A 300,300-segment
test checks the last path against a dense table in reverse time.
Sharing immutable atlas data between main and linked A saved 11,427,840
logical bytes in Mayday. Both atlas trials, both pipeline-only trials
and both separate trials matched the same paused DX12 captures. The
first-frame times overlapped, so treat this as a memory saving.
