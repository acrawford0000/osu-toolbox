# Toolbox roadmap

## Native Slint migration

- [ ] Close the [app and host gaps](docs/slint-coverage.md) against the [approved release](docs/slint-port.md). Check real side effects, accessibility, keyboard input and restart behavior in both hosts.
- [ ] Capture paired release and native workflows in a disposable Windows environment. Keep private screenshots outside Git.
- [ ] Validate sustained linked playback, judgment accuracy, skin assets and device audio across rulesets before signing off.

## Global Settings

- [x] Implement the approved four-card layout in Toolbox and standalone apps. Keep Home layout above the grid in Toolbox. Pair Game installations with Default player and osu! API connection, then App updates with Performance. Verify four installations at 1920 × 1040 and narrow stacking.

## High priority — [Collection Manager](docs/collection-manager.md)

- [ ] Let users manage the selected game collection directly. Support creating, renaming and deleting collections, adding and removing difficulties, and saving changes back to osu!stable and osu!lazer without first creating a Toolbox copy. Verify that changes appear in the game after reopening it. Keep local copies available as an option.
- [ ] Verify a safe save path for each client using disposable fixtures. Show the destination and proposed changes, detect concurrent edits, back up before writing and test recovery. Explain any read-only state and how to resolve it.
- [ ] Group difficulties from the same mapset in the selected collection. Start multi-difficulty groups expanded, let users collapse and reopen each group independently, and keep single difficulties as plain rows. Reuse the existing local-copy grouping behavior.
- [ ] Keep the selected collection visible on the left while searching installed maps on the right. Reuse the shared beatmap catalog, `LibrarySearch`, filters, sorting and `MediaRow`. Add a difficulty directly from its result without losing the search or scroll position.
- [ ] Expose **Play song** and **Preview map** on both collection entries and search results. Reuse the existing Replay Viewer Auto preview for the exact difficulty. On return, restore the selected collection, unsaved edits, expanded groups and search position.
- [ ] Verify the complete edit, preview, return and save workflow in Toolbox and standalone Collection Manager.

## [Playstyle Analyzer](docs/playstyle-analyzer.md)

- [x] Compare exact saved score revisions and inspect matching local standard replays. Project only absolute areas through the read-only `tablet-area` capability.
- [ ] Evaluate calibration across devices and repeat sessions before changing trial thresholds. Expose verified completion flags when available in shared history.

## High priority — [Score Downloader](docs/briefs/score-downloader.md)

- [x] Explore a player’s Best (up to 200), Pinned and #1 scores in all four modes. Keep score details visible even without a replay.
- [x] Download one, selected or all available replays with deduplication, progress, cancellation and retry through the shared osu! connection.
- [x] Open a score in Replay Viewer. Resolve the exact map across stable and lazer, offer recovery for missing maps and restore the player list on return. Test both hosts.

- [x] Import into the first stable scores.db, lazer or both. Skip destination prompts for a single database, verify the exact map before each replay and retry only unfinished destinations.

## High priority — automatic and incremental score updates

- [x] Run an incremental scan in the background on startup and when returning from osu!. Keep the UI responsive and prevent overlapping scans.
- [x] Reuse Score Explorer's Game installations component and scan actions in Global Settings. Both pages should offer incremental **Scan scores** and a full **Force rescan**.
- [x] Allow direct selection of renamed stable scores.db files from friends. Validate the file format independently of its name and preserve the original file.
- [x] Make **Scan scores** check each score database before walking the beatmap inventory. Skip unchanged sources and reuse unchanged score calculations.
- [x] Look up only the beatmaps needed for new or changed scores. Move unrelated beatmap revision checks to background maintenance and update affected scores when maps change.
- [x] Show a scan summary with elapsed time, folders checked or skipped, new and unchanged scores, recalculations and errors. Save the last summary for troubleshooting.
- [x] Keep **Force rescan** available for repairs. Benchmark an unchanged scan and a few new plays on a large mixed library, then compare results with a forced scan to verify correctness.

## High priority — finish Replay Viewer gameplay

