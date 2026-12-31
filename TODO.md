# Toolbox roadmap

Open work only. Start with the [app index](docs/README.md) and the current app brief, if any. When a task ships, update its guide and remove the item here. Keep unfinished verification visible.

[Shared behavior](#shared-behavior) · [App work](#app-work) · [Replay Viewer](#replay-viewer) · [Tournament Client](#tournament-client) · [Planned apps](#planned-apps) · [Delivery](#delivery)

## Shared behavior

### Automatic library updates

- [ ] Verify and close gaps in background updates on every Tauri Toolbox launch, including opening Home without entering Score Explorer. Check approved stable and lazer installations asynchronously, skip unchanged data and publish changed scores, maps, songs and collections. Test changes to maps or collections with identical scores, missing roots, interrupted imports, recovery and concurrent windows. Compare with a forced scan using disposable profiles. Start from the [existing incremental path](docs/score-explorer.md#update-saved-scores).
- [ ] Make [Music library](docs/music.md) follow the published database revision, including changes made while it is open or by another host. Do not require any music refresh button. Verify the first index without scores, current queue, offline data and replacement failures. Remove redundant manual music refresh actions and any instructions that rely on them.

### Tauri search and session state

See the [search behavior plan](docs/search.md) for supported scopes, owners and acceptance examples.

- [ ] Extend the [played comparison syntax](docs/search.md#search-played-difficulty-in-toolbox) to Beatmap Explorer, Auto maps and other eligible map pickers using clearly labeled base difficulty. Keep the list, map, counts and paging in sync.
- [ ] Evaluate a [Fun mods shortcut](docs/search.md#mod-filters) for lazer alongside the individual boxes under **More mods**. Decide how subsets behave in strict mode.
- [ ] Add **All clients**, **osu!stable** and **osu!lazer** to the Music collection picker. Filter the collection choices, keep the song query and distinguish identically named collections by installation. Use the chosen collection for results, Play all and Shuffle. Test a collection named Practice in both clients.
- [ ] Put search first in [Music library](docs/music.md). Remove the entire row with the saved-folder count, Refresh library and Add installation. Link empty and offline states to **Global Settings → Game installations** for folder management. Index songs and collections automatically even without importing scores. Update the music guide and playback tests for Toolbox, including opening the player from Score Explorer and Home.
- [ ] Make every installed-skin picker filterable by client. Retain the query and client across linked slots in one comparison. Search for `taiko` once, choose four different skins, cancel a change and reopen. Keep each slot’s selection independent.
- [ ] Unify equivalent controls, terminology, active filters, clear/reset actions, keyboard focus and return navigation. Verify comparable views across Toolbox routes using shared fixtures. Preserve workflow-specific controls and document exceptions.

### Global Settings

- [ ] Evaluate a shared beatmap mirror list with enable, priority, connection test and fallback controls. Give each provider an adapter for its own search, ID resolution, downloads, limits and errors. Show capabilities and use only compatible mirrors for each step. Keep official osu! credentials separate.

### Foundation and consistency

- [ ] Enable automatic Toolbox updates through the shared updater. Verify signed releases, update prompts and portable fallback.
- [ ] Before publishing, provision the Toolbox signing key and feed, then verify installed upgrades on Windows, both restart choices, a metered connection and preservation of shared data on uninstall.
- [ ] Investigate sharing entire staging rows across independently published snapshots while retaining offline history, private recovery and interrupted scans.
- [ ] **Global Japanese romanization.** Generate real Japanese readings and romaji for titles, including kanji and kana, when the supplied Latin metadata is missing, unchanged or incorrect. Research an offline tokenizer and dictionary, licensing, names and ambiguous readings. Add a reversible Toolbox-wide setting that updates every app immediately without a rescan, keeps the original metadata intact and lets users search both forms. Verify with real titles where the old switch had no effect.
- [ ] Verify native webviews on Linux X11, Wayland and macOS, including high DPI and assistive technology.
- [ ] Rehearse a collection-manager change in a fresh agent session. Confirm it locates map, path, audio and database owners before generating code.

### Shared audio player

- [ ] Benchmark an authorized large, closed game profile. Verify real lazer schema variants, duplicate installations, missing media and long shuffle sessions. Include Linux and macOS.

## App work

### Beatmap Auditor

- [ ] **Remove [Beatmap Auditor](docs/beatmap-auditor.md) completely.** Retire the launcher entry, standalone app, module, app-specific adapters, package and build registrations, tests and documentation in a later change. Audit shared dependencies before deletion and verify the remaining apps and release inventory.

### High priority — [Collection Manager](docs/collection-manager.md)

- [ ] Extend existing .osdb imports to additional external collection formats. Preview the collections, identify exact difficulties by hash or ID and distinguish installed, missing, ambiguous and unavailable revisions. Preserve unresolved entries.
- [ ] Offer **Download missing maps** through the shared downloader and alternate mirrors. Deduplicate mapsets, show per-map progress and retries, verify each exact difficulty, then refresh the catalog and recheck the collection.
- [ ] Let users manage the selected game collection directly. Support creating, renaming and deleting collections, adding and removing difficulties, and saving changes back to osu!stable and osu!lazer without first creating a Toolbox copy. Verify that changes appear in the game after reopening it. Keep local copies available as an option.
- [ ] Verify a safe save path for each client using disposable fixtures. Show the destination and proposed changes, detect concurrent edits, back up before writing and test recovery. Explain any read-only state and how to resolve it.
- [ ] Group difficulties from the same mapset in the selected collection. Start multi-difficulty groups expanded, let users collapse and reopen each group independently, and keep single difficulties as plain rows. Reuse the existing local-copy grouping behavior.
- [ ] Keep the selected collection visible on the left while searching installed maps on the right. Reuse the shared beatmap catalog, `LibrarySearch`, filters, sorting and `MediaRow`. Add a difficulty directly from its result without losing the search or scroll position.
- [ ] Expose **Play song** and **Preview map** on both collection entries and search results. Reuse the existing Replay Viewer Auto preview for the exact difficulty. On return, restore the selected collection, unsaved edits, expanded groups and search position.
- [ ] Verify the complete edit, preview, return and save workflow in Toolbox, including a round trip from Collection Manager to Home.

### High priority — [Score Downloader](docs/score-downloader.md)

- [ ] Verify the packaged Toolbox workflow, including asynchronous launcher failure and recovery. Keep the remaining checks in the [working brief](docs/briefs/score-downloader.md).

### [Score Explorer](docs/score-explorer.md) · [Migration](https://github.com/acrawford0000/osu-toolbox/issues/1)

- [ ] Retire the rosu-pp calculator option while retaining the performance calculator settings section for future alternatives. Audit shared calculation dependencies before removing code.
- [ ] Improve map classifier coverage. Break down untagged maps by star rating and ruleset to test whether low-star maps dominate. Separate unprocessed maps and missing files from low-confidence classifications.
- [ ] Validate compatibility with installed release fixtures across schema versions, profile aliases and unsupported calculator revisions. Compare a complete 61,206-play native launch with the original. Profile worker-based search indexing and paged IPC before increasing bounds.
- [ ] Expand [gameplay validation](docs/gameplay-benchmark.md) with independent, tagged catch and taiko sets and a fresh mania holdout. Evaluate mode conversions separately before labeling them.
- [ ] Complete remaining account linking, missing-map recovery and direct score and replay actions. Keep the local workflow available offline.
- [ ] Validate pause, cancellation, resume, partial failures, offline operation, downloads, credentials, privacy and transfer of existing settings before retiring any old path.
- [ ] Compare native cold startup, idle RAM, scan throughput, time to first results, large-library scrolling, memory and binary size. Use the same fixtures and hardware. Record unsupported behavior and regression thresholds.

### [Mapset Verifier](docs/mapset-verifier.md)

- [ ] Before declaring parity, test editor seeking and client selection on supported systems, compare object selectors, secondary timestamps, criteria, thresholds and evidence on broader maps, and verify Vorbis and video fixtures. Review every exception and eligibility difference.
- [ ] Add detailed media inspection. Measure cold and warm rechecks on large sets before adding incremental caches.
- [ ] Evaluate the 45 additional beta checks and later ranking criteria separately.

### [Player Progress](docs/osu-chart.md)

- [ ] Verify real APIs, public updates with a disposable account, screen readers and large real histories before claiming parity.

### [Playstyle Analyzer](docs/playstyle-analyzer.md)

- [ ] Evaluate calibration across devices and repeat sessions before changing trial thresholds. Expose verified completion flags when available in shared history.

### [Lyrics to Storyboard Generator](docs/lyric-storyboard.md)

- [ ] Exercise native storyboard Save As dialogs in packaged WebViews before release. Consider shifting selected cues and exporting corrected SRT.

### [Skin Studio](docs/skin-studio.md)

- [ ] **Skin Studio — lazer results screens.** Review the latest osu!lazer skinning updates and support previewing and editing each newly skinnable results screen.
- [ ] **Second monitor.** Pop out just the editor or viewer and allow fullscreen. Keep changes from the main workspace visible live in the detached window.
- [ ] **Folder view.** Add a file-manager tab in the library editor for browsing a skin's folder tree, renaming and deleting files, and creating, renaming and deleting folders. Offer adjustable thumbnail sizes, file details on hover and double-click to open images in the system image viewer.
- [ ] **Two-pane folder view.** Open a second skin alongside the first with independent navigation and previews. Copy files and folders between skins with clear destination and overwrite prompts.
- [ ] Skin Studio generation and themes — rasterize SVG to PNG, generate sets of matching elements, and save reusable themes. Keep white originals and per-element theme bindings in Studio, including circles, health bars and lazer text. Bake colors into game exports so themes remain editable without recoloring previous exports.
- [ ] Skin Studio release validation — import exported archives in both games, compare native control placement and behavior, and verify physical drops and overwrite confirmation across supported operating systems.

## Replay Viewer

### High priority — finish gameplay

- [ ] Extend the [matched Canvas checks](tooling/native-grid/README.md#matched-canvas-frames-and-full-hud) to catch, converted charts, mods and custom skin layouts. Compare each window independently and inspect differences in the playfield and HUD before switching defaults.
- [ ] Verify the [Beam renderer](tooling/native-grid/README.md#beam-comparison) and recovery across additional GPUs.
- [ ] Validate the [native and web renderer probes](tooling/native-grid/README.md) against both desktop hosts. Keep the current viewer until linked controls, HUD, skin fidelity, sync, recovery and per-platform presentation pass.
- [ ] Check the esu and osu!lazer GitHub repositories for gameplay behavior across rulesets. Benchmark mixed-client comparisons and investigate sharing one engine per client across modes, including three simultaneous lazer plays. Keep each replay's simulation state independent and verify judgement parity, CPU and memory use.
- [ ] Complete stable and lazer playback for osu!standard, taiko, catch and mania. Verify timing, mods, judgements, combo, score, HP and failure behavior against real replays from both clients. Preserve per-play difficulty stats and stars across mods. Track the 90% exact score target in the [Replay Viewer brief](docs/briefs/replay-viewer.md).
- [ ] Complete the gameplay HUD, including live PP and the beatmap's ranked status. Distinguish calculated values from recorded results and show when data is unavailable.
- [ ] Support synchronized side-by-side comparison of stable and lazer replays using each client's native gameplay engine. Investigate engine availability and integration constraints first, and clearly identify any emulated playback.
- [ ] Replay precision — investigate dense ScoreV2 mania, legacy lazer timing and ambiguous releases, convert Taiko and mania, and verify stable Catch, spinner acceleration, slider tracking, map samples, custom-rate pitch and matched-frame skin fidelity. Extend procedural base skins, remaining lazer widgets, live PP and avatar support.
- [ ] Validate converted beatmap patterns against each client and verify HUD typography at non-default UI scales.

### GPU work in order

- [ ] Verify per-window `monitor-refresh` replay pacing on a mixed-refresh Windows desktop in both Tauri hosts.
- [ ] **Replay Viewer measurements.** Profile one, four and ten visible windows with different difficulties and skin sizes. Measure actual GPU engine usage, p95 frame time, missed frames, memory, seek latency and drift. Compare Canvas only with Automatic under the same workload before moving more drawing to the GPU. Keep a fallback, suspend hidden rendering and check visual parity before adopting it.
- [ ] **Optimize every Replay Viewer renderer across Slint and Tauri.** Inventory the paths each build actually uses, including Slint software, Rust CPU raster, Tauri Canvas 2D, WebGL/WebGL2, browser WebGPU and native wgpu backends. Include fallback and device-loss recovery. Distinguish released and experimental paths.
  - [ ] Reduce the age of synchronized grid samples at 960 × 455 and 960 × 540. Measure the slowest worker and WebView2 presentation under matched load. Keep p99 gaps and queued latency visible when tuning the number of frames in flight.
  - [ ] Identify shared work beyond wgpu first. Trace chart and replay parsing, visible-object selection, judgment and HUD updates, skin decoding, atlas uploads, geometry caches, audio sync and multi-view scheduling. Optimize common code once and verify both hosts on the same revision. Track host-specific work separately.
  - [ ] Profile and optimize each path at full quality in all four rulesets. Compare VSync and uncapped playback where available with real lazer and stable skins, dense maps, solo, linked grid and larger rosters. Capture CPU/GPU time, memory, p99 and worst gaps, missed refresh budgets, sync and matched screenshots. Reject changes that drop objects, lose UI or compromise fallback.
- [ ] **Interest-point maps next.** Evaluate GPU instancing and culling for Score Map and Beatmap Explorer with the same library, pan and zoom route. Keep text, picking and node placement stable. Compare frame times, upload cost, memory and power on integrated and discrete GPUs.

### Playback and comparison

- [ ] Add a lazer-style analysis cursor to single playback. In a pop-out comparison overlay of several standard replays on one map, tint each analysis cursor to the player's color. Test with five players. Exclude four-replay grids.
- [ ] Make the main single-player timeline a difficulty graph over time. Preserve seeking and timing markers. The single-player expand arrow should enter true fullscreen and restore the previous window state on exit.
- [ ] Add a remembered **Show timeline in fullscreen** option for solo playback. Use an original compact difficulty graph with elapsed and total time, play/pause, seek, volume and speed. Keep this overlay out of four-replay grids.

## Tournament Client

- [ ] Evaluate confirmed warmups and local results export. Verify native capture on shipping platforms before release.

### Lobby and match setup

- [ ] Rehearse live referee permissions, disconnection and recovery on lazer. Stable commands currently require sending the prepared text in osu! or IRC.
- [ ] Create password-protected multiplayer lobbies for both osu!stable and osu!lazer.
- [ ] Resolve the lobby beatmap automatically to installed audio and artwork.
- [ ] Provide dashboard controls for common lobby commands, including invitations, team and slot assignments, ready checks and starting the match.
- [ ] Add one-click buttons for common tournament timer presets and a **Custom timer** control to enter a duration and start the countdown in the lobby.
- [ ] Show the same groups on the lobby dashboard. Click a beatmap to set it as the active lobby map without typing a command or copying an ID.
- [ ] Save, export and import named tournament configurations with all maps, best-of rules, skin and broadcast layouts. Keep match results and draft progress separate so the setup can be reused for a new series.
- [ ] Let operators reopen a saved configuration or automatically load the last one when Tournament Client opens after a Toolbox restart.

### Live spectating

- [ ] Validate live stable and lazer matches across machines. Investigate a supported game-native frame source for exact cursor, judgement and other ruleset support. Add direct audio and synchronization controls.
- [ ] Rehearse a live tournament with ten real feeds. Check capture load, audio isolation, window minimization and drift. Evaluate individual feed delay and a shared scene delay.
- [ ] Apply one operator-selected skin across all spectator clients.

### Broadcast and stream controls

- [ ] Add post-game scenes to the same output. Keep the private preview and explicit take-live step.
- [ ] Add configurable visual transitions between gameplay, mappool and post-game screens.
- [ ] Explore an original post-game stats screen with the map result, player performance and updated series score.
- [ ] Add font controls and import/export for custom stream layout files.

## Planned apps

### Beatmap Sync

- [ ] Build a unified Tauri app inspired by [osu-sync](https://github.com/Finesssee/osu-sync). Compare stable and lazer from the [shared catalog](docs/beatmap-catalog.md), choose either direction or both, and preview missing, duplicate and conflicting revisions before copying. Show file counts, space needed, progress and retryable failures. Keep collection transfer optional and reuse Collection Manager.
- [ ] Start with a read-only plan. Validate supported import paths, cancellation, backups and recovery before enabling writes. Use the [shared .osz writer](BACKEND.md#building-osz-archives) and measure transfer time and memory on representative mapsets against the [synthetic comparison](docs/osu-sync-comparison.md).

### PP Counter

- [ ] Run [tosu](https://github.com/tosuapp/tosu) as an independently maintained companion. Detect existing installs and running instances, check upstream releases and offer updates without vendoring the codebase. Show status and open the running companion’s dashboard in the system browser or a separate isolated Tauri window.
- [ ] Research tosu and StreamCompanion overlay galleries, compatibility, redistribution terms and attribution. Ship a varied starter selection where permitted. Include previews, browsing, installation and a link to discover more overlays.
- [ ] Offer a movable borderless native overlay window. Include an optional right-click Always on top toggle.
- [ ] Give [JKPS](https://github.com/Tonetfal/JKPS) a sidebar page with launch, close, theme selection and previews. Verify licensing and retain notices for any adapted code or assets.
- [ ] Explore converting the look of a tosu overlay into osu!lazer skin elements. Preserve layout, colors and typography where supported. Preview what can be converted and flag unsupported visuals or live behavior so players can use a partial result.

### PP Recommender

- [ ] Research a Tillerino-style pool of PP maps and a repeatable way to populate and refresh it. Recommend difficulties using the player's public top plays. Show expected PP under explicit accuracy, combo, miss and mod assumptions.
- [ ] Use the installed library and classifier when available. Offer an installed-only filter and **Open in osu!** for the recommended difficulty.

### Stats Signature

- [ ] Match the options, preview and export behavior of [osu! stats signature](https://osu-sig.s23.moe/) using the [upstream project](https://github.com/solstice23/osu-stats-signature). Verify the license and asset terms, retain notices, record the upstream revision and provide a repeatable update check for future agents.

### Mapping tools

- [ ] Inventory [Mapping Tools](https://github.com/OliBomby/Mapping_Tools), verify licensing and scope a Rust equivalent. Reuse existing beatmap parsing and editing capabilities, compare results on fixtures and support preview, backups and undo.

## Delivery

### Native Slint migration

- [ ] Close the [app and host gaps](docs/slint-coverage.md) against the [approved release](docs/slint-port.md). Check real side effects, accessibility, keyboard input and restart behavior in both hosts.
- [ ] Capture paired release and native workflows in a disposable Windows environment. Keep private screenshots outside Git.
- [ ] Validate sustained linked playback, judgment accuracy, skin assets and device audio across rulesets before signing off.

### Additional programs and distribution

- [ ] Test live authentication and credential rotation across two processes with a disposable account. Measure aggregate request pacing and coordinate quotas before enabling simultaneous bulk requests.
- [ ] Redesign the Toolbox launcher for a large program catalog. Review navigation, quick search, favorites and recent programs with three mockups before choosing a layout.
- [ ] Consider practice tools as an independent app. Validate demand separately.
- [ ] Add shared preferences and module management when real workflows require them. Preserve program-specific databases by default. Integrate features directly without launching separate executables.
- [ ] Establish independent and full-suite release workflows. Test Windows and Linux package formats and macOS signing and notarization. Plan signed updates, rollback and opt-in channels.
- [ ] Keep the original Go apps available while their approved migrations are verified.

### Experiments after parity

- [ ] Compare the existing Slint frontend against the same Svelte/Tauri workflow and existing egui/Nuklear experiments. Measure startup, idle memory, 20,000 maps, filtering, charts, accessibility and development effort.
- [ ] Trial a command palette when the catalog grows. Measure time to find an unfamiliar tool.
- [ ] For a web edition, share the feature packages with a static SvelteKit host. Run Rust/WASM in workers with local file selection and IndexedDB. Test native/browser output parity before publishing. Keep accounts and sync optional.
