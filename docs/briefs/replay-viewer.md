# Replay Viewer working brief

**Stage** Verification · **Owner** Main agent

**Next action** Keep replay judgement and score logic reusable. Check stable spinner and drum bonuses, mania hold breaks and fractional lazer inputs against independent client event logs.

## User goal and scope

Use Rust for stable and lazer gameplay across standard, taiko, catch and mania. Keep both desktop hosts in sync and support [Score Downloader](score-downloader.md) entry.

## Decisions

- **Reuse** Keep osu-replay decoding and geometry, stable/lazer adapters, score-bridge playback, shared clock and existing viewer controls. Review official upstream rules separately by mode. No C# runtime.
- **Evidence** Review estimates in modules/replay-viewer/src/review.ts are insufficient for parity. Label emulation and distinguish recorded, calculated and unavailable HUD values.

## Current work

- **Replay search performance** — A separate metadata queue batches 16 visible revisions, revalidates 128 recent previews and ignores late replies. The native search index is scoped to one observed history version. Verify cross-host results, removal, refresh and repeated literal queries with the [card benchmark](../card-benchmark.md) and replay search tests.

- **Done** Native Rust score and health curves, map conversion for taiko and mania, sampled PP and optional ranked status. The viewer projects frame input to judgements. Timing, combo, health and failure are not a full port of either client.
- **Evidence** Against 551040b6, exact scores rose from 381 to 655 across 856 supported native recordings. Exact grade totals rose from 710 to 744 and peak combo rose from 646 to 804. Three previously exact lazer catch scores regressed. Another three failed decoding and five lacked simulation support. The latest stable slider changes recovered eleven scores and lost one in the fixed group. A local instrumented danser build matched 79/96 stable standard and 36/97 lazer standard scores alongside 79/96 and 58/97 in Toolbox. Independently check recorded totals, since two engines can agree and both be wrong. In the traces, 154 of 201 differences exceed a recorded total during simulation. The other 47 are only apparent at the end. Health was within one percentage point at 22,543 of 25,481 comparable samples across 507 recordings. Health samples are comparison data only. Use synthetic regression tests in the repository. Keep the official game clients external.
- **Open** Verify more mods, spinner and catch timing, simultaneous judgement order, health drain and failure, and profile ten-way comparisons.
- **Related** [Score refresh](../../TODO.md) needs startup and return triggers, shared writer coordination, score-first checks, targeted map updates, deferred revision maintenance, persisted summaries and Force rescan comparison. Check loose replay header reuse separately.

## Comparison controls

Keep the approved inspector and linked-window layouts. The comparison roster covers ten tracks including grid owners. Floating inputs use the whole app window at Dalton’s request. Verify via the synthetic session and viewer browser specs in both hosts. Check linked pairs, local timeline offsets, the independent Studio settings and the experimental standard overlay. Four-mode discovery requires verified audio alignment and uses Auto for missing recordings. Shared Standard and Catch fields request only the additional installed cursor or catcher assets. Full skins are restored for split views. Preferences migrate in place and Studio playback settings stay separate. Native desktop performance with ten independent recordings remains unverified. Screenshot review precedes any release decision.

## Dense standard Auto playback

The old 512-object window could contain only expired notes. Check overlapping heads and approach circles in back-to-front order, including individual alpha and simultaneous presses. The four-second input display keeps standard Auto transitions beyond 4,000 frames and uses a canvas for dense lanes. Compare continuous playfield updates with the same skin, input history and renderer. Include a full-object control when the baseline drops notes. Synthetic checks live in the renderer and both-host viewer specs. Native WebView2 timings remain unverified.

## Dense slider rendering

Mayday [2B] at 226959 ms exposed repeated eviction of cloned slider bodies across grid tiles. Short paths use exact geometry and visual variants for layer reuse. Separate grid tiles use bounded worker queues, one shared clock and transferable frames. At 230662 ms and 239950 ms, check both the layer count and pixel budget. Keep the visible set across frames within the 128-layer and 20-million-pixel burst limits. Preload at most one upcoming track or ball tint per warm draw without displaying it early. Include a continuous lead-in from 210000 ms with an animated combo-tinted slider ball. Check per-canvas gaps across the group transition as well as warm draws at each timestamp. Synchronous fallback tiles share a frame. Verify with the renderer, GPU and session specs in both hosts. For performance comparisons count completed draws, include cold startup separately and record the skin, graphics backend, dimensions and per-tile mix. In a 144 Hz WebView2 check with four different imported skins, one 1122 × 631 replay and four linked 960 × 540 tiles, the grid averaged 143.7 updates/s per tile over two 30-second runs. The longest interval was 49.7 ms in the lead-in. Include the short sliders at 211000–214000 ms in regression checks. Measure the linked windows in one Toolbox instance. Use `pnpm benchmark grid --webview2 --csv` with a current Windows executable for repeatable checks. Keep one session and storage partition in production. Isolated WebView2 profiles improved synthetic throughput with a test clock relay, but require a complete transport for setup, skin updates, controls, preferences and lifecycle before they can replace BroadcastChannel. Reject late frames after a seek or pause while allowing a slow tile to catch up during continuous playback. Physical 240 and 360 Hz presentation remains unverified.

In Chromium, size changes to the WebGL scratch canvas stalled overlapping slider transitions. Reuse a 576-pixel square surface for eligible speculative bodies and place their original pixels with transparent gutters in 1152-pixel square pages. Charge each page once across its track keys. Keep order, opacity, animation and fallback behavior unchanged across seeks and graphics resets. Copy reusable tints once to Canvas 2D. Avoid interpreting timer-driven 240 or 360 callbacks/s as display presentation. Check for renderer waits on the GPU queue even when individual workers finish drawing quickly.

## Live replay counters

Display PP and UR at each attempt's current time in the HUD and inspectors. Keep full replay UR and recorded totals labelled separately. Recheck backward seeking, simultaneous notes, nested grades, playback rate and cancelled comparison loads. Resolve the same verified beatmap for playback and PP, including Score Downloader plays.

## Acceptance and verification

- [ ] Compare timing, judgements, combo, score, HP and failures for eight client and ruleset combinations including rate changes, seeking and linked windows.
- [ ] Verify HUD, input and playback on desktop in both hosts. Use synthetic fixtures in repo, no live game writes. Record any missing reference evidence.

## Shared Toolbox copies

The approved incremental collection filter uses the [shared picker](../../packages/ui/src/components/CollectionPicker.svelte) and existing version database. Filter by immutable ID and version, preserve all ordered entries when appending and require a deliberate retry on conflict. See the [app guide](../replay-viewer.md) and both-host cases in [Playwright](../../tests/replay-viewer.spec.ts). Integration should run the native collection_copies and beatmap_atlas tests with the exchange workstream's create-from-hashes API.