- [ ] Extend the [matched Canvas checks](tooling/native-grid/README.md#matched-canvas-frames-and-full-hud) to catch, converted charts, mods and custom skin layouts. Compare each window independently and inspect differences in the playfield and HUD before switching defaults.

- [ ] Verify the opt-in [Beam renderer](tooling/native-grid/README.md#beam-comparison) across additional GPUs before considering wider rollout.

- [ ] Validate the [native and web renderer probes](tooling/native-grid/README.md) against both desktop hosts. Keep the current viewer until linked controls, HUD, skin fidelity, sync, recovery and per-platform presentation pass.

- [ ] Check the esu and osu!lazer GitHub repositories for gameplay behavior across rulesets. Benchmark mixed-client comparisons and investigate sharing one engine per client across modes, including three simultaneous lazer plays. Keep each replay's simulation state independent and verify judgement parity, CPU and memory use.

- [ ] Complete stable and lazer playback for osu!standard, taiko, catch and mania. Verify timing, mods, judgements, combo, score, HP and failure behavior against real replays from both clients. Preserve per-play difficulty stats and stars across mods. Track the 90% exact score target in the [Replay Viewer brief](docs/briefs/replay-viewer.md).
- [ ] Complete the gameplay HUD, including live PP and the beatmap's ranked status. Distinguish calculated values from recorded results and show when data is unavailable.
- [ ] Support synchronized side-by-side comparison of stable and lazer replays using each client's native gameplay engine. Investigate engine availability and integration constraints first, and clearly identify any emulated playback.

## GPU work in order

- [x] **Replay grid and GPU layers.** Give each mode a separate canvas, share a clock and use one WebGL 2 context per window for supported effects. Keep a Canvas fallback.
- [ ] **Replay Viewer measurements.** Profile one, four and ten visible windows with different difficulties and skin sizes. Measure actual GPU engine usage, p95 frame time, missed frames, memory, seek latency and drift. Compare Canvas only with Automatic under the same workload before moving more drawing to the GPU. Keep a fallback, suspend hidden rendering and check visual parity before adopting it.
- [ ] **Optimize every Replay Viewer renderer across Slint and Tauri.** Inventory the paths each build actually uses, including Slint software, Rust CPU raster, Tauri Canvas 2D, WebGL/WebGL2, browser WebGPU and native wgpu backends. Include fallback and device-loss recovery. Distinguish released and experimental paths.
  - [x] Remove the redundant WASM surface composite and cache dense WebGPU slider lookups. Include compute passes in the [Mayday GPU probe](tooling/native-grid/README.md#browser-gpu-pass-timings).
  - [x] Overlap a bounded number of WebGPU samples in Unlimited mode. Track distinct replay times, completion age, canvas commits and rAF separately. Add a solo Mayday run.
  - [ ] Reduce the age of synchronized grid samples at 960 × 455 and 960 × 540. Measure the slowest worker and WebView2 presentation under matched load. Keep p99 gaps and queued latency visible when tuning the number of frames in flight.
  - [ ] Identify shared work beyond wgpu first. Trace chart and replay parsing, visible-object selection, judgment and HUD updates, skin decoding, atlas uploads, geometry caches, audio sync and multi-view scheduling. Optimize common code once and verify both hosts on the same revision. Track host-specific work separately.
  - [ ] Profile and optimize each path at full quality in all four rulesets. Compare VSync and uncapped playback where available with real lazer and stable skins, dense maps, solo, linked grid and larger rosters. Capture CPU/GPU time, memory, p99 and worst gaps, missed refresh budgets, sync and matched screenshots. Reject changes that drop objects, lose UI or compromise fallback.
- [ ] **Interest-point maps next.** Evaluate GPU instancing and culling for Score Map and Beatmap Explorer with the same library, pan and zoom route. Keep text, picking and node placement stable. Compare frame times, upload cost, memory and power on integrated and discrete GPUs.

## Replay Viewer follow-up

- [x] **Demonstration** — Find a song across the local installations with native difficulties in all four modes. Prefer identical audio, check offsets before opening synchronized windows and offer Auto for missing recordings. Keep all discovery local.

### Comparison controls and recorded inputs

- [x] Add one **Manage comparison skins** icon in the **Compare attempts** header. Open **Linked windows** and reveal and highlight the skin dropdowns for all comparison replays.
- [x] Compare up to **10 replays** at once. In **Compare attempts**, show each replay's date and give it an accessible **×** button to remove it directly without opening a separate window.
- [x] Keep **Compare attempts** manageable at ten players. Consider collapsible sections and remember expanded or collapsed states when navigating away and back.
- [x] Let **Recorded inputs** float and dock back in its original position.
- [x] Make comparison misses optional per timeline. Show the local replay's misses and optionally those of its comparison partners, with optional player-color tinting and per-player visibility. A separate mode in a linked window keeps its misses on its own timeline, even when playback is synchronized.

### Comparison rendering by ruleset

- [x] **Standard, same difficulty.** Use the first skin for the shared playfield. Default to a shared cursor style with player-colored cursors and trails. Optionally load just the cursor and trail assets from each player's selected skin for distinct cursor styles.
- [x] **Standard, different difficulties.** Offer an experimental overlay that loads each replay's full skin. Add an optional hitcircle tint matching each player's cursor color so overlapping patterns are easier to distinguish.
- [x] **Standard overlays.** Show misses for every player on the playfield and consider tinting each miss in that player's color.
- [x] **Catch.** Use the first skin for shared assets and load only the catcher from each additional skin. Offer generic player-colored catchers as an alternative. Make catchers semi-transparent in both styles so overlapping players stay visible.
- [x] **Mania.** Keep playfields separate with independent scroll speeds for each replay. Disable overlay mode.
- [x] **Taiko.** Extend the existing stacked layout with one track below the previous one for every added replay, up to ten.

### Viewer preferences and audio

- [x] Persist all Viewer options across restarts and updates, including player colors, cursor size, music and hitsound volumes, and background dim. Migrate saved preferences and reset only values that can no longer be resolved.
- [x] Share applicable Viewer options and persistence behavior with the Skin Studio preview while keeping its saved preferences separate.
- [x] Support **Alt + mouse wheel** anywhere on the viewer page to open a temporary music and hitsound volume panel. Scroll over either slider to adjust it independently. Keep the panel visible while hovered and dismiss it shortly after the pointer leaves.

Checked items have working code or a recorded review. Update this list when a capability moves, and link its owner from Cargo metadata.

## Foundation and consistency

- [ ] Enable automatic Toolbox updates through the shared updater. Verify signed releases, update prompts and portable fallback.

- [x] Publish a [universal beatmap catalog](docs/beatmap-catalog.md) from score and music scans. Share indexed revisions, collection memberships, song lookups, verifier discovery and compatible difficulty calculations across Toolbox hosts.
- [x] Share Global Settings across Toolbox, standalone Score Explorer and Chart, including game installations and [update preferences](docs/updates.md).
- [x] Let users set or change their default osu! username once in Global Settings. Share it across Toolbox and standalone apps so features like Medal Browser can track the selected player's progress.
- [ ] Before publishing, provision each product's signing key and feed, then verify installed upgrades on Windows, both restart choices, a metered connection and preservation of shared data on uninstall.
- [x] Compact the private scan index, publish changed map rows incrementally, share verified map statistics and batch replay previews. See [cache measurements](docs/card-benchmark.md).
- [ ] Investigate sharing entire staging rows across independently published snapshots while retaining offline history, private recovery and interrupted scans.
- [ ] **Global Japanese romanization.** Generate real Japanese readings and romaji for titles, including kanji and kana, when the supplied Latin metadata is missing, unchanged or incorrect. Research an offline tokenizer and dictionary, licensing, names and ambiguous readings. Add a reversible Toolbox-wide setting that updates every app immediately without a rescan, keeps the original metadata intact and lets users search both forms. Verify with real titles where the old switch had no effect.
- [x] Separate desktop hosts, Svelte features, shared UI, Rust libraries and platform adapters in one repository.
- [x] Use Tauri 2 with Svelte 5 and Vite, pnpm and Cargo workspaces, pinned tools and lockfiles.
- [x] Ship a program generator, shadcn-svelte controls, an internal showcase, nine named themes and System, keyboard and visual checks.
- [x] Configure product, project, workflow, component, backend and Svelte roles. Verify the local MCP servers.
- [x] Provide a stable/lazer input distinction, searchable Rust capability metadata, blocked dependency directions and automatic portable WASM compilation.
- [ ] Verify native webviews on Linux X11, Wayland and macOS, including high DPI and assistive technology.
- [ ] Rehearse a collection-manager change in a fresh agent session. Confirm it locates map, path, audio and database owners before generating code.

## First migration · [Score Explorer](https://github.com/acrawford0000/osu-toolbox/issues/1)

- [ ] Retire the rosu-pp calculator option while retaining the performance calculator settings section for future alternatives. Audit shared calculation dependencies before removing code.
- [ ] Improve map classifier coverage. Break down untagged maps by star rating and ruleset to test whether low-star maps dominate. Separate unprocessed maps and missing files from low-confidence classifications.

- [x] Pin upstream source, map candidate capabilities and compare usage-first with screenshot-led UI recommendations.
- [x] Deliver a first read-only saved-library workflow in both hosts, with shared branding, filters, linked-source membership, sorting, paging, detail and failure recovery.
- [x] Share [Score Explorer’s](docs/score-explorer.md) monthly table and per-metric sample counts. Enforce a bounded snapshot and IPC response. Measure an upstream-sized synthetic projection.
- [ ] Validate compatibility with installed release fixtures across schema versions, profile aliases and unsupported calculator revisions. Compare a complete 61,206-play native launch with the original. Profile worker-based search indexing and paged IPC before increasing bounds.
- [x] Build independent stable and lazer ingestion adapters with valid, malformed and versioned fixtures. Keep the Realm reader on an app-owned snapshot. Preserve separate installation roots and Songs folders.
- [x] Extract reusable beatmap metadata and hash lookup, checked file resolution and audio discovery. Validate local artwork, replay availability and export without modifying originals.
- [x] Support reversible previous usernames in the [managed score history](docs/score-explorer.md#combine-previous-usernames). Preserve original names, ID boundaries and saved searches.
- [x] Preserve stable lists with null members, and reuse a verified file handle and its metadata during [revision checks](docs/score-explorer-backend.md#scan-performance).
- [x] [Profile a populated lazer store](runtime/lazer/fixtures-dotnet/README.md#time-a-scan-with-files-on-disk). Parallelize file checks, artwork and song selection in the bounded scan pool and skip redundant map loads.
- [x] Reproduce PP and FC estimates with pinned calculation versions, mod settings and invalidation. Verify alias merging, duplicate plays and unavailable metrics.
- [x] Port the headless search and analysis worker and exercise it with a real [Rust import](docs/score-explorer-backend.md). Include progression, account linking, comparison, retry, filtering, CSV and clipboard data.
- [x] Run usage-first and screenshot reviews against the Tauri original. Prepare [three same-data mockups](docs/score-explorer-design.md).
- [x] Record the [approved design](docs/score-explorer-design.md) with B as default, A when closed and C as the table view.
- [x] Connect the approved views to the native snapshot, source picker, background controls, advanced filters, saved searches, keyboard selection, retry list, comparison, progression table, audio and artwork, CSV and copy workflows.
- [x] Return to the launcher from the combined app without losing the session. Keep the standalone program independent. Exercise both Windows hosts with synthetic imports.
- [x] Replace inline inspection with a shared scrollable popup, retain grid position and persist the page size with a 36-play default.
- [x] Add a progression plot alongside the accessible table using the shared chart view.
- [x] Add the [full Score map](docs/score-map-design/README.md) below Retry list, with a circle for every play, synchronized list and on-demand attempts.
- [x] Add the [gameplay tag graph](docs/gameplay-tags.md) for all four native modes. Prefer community tags, estimate missing labels locally and open matching scores from the graph.
- [ ] Expand [gameplay validation](docs/gameplay-benchmark.md) with independent, tagged catch and taiko sets and a fresh mania holdout. Evaluate mode conversions separately before labeling them.
- [x] Restore ranked PP and SS retries beside pinned plays. Add paired comparison cards and a compact list with the winner’s PP lead. Keep [page sizes and goal rules](docs/score-explorer-retry-comparison.md) separate from Explore.
- [ ] Complete remaining account linking, missing-map recovery and direct score and replay actions. Keep the local workflow available offline.
- [x] Reopen imported scores without a file picker. Retire the pre-Toolbox library picker and keep Close library in settings.
- [x] Implement [shared score history](docs/shared-score-storage.md) for standalone-first and Toolbox-first installs. Support simultaneous readers, one import owner, compatible upgrades and verified adoption of existing profiles. Preserve original data and keep credentials in secure storage.
- [ ] Validate pause, cancellation, resume, partial failures, offline operation, downloads, credentials, privacy and transfer of existing settings before retiring any old path.
- [ ] Compare native cold startup, idle RAM, scan throughput, time to first results, large-library scrolling, memory and binary size. Use the same fixtures and hardware. Record unsupported behavior and regression thresholds.

## [Mapset Verifier](docs/mapset-verifier.md)

- [x] Add the three approved views to Toolbox with Findings as the default. Keep the **difficulty matrix** available for comparing the same rule across an entire spread, including guest difficulties.
- [x] Check saved folders and shared stable and lazer installations without importing any scores. Recheck with F5, compare recent results, copy findings and hand validated times to the system osu! handler.
- [x] Add a repeatable [synthetic comparison](tooling/verifier-oracle/README.md) against the pinned 2.2.0 release and [record evidence for each check](docs/mapset-verifier-parity.csv).
- [ ] Before declaring parity, test editor seeking and client selection on supported systems, compare object selectors, secondary timestamps, criteria, thresholds and evidence on broader maps, and verify Vorbis and video fixtures. Review every exception and eligibility difference.
- [x] Save bounded local snapshots and compare findings, hit objects and timing points after reopening the same source.
- [x] Extend object comparisons to slider paths, custom samples and grouped section shifts.
- [ ] Add detailed media inspection. Measure cold and warm rechecks on large sets before adding incremental caches.
- [ ] Evaluate the 45 additional beta checks and later ranking criteria separately. Revisit standalone packaging after Toolbox workflows are verified.

## [osu! Chart migration](docs/osu-chart.md)

- [x] Pin the Wails reference, review the original workflow and screenshots and present three distinct same-data proposals.
- [x] Add typed player lookup, separate osu!track history and explicit updates, all 13 metrics, nearest saved observations, per-player modes, cache limits and stale-response tests in Rust.
- [x] Record the user’s choice of A and the shared app sidebar before starting the frontend.
- [x] Connect the native adapter and both hosts. Use the shared chart component and settings, retain nearest per-player dates, and omit ECharts and Contact.
- [x] Add the opt-in osu!track public snapshot checkbox and fall back to saved history when updates fail.
- [x] Standardize the app sidebar in both apps, launcher and future generated apps. Verify player selection, zoom, closest timestamps and navigation with synthetic Windows checks.
- [ ] Verify real APIs, public updates with a disposable account, screen readers and large real histories before claiming parity.

## Shared audio player

- [x] Keep the player visible in Score Explorer, allow floating and docking, seek and remember volume. Keep the playing track and controls available through Toolbox navigation.
- [x] Load an osu! collection as a listening queue. Reuse the shared collection reader, beatmap lookup and checked audio paths.
- [x] Show saved folder availability while browsing music and update the song list after Score Explorer scans.
- [x] Search the entire indexed song library from the Toolbox player and start playback without opening a score.
- [x] Use one paged queue and one player per window. Keep navigation, a temporary selection from a score, deterministic shuffle and previous/next working together.
- [x] Share pinned Toolbox copies across [Score Explorer](docs/score-explorer.md#filter-by-collection), Replay Viewer and Beatmap Explorer. Create empty copies and append exact revisions through the shared version store.
- [x] Read stable and lazer [collections](docs/music.md), refresh them independently and support including or excluding exact difficulties in Score Explorer. Keep last-known-good membership on failure.
- [x] Adapt the [native Realm format 24 reader](runtime/lazer/COLLECTIONS.md) for collection-only reads and validate against generated JS and .NET fixtures.
- [x] Read [lazer scores, media and replay references](runtime/lazer/README.md) in Rust, compare the generated Realm .NET fixtures with the old reader and remove the release dependency on Node.
- [x] Share [approved stable and lazer folders](docs/score-explorer.md) across desktop apps, offer bounded installation detection and pin the destinations of user-selected junctions and symlinks.
- [ ] Benchmark an authorized large, closed game profile. Verify real lazer schema variants, duplicate installations, missing media and long shuffle sessions. Include Linux and macOS.

## [Tournament Client](docs/tournament-client.md)

- [x] Record offline series, correct results and show a live scoreboard with saved layouts and immediate palette changes.
- [ ] Evaluate confirmed warmups and local results export. Verify native capture on shipping platforms before release.

### Lobby and match setup

- [x] Add broadcaster-only setup for official spectator windows with stable room commands, slot import and optional local tosu or match history. Keep per-player pairing experimental.
- [x] Connect to an existing assigned lazer room through the official referee hub with a separate scoped grant, roster, timers, map, team, lock, invite, add-referee and game controls.
- [ ] Rehearse live referee permissions, disconnection and recovery on lazer. Stable commands currently require sending the prepared text in osu! or IRC.
- [ ] Create password-protected multiplayer lobbies for both osu!stable and osu!lazer.
- [x] Show live lobby chat alongside match controls with an optional local tosu feed and separate broadcast consent.
- [x] Add a Teams screen and broadcast intro with team badges, seeds and lineups.
- [x] Preview a selected local audio file with separate volume and assign a map card to the stream.
- [ ] Resolve the lobby beatmap automatically to installed audio and artwork.
- [ ] Provide dashboard controls for common lobby commands, including invitations, team and slot assignments, ready checks and starting the match.
- [ ] Add one-click buttons for common tournament timer presets and a **Custom timer** control to enter a duration and start the countdown in the lobby.
- [x] Add a **Mappool** tab in the left sidebar to build and edit the pool. Group beatmaps in tournament order — NM, HD, HR, DT, FM, TB.
- [x] Build and save rounds from difficulty IDs, links or spreadsheet rows without installing maps. Resolve public titles on request, replace individual slots, reset draft progress and prefill stable or lazer lobby controls.
- [x] Check individual stable or lazer installations, copy missing links and export selected difficulties from one installation or selected .osz files. Include the slot list and collection with the player ZIP, with a separate online charts-only option.
- [x] Export a collection for manual import or create an editable Toolbox copy. Prepare a separate osu!tourney folder with the selected pool, optional local skin, configuration and a confirmed Windows launch action.
- [ ] Show the same groups on the lobby dashboard. Click a beatmap to set it as the active lobby map without typing a command or copying an ID.
- [ ] Save, export and import named tournament configurations with all maps, best-of rules, skin and broadcast layouts. Keep match results and draft progress separate so the setup can be reused for a new series.
- [ ] Let operators reopen a saved configuration or automatically load the last one when Tournament Client opens after a Toolbox restart.

### Live spectating

- [x] Pair consenting players on a LAN or VPN and draw native standard or taiko difficulties from a local matching map, live tosu inputs and scores. Include a shared playfield skin and borderless 1920 × 1080 window.
- [ ] Validate live stable and lazer matches across machines. Investigate a supported game-native frame source for exact cursor, judgement and other ruleset support. Add direct audio and synchronization controls.

- [x] Assign named player windows by team, preview a full spectator window or individual gameplay feeds and show them live. Include 1v1 through 5v5 and larger or uneven sides. [Setup and client research](docs/tournament-client.md#watch-and-broadcast-gameplay).
- [ ] Rehearse a live tournament with ten real feeds. Check capture load, audio isolation, window minimization and drift. Evaluate individual feed delay and a shared scene delay.
- [ ] Apply one operator-selected skin across all spectator clients.
- [x] Switch the selected window audio without interrupting video when the host supplies independent tracks. Mute on source loss.

### Broadcast and stream controls

- [x] Add a private preview, live scene badge, explicit scene changes, optional chat and separate window audio selection.
- [x] Show live or manual team totals, a center-origin lead bar and optional player PP.
- [x] Provide saved per-size layouts for 1v1–5v5, drag and resize snapping, artwork, colors, visibility and three animated background styles.
- [x] Add Starting Soon, Announcer and custom named scenes with independent layers, shared branding and two directional animated gradients.
- [x] Duplicate scenes, center and lock layers, undo layout changes and hide chat or other on-air layers immediately.
- [x] Serve the broadcast on an optional loopback URL such as `http://127.0.0.1:<port>/` with a copy button for an OBS browser source.
- [x] Extend the linked scoreboard popout with operator-controlled gameplay and score-only output for OBS Window Capture.
- [ ] Add post-game scenes to the same output. Keep the private preview and explicit take-live step.
- [x] Make the mappool screen interactive so operators can mark bans, picks and played maps and show those changes live.
- [ ] Add configurable visual transitions between gameplay, mappool and post-game screens.
- [ ] Explore an original post-game stats screen with the map result, player performance and updated series score.
- [ ] Add font controls and import/export for custom stream layout files.

## Planned apps

- [x] [Lyrics to Storyboard Generator](docs/lyric-storyboard.md) — Edit and preview timed text offline, then download the storyboard and line images.
- [ ] Exercise native storyboard Save As dialogs in packaged WebViews before release. Consider shifting selected cues and exporting corrected SRT.

- [x] **Beatmap Explorer** — Browse installed difficulties on the full map with an on-demand inspector. Includes unplayed and untagged maps. [Design and Windows measurements](docs/beatmap-explorer.md).
- [x] Show revision-specific map settings and lazer no-mod SS PP on demand in [difficulty details](docs/beatmap-catalog.md#using-it-from-another-app).
- [x] Filter unresolved difficulties, recheck after a refresh and replace one selected occurrence with confirmation and Undo.
- [x] Preview portable .osdb collections and export verified [saved versions](docs/collection-manager.md) without changing game data.
- [x] [Collection Manager](docs/collection-manager.md) — Edit ordered Toolbox copies with read-only game discovery, grouped difficulties, playback, Auto preview and tested version recovery.
- [x] **Map and play details** — Use the shared beatmap panel in expanded details. Show no-mod SS PP in Beatmap Explorer and open the selected local or verified online replay from Score Explorer and Score Map in Toolbox.
- [x] **Replay Viewer** — Open a replay against its matching beatmap, scrub and compare two attempts. See [viewer coverage](docs/replay-viewer.md).
- [x] Show exact matching score details and map backgrounds in replay search. Support saved account flags in Replay Viewer and Skin Studio. Include slider and hold breaks in timeline, inspector and linked-window navigation.
- [x] Sort matching replay exports and history before paging and search for skins across linked windows.
- [x] Add [adjustable performance overlays and local profiling](docs/performance.md) for the main host and preview windows.
- [x] Search imported stable and lazer recordings and exported files, confirm replay and skin drops, discover installed skins and render native gameplay layouts.
- [x] [Replay accuracy](docs/replay-viewer.md#replay-simulation-and-client-differences) — share estimated outcomes, distinguish classic and modern timing, reconstruct nested Catch objects, and compare gameplay against live stable frames.
- [x] [Replay judgement counts](docs/replay-viewer.md#verifying-every-judgement) — compare full grade distributions on local recordings, track mania inputs by column, use historical lazer timing, and handle standard-to-Catch conversions.
- [ ] Replay precision — investigate dense ScoreV2 mania, legacy lazer timing and ambiguous releases, convert Taiko and mania, and verify stable Catch, spinner acceleration, slider tracking, map samples, custom-rate pitch and matched-frame skin fidelity. Extend procedural base skins, remaining lazer widgets, live PP and avatar support.
- [x] Compare generated or recorded replays across rulesets, preview waveform alignment and detach the inspector, timeline or linked windows. [Comparison and input controls](docs/replay-viewer.md#choosing-auto-and-comparison-sources)
- [x] Cache high-resolution panning for both [map views](docs/atlas.md) within a fixed memory budget.
- [x] Search the shared catalog and collections from Replay Viewer, return to a previous search and watch generated Auto previews in all four native modes.
- [x] **Skin Studio** — [Edit and compare working copies](docs/skin-studio.md), mix assets, audition sounds, save favorites and open the exact installed client from Replay Viewer.
- [ ] **Skin Studio — lazer results screens.** Review the latest osu!lazer skinning updates and support previewing and editing each newly skinnable results screen.
- [x] **Skin Studio — reusable element groups.** Add [Player Info and Current Map Info](docs/skin-studio.md#add-a-hud-group) to the lazer gameplay HUD. Keep fields linked, move each group with its background and export native layers.
- [x] **Editor precision.** Fit selection boxes to rendered element bounds across scaling, rotation and aspect ratios. Support [fullscreen editing](docs/skin-studio.md#edit-in-fullscreen).
- [x] **Editor commands.** Add context-sensitive right-click actions for editing, duplication, alignment, layering, locking and removal. Add a visible Help button explaining functions and keyboard shortcuts.
- [ ] **Second monitor.** Pop out just the editor or viewer and allow fullscreen. Keep changes from the main workspace visible live in the detached window.
- [ ] **Folder view.** Add a file-manager tab in the library editor for browsing a skin's folder tree, renaming and deleting files, and creating, renaming and deleting folders. Offer adjustable thumbnail sizes, file details on hover and double-click to open images in the system image viewer.
- [ ] **Two-pane folder view.** Open a second skin alongside the first with independent navigation and previews. Copy files and folders between skins with clear destination and overwrite prompts.
- [x] **Element library.** Give each side its own items-per-page dropdown beside its pagination controls.
- [x] Studio working copies, confirmed saved versions and export. Audition replacements in linked preview windows, change skins and gains individually, sync stages, and keep the Replay Viewer transport independent. Share replay search and drop confirmation in both apps.
- [x] Save a named lazer layout and preview it in another skin. Apply or undo as one edit. Limit linked previews to ten per host.
- [ ] Skin Studio generation and themes — rasterize SVG to PNG, generate sets of matching elements, and save reusable themes. Keep white originals and per-element theme bindings in Studio, including circles, health bars and lazer text. Bake colors into game exports so themes remain editable without recoloring previous exports.
- [x] Search for a second replay on the current difficulty or the installed mapset, validate matching audio and synchronize separate difficulty views. Keep paired input rows visible when the seek bar is compact.
- [x] Share taiko motion between installed and simplified skins, restore skin choices per mode, and expose playback mod toggles, timing feedback, editable dim and an audible sample check.
- [x] Replay comparison across four modes, per-attempt Auto during playback, separate skin HUDs and independently selectable linked replay windows.
- [ ] Validate converted beatmap patterns against each client and verify HUD typography at non-default UI scales.
- [x] Share session skin filtering and page sizes up to 100, add annotated lazer examples, label comparison hitsounds, support legacy skin sound decoding and scale preview resolution across linked views. See [Skin Studio](docs/skin-studio.md#browsing-and-comparing-skins) and [Replay Viewer](docs/replay-viewer.md#preview-performance-and-library-settings).
- [ ] Skin Studio release validation — import exported archives in both games, compare native control placement and behavior, and verify physical drops and overwrite confirmation across supported operating systems.
- [ ] **Playstyle Analyzer** — Explore playstyle patterns across scores and beatmap types.
- [x] **[Beatmap Auditor](docs/beatmap-auditor.md)** — Check indexed .osu occurrences on demand and compare matching copies across approved stable and lazer installations.
- [x] Extend Beatmap Auditor to referenced audio with one finding per missing asset and a list of affected difficulties. Keep optional artwork separate.
- [x] **[Replay Manager](docs/replay-manager.md)** — Inspect verified local copies, favorite recordings and open a selected copy in Replay Viewer across both hosts.
- [x] Replay Manager — Continue through all approved export folders and indexed stable and lazer recordings before search, sorting and paging.
- [x] Replay Manager — Organize recordings in shared named lists with batch selection and offline recovery.
- [x] Compare successful medal refreshes for one account, filter by ruleset and sort by earned date in both views. Open [nearby local plays](docs/score-explorer.md#nearby-plays) from a dated medal in Toolbox.
- [x] **[Medal Browser](docs/medal-browser.md)** — Browse the Osekai Inex catalog in List or Gallery and track earned and remaining medals for the shared default username. Keep verified snapshots and official osu! medal pictures available offline.

## Additional programs and distribution

- [x] Share [one optional osu! connection](docs/shared-api.md) across desktop programs and register its commands in the new-program template.
- [ ] Test live authentication and credential rotation across two processes with a disposable account. Measure aggregate request pacing and coordinate quotas before enabling simultaneous bulk requests.
- [x] Build independent Windows release executables for Toolbox, Score Explorer and osu! Chart.
- [ ] Redesign the Toolbox launcher for a large program catalog. Review navigation, quick search, favorites and recent programs with three mockups before choosing a layout.
- [ ] Consider practice tools as an independent app. Validate demand separately.
- [ ] Add shared preferences and module management when real workflows require them. Preserve program-specific databases by default. Integrate features directly without launching separate executables.
- [ ] Establish independent and full-suite release workflows. Test Windows and Linux package formats and macOS signing and notarization. Plan signed updates, rollback and opt-in channels.
- [ ] Keep the original Go apps available while their approved migrations are verified.

## Experiments after parity

- [ ] Build a Slint version for native performance. Compare it against the same Svelte/Tauri workflow and existing egui/Nuklear experiments. Measure startup, idle memory, 20,000 maps, filtering, charts, accessibility and development effort.
- [ ] Trial a command palette when the catalog grows. Measure time to find an unfamiliar tool.
- [ ] For a web edition, share the feature packages with a static SvelteKit host. Run Rust/WASM in workers with local file selection and IndexedDB. Test native/browser output parity before publishing. Keep accounts and sync optional.
