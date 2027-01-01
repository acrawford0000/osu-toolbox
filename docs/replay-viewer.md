# Replay Viewer

## Slint playback

In **Search replays**, choose **Open score link** to request a replay through the shared osu! connection. This uses an exact installed beatmap and the same no-mod restrictions as local playback. Cancel returns to the current results immediately. A request already sent can finish in the background, but its result is discarded. Only one download runs at a time.

In the native viewer, choose **Search replays** in the sidebar. Filter by player, mode and game client, then choose a recording to watch. **Open replay** loads a local file. Select **Auto only** to browse installed maps or open a beatmap file. **Skins** and **Change skins** both open installed skins and the folder controls.

Use **Include Auto maps** to mix recordings and installed beatmaps. Select all players and all recording sources to enable it. **Filters** includes collection, score history or exported files, [mod boxes](search.md#mod-filters) and played difficulty. Use the arrow next to **Sort by** to reverse the order. Map stats describe the base difficulty. A rating beside a recording uses its mods when a verified calculation is available.

**Add to copy** saves the difficulty to a new or existing Toolbox copy. Adding the same difficulty again preserves both entries. If another window has changed the copy, reopen the picker to choose the latest version. Native playback currently requires a recording with frames, no mods and normal speed.

For a single osu!standard replay, **Watch Auto** switches to the automatic play at the current time. Press **V** to switch back. If the two plays end at different times the position stops at the end of the shorter play.

Use **Compare** to choose a matching recording for another track from search, an .osr file or an official score link. The target slot appears in the picker heading. The beatmap revision and mode must match the main play. The first added track opens the grid. Adding a track during Auto preview restores your original recording for comparison. Open **Linked windows** to select a track, preview its replay, choose a skin, replace a secondary recording with Auto or open and close the grid. **Side by side** shows A and B, and **Four games** adds C and D. Switching the layout or closing the grid keeps the tracks. Viewer, Linked windows and All inputs share playback and keyboard shortcuts. The preview shows recorded final accuracy when available, and each input clock includes its track offset. The hitsound level applies to the session. Use **All inputs** to check live key states. **Local files** holds a separate draft comparison with signed offsets. **Open audio** and **Compare files** are also on Linked windows.

Select **Set A** and **Set B** or press **[** and **]** to mark the interval. Press **L** to start or stop looping. On narrower screens scroll below the timeline for the event inspector and input history. Use **Full screen** on the solo playfield to expand the replay. **Exit full screen** or **Escape** restores your previous view, including an already-fullscreen Toolbox window. **F11** toggles the whole window independently. **Escape** also closes viewer options.

In **Viewer options**, turn on **Show timeline in fullscreen** to keep a small graph below the solo playfield with elapsed and total time, play/pause, seeking, speed and volume. The choice persists across sessions and starts off. Your normal timeline returns to its previous collapsed or expanded state on exit. The four-player grid keeps its own controls.

For osu!taiko, **Viewer options → Display → Flying notes** remembers whether successful hits fly upward in renderers that support this effect. It starts enabled. It does not change judgements, input timing or misses.

If your taiko skin includes two note faces, the faces alternate every beat from 50 combo and every half beat from 150 combo. Each note follows the tempo where it starts. Notes on opposite sides of a tempo change can show different faces at the same time, even with constant scroll speed.

## Toolbox copies

Open **Search replays → Filters → Collection** and select a saved version under **Toolbox copies**. Use the list-plus button beside Collection to create an empty copy. Choose **Add to copy** on a recording or Auto result to append the exact revision, including a repeat, or start a copy with that difficulty.

The same exact revisions restrict recordings and Auto before paging. Mapset comparisons intersect the copy with the chosen set. Missing and duplicate entries stay in [Collection Manager](collection-manager.md). Returning to the window refreshes available versions. Choose a newer version explicitly to change the filter. A conflicting save requires reloading the choices and confirming the destination again. Game collections and playback stay separate.

## Approved session design

The user selected all three [session studies](replay-viewer-design/session/A.png). Open on **A**, keeping the basic viewer and inspector for a single play. Use [B](replay-viewer-design/session/B.png) to manage linked windows and [C](replay-viewer-design/session/C.png) for the shared replay picker. The workflow and component reviews favored reusing the full search controls with an explicit destination. Preserve the original split, overlay, drop confirmation, Auto, player colors, independent controls and waveform alignment. Viewer options finishes the header. File opening belongs in Search. Omit health when absent.

Each play retains its own skin, letter and timing. Prefer separate windows across modes, allow a [main split](replay-viewer-design/session/Mixed.png) and a [paired Taiko window with remote inputs](replay-viewer-design/session/Taiko.png). Each window chooses which inputs to show. Include [map stats](replay-viewer-design/session/Search.png) and filter by player before paging. Check sync with actual recordings before evaluating GPU optimizations.

## Original viewer design

The user chose [A](replay-viewer-design/A.png) as the default, [B](replay-viewer-design/B.png) when the event inspector closes and [C](replay-viewer-design/C.png) for comparisons. They also requested two simultaneous cursors with independent colors. Use one map clock. Each attempt needs its own verified difficulty. Keep one song playing. Each linked window has its own hitsound gain. Preserve the current replay and position on a comparison failure.

The [design review and parser assessment](replay-viewer-design/Plan.md) records proposals and acceptance checks at selection time. The UI workflow review called for direct Watch replay access and a keyboard-accessible seek control independent of event selection. Component review identified the shared shell and media controls. Project and visual review led to a clear second replay picker in C. The feature review called for distinct identities even when both colors match and a clear separation between recorded inputs and estimated outcomes.

## Watching a play

- In Toolbox, open **Play details** from a result or a Score Map selection. Choose **View Replay** for a local recording. If a file is missing, use **Check online** to verify availability first. Mouse Back restores the play details and selection. **Back to scores** returns to the app that opened the replay, including after a visit to a Viewer tab. Export and download are separate actions.
- In either viewer, drop one `.osr`, use **Open replay**, choose a local play under **Search replays**, or paste an official osu! score link. Only the online option needs the shared osu! connection. Availability depends on the score and server access.
- If the matching map is missing, choose its `.osu` or `.osz` using **Locate beatmap**. This reads the exact revision without installing or extracting the set. Missing music leaves visual playback available.
- Use **Change skins** or open **Skins** to search by name or author. Four **Simplified** options are available here too. The viewer pauses at the current position while browsing. Choose an installed skin, import an `.osk` or choose a skin folder. You can also drop a skin file or folder in the viewer and confirm **Apply skin**. The viewer remembers the last selection per mode locally. A last-mode preference restores the initial label before a new recording loads. The basic viewer keeps the selected custom skin. Linked comparisons can retain additional decoded skins until the plays are removed. Installed selections retain the opaque skin ID and client in the same IndexedDB entry as the preview files. Older caches and loose archives have no known installation. Select an installed copy again to establish its origin. See the [Skin Studio handoff](skin-studio/README.md).
- In a linked skin picker, search by name or author and choose a game client. Reopen another slot in the same window to reuse both filters. Escape cancels a choice.

## Filter recordings in Toolbox

Under **More mods**, choose individual [lazer Fun mods](search.md#mod-filters) such as BR or AD. Combining two choices requires both on one recording. An export without known mods cannot match a mod filter.

Open **Search replays → Filters**. The panel opens below the search controls. Edit Stars, AR, OD, CS or HP there or combine them with words, for example `glass ar>10 stars>=5`. The same [played difficulty rules](search.md#search-played-difficulty-in-toolbox) apply when comparing recordings and choosing one in Skin Studio. Auto maps drop out of mixed results while a played comparison or mod selection is active. Clear these filters to restore the previous Auto choice. A replay with no verified star rating remains searchable by name.

Choose **Auto only** to apply the same comparisons to native base values without mods. Clear any player, recording source or mod selection first. With `ar>10`, a recording played at increased speed can match even when the original map does not. **Recordings** opens an independent search on that revision. **Back to beatmaps** restores the base query and page. **Four-mode demo** checks each native difficulty against the base comparisons before grouping songs. Narrow numeric demo searches to 100 matching difficulties or fewer so discovery needs only one catalog scan. If values are missing, choose [Index base difficulty](beatmap-explorer.md#search-base-difficulty) in Beatmap Explorer and repeat the search.

## Previewing installed beatmaps

Open **Search replays** and check **Include Auto maps**, or use **Auto only** to hide recordings. The same field now searches title, artist, mapper, difficulty and checksum. Choose a client, native mode or collection. Each row is one installed revision, even when several installations contain it. **Recordings** narrows the play search to that exact revision. **Watch Auto** works without any recorded plays. If the catalog is empty, register folders in Global Settings, then choose **Refresh beatmaps**. This refreshes the shared catalog without requiring a score import.

The [shared search controls](../packages/ui/src/components/LibrarySearch.svelte) also serve the music browser. Replay Viewer keeps the last query, filters, page, selected action and bounded results in memory while navigating. It checks for changes on return. **Reset filters** starts over. Compare keeps independent search filters. Search opens with the text selected. Back can restore the originating result. A collection is an ID and revision pair, independent of the client selector. Changing it does not change the music queue.

On dense standard maps the viewer draws overlapping circles in chart order, including when more than 512 objects share the display window. Input history shows the full four seconds of standard Auto holds. Simultaneous press and release events with zero duration have no bar width.

The native command `viewer_beatmap` rechecks the live, authorized bytes via `Profile::beatmap_bytes` and decodes the native mode with the existing size and cancellation limits. [Auto](../modules/replay-viewer/src/auto.ts) builds a temporary input stream for the usual scrubbing, loops, bookmarks, audio and skin renderer. No score, replay file, user identity or judgement history is created. **Compare with Auto** adds a generated B if B is empty. **Watch Auto** or **V** replaces the primary inputs in place. **Return to replay** restores the recording. The inspector offers the same switch for B. The generated input stream follows the effective ruleset, fixed rate, mirror, difficulty and visibility flags. It keeps no player identity, recorded health or score. Unsupported random geometry and dynamic clocks disable the switch. Converted objects remain approximate.

Changing inputs keeps the current map time, play state, speed, skin, bookmarks and any loop that fits. If the recording is shorter and nothing else covers the playhead, the viewer pauses on the last frame and explains the change. Returning to a longer attempt is possible without reloading the song. The inspector shows objects for direct seeking.

Our motion is a visual approximation. It follows the viewer's stacking, slider paths and reversals, spins, drum hands and rolls, catcher movement, lane chords and hold releases. Sustained motion has a fixed sample budget independent of duration. It does not simulate every ruleset judgement, convert a map to another mode or reproduce the official cursor interpolation exactly. Reference implementations for future comparisons are [standard](https://github.com/ppy/osu/blob/master/osu.Game.Rulesets.Osu/Replays/OsuAutoGenerator.cs), [taiko](https://github.com/ppy/osu/blob/master/osu.Game.Rulesets.Taiko/Replays/TaikoAutoGenerator.cs), [catch](https://github.com/ppy/osu/blob/master/osu.Game.Rulesets.Catch/Replays/CatchAutoGenerator.cs) and [mania](https://github.com/ppy/osu/blob/master/osu.Game.Rulesets.Mania/Replays/ManiaAutoGenerator.cs).

## One grid window

1. Load a recording or Auto, then open **Linked windows** in the sidebar. Choose **Side by side** or **Four games** and select **Open replay grid**. Existing plays are reused, preferring distinct modes. One grid uses one of the ten preview windows.
2. Choose an existing play for each tile or search directly from the main window. Selecting a play already in another tile swaps positions. Use the skin picker, player color, hitsound level and **Align audio** in the main window. A supplies music and the shared clock. Each play has one skin and one hitsound level across its views. Extra recordings loaded straight into a grid are released when no grid references them.
3. In **Grid options**, choose skins, input lights, timelines and colors. Dock inputs below the games or on either side. Hiding a player's inputs leaves gameplay running. Docked games use equal, touching 16:9 canvases. In **Four games**, set **Input position** to **Float** to fill the available area with four equal views. Each game keeps its proportions as you resize the window. **F11** or **Alt+Enter** toggles the focused window. In grid fullscreen the controls disappear and inputs stay visible. Use Space or the main transport to pause.
4. Click a mania tile (or Tab to it) and press **F3/F4** or **Ctrl+−/+** to adjust that tile. **Grid options** also has a slider and number field for each mania tile. **Reset** follows recorded speed changes again, falling back to 8 when absent. The four positions keep independent overrides when switching layouts.
5. Open **Viewer options** inside the grid for display controls and, with any taiko tile, timeline order and recorded input layout. **Follow main viewer** clears these window overrides. Tile speeds and grid input colors stay independent.
6. In **Compare**, select a pair and choose **Pop out comparison**. You can also choose **Compare** from the grid layout menu. Two taiko lanes share one 16:9 canvas. Two standard recordings of the same map revision share one playfield with independently colored cursors. Other combinations keep separate views. Switch back to **Side by side** or **Four games** to see individual playfields again.
7. Choose **Grid options → Input position → Beside each game** for left and right readouts. Top and bottom positions follow the games, even with hidden inputs. Choose **Float** to keep the full play area. Drag each panel anywhere over the grid or focus it and use the arrow keys (Shift for larger steps). Positions stay with tile numbers across layout changes. Reopening a grid restores the last saved positions and input choices, including visibility and taiko overrides by play letter. In **Viewer options**, choose a default taiko order and layout or adjust them under each player's letter and name. Each override follows that play when swapping tiles in this grid.
8. The grid receives new maps and skins on changes and interpolates the main clock between corrections. The two-view layout remembers hidden slots when you switch back. Different songs can share transport but a single offset cannot correct different arrangements.

Each independent grid tile uses a dedicated rendering worker when available. The grid samples one shared clock, keeps only the latest waiting frame per tile and presents completed images independently. A slow tile can skip intermediate frames. Pausing or jumping to another section discards obsolete worker frames. Routine clock updates keep the next scheduled draw, and resuming a hidden window refreshes that window independently. Combined overlays and stacked comparisons share one canvas on the window thread. If workers or offscreen rendering fail, the affected tile falls back to the window thread. Worker startup and separate image caches can increase initial latency and memory. The performance overlay’s FPS measures window callbacks. Use draws per second to check completed tile updates as well.

## Finding recordings

In Slint, press `/` to focus the library search. Under **Replays**, choose **Filters** for the mode, sort order and [play filters shared with Replay Manager](replay-manager.md#native-search-and-results). The results show the verified star rating after mods and calculated PP. A dash means unavailable. The library checks a limited number of recordings per page. If a batch has no matches and **Next** is available, continue to check more recordings. Beatmap and skin searches ignore the replay filters.

The player picker groups casing and accounts before filtering and paging. It also reads local **Score Explorer → Player names** links from the same host profile. These display groups preserve original replay metadata and do not combine an export with its score-history entry. Separate installations of standalone apps can have their own web storage.

**Score history** opens recordings retained by the game without requiring a manual export. **Exported files** can include the same play. Both views show raw score, accuracy, judgements and maximum combo when available. PP and stars come from the imported play under the current calculator. Search never runs a PP batch. A zero is a result. **Unavailable** means the data is missing or the calculation no longer matches.

For exports, the indexed timestamp lookup checks at most 32 candidates against the exact map revision, mode, recorded name, play time, mods, score, combo and mode-specific judgement counts. Only an unambiguous matching play supplies cached results. An unmatched export can still show accuracy derived from its header when the format supports it. The viewer loads backgrounds by revision for visible results, shares repeated artwork and releases unused image URLs. A separate queue loads [base stats](beatmap-catalog.md#shared-difficulty-previews) for up to 16 near-visible revisions per request. Returning to a card displays recent stats while checking the current inventory. The 128-entry preview history clears on refresh. Each card applies the attempt’s fixed rate and difficulty mods after reading the shared base revision. Stats show one decimal and stars show two. Cards use the selected score calculation for stars. Playback can also calculate missing stars from the exact chart and replay settings. Variable speeds and unavailable conversions cannot supply a single adjusted stat line.

History text search builds a per-profile index of folded metadata as rows are first examined. It keeps up to 200,000 rows and 32 MiB of text plus index overhead. Changed SQLite observer versions invalidate the index. A miss always uses the same literal matching rules for aliases, legacy mods and titles.

Search results show the final recorded judgements and **Highest combo** before a recording opens. That combo is the longest streak the player achieved. The mode-specific grade order comes from the same `hitCounts` projection as Score Explorer, including MAX and 200 in mania and separate tiny droplet misses in Catch. In [taiko](https://osu.ppy.sh/wiki/en/Gameplay/Judgement/osu%21taiko) the legacy `n100` field counts OK judgements, displayed as 150. The automatic second replay list, comparison search and map-specific recording list use those same totals. History reads the saved score. Local exports use the bounded `.osr` header without decompressing input frames. The legacy header counters are 16-bit and omit extra lazer statistics such as slider tails. Playback estimates never replace these counts in search.

The viewer and the **Search replays** sidebar entry share the search form. Press **/** to focus it. Search song or artist names, difficulties, players, mod abbreviations, dates or exported filenames. Filter by player, game client, collection, recording type and mode. Player selection and recording-only sources exclude Auto. The player list is bounded at 8,192 names. It can omit export-only names on very large profiles. Comparison search uses the same controls and shows the destination on each action. The quick list stays on the current difficulty. Opening a search result rechecks its source before decoding.

- **Score history** uses the shared import. Scan in Score Explorer after adding folders in Global Settings or when stable `Data/r` or lazer's linked recordings are out of date. Search evaluates the whole history before paging through matching files. Each request can examine 256 candidates and show up to 24 results. Continue past missing recordings with **Next**.
- **Exported files** checks the configured stable `Replays` and lazer `exports` folders independently, without a score import. The first inventory runs in the background. Refresh after exporting, renaming or replacing files. File counts, header reads and retained metadata are bounded. The viewer reports incomplete inventories.
- **All recordings** sorts exported files together with imported scores. While the first inventory runs, you can already use the score history. When the inventory or underlying ranking changes, browsing returns to page one. The same play can exist as a separate exported file and a history entry.

**Sort by** orders the whole filtered search before paging. Newest played uses the UTC time of the play. Choose PP, misses, accuracy, highest combo, raw score or stars and use the arrow to reverse direction. Misses start low and other metrics start high. Missing values always follow verified ones, including zero. Ties use newest play and stable references within the snapshot. A raw score uses the recorded scoring system, so values can differ across clients. PP and stars use the same selected calculator and validated input as the cards. Changing sort resets the page and preserves filters. The selection stays with each search during the session and **Reset filters** restores newest played. Beatmap-only browsing hides the sort until you open recordings.

Use `ReplayScope.order` with `Profile::search_scoped_replays`. Date search uses the indexed UTC prefix through the last complete second. Other orders reuse one profile-local ranking of up to 250,000 identifiers, keyed by the database observer, inventory, membership digest and filter. File checks still apply on every page. Never page by displayed count or sort a returned page in isolation.

- The same [drop prompt](../modules/replay-viewer/src/DropPrompt.svelte) handles Studio and Replay Viewer in the main window. A single dropped recording opens a confirmation naming the file and destination. **Cancel** and Escape revoke the offer. New offers replace older ones. They expire after a minute. Only the native process holds the path.

## Preview performance and library settings

### Per-monitor pacing in Tauri

On Windows each replay window uses the refresh rate of its current monitor while Unlimited FPS is off. Moving a window updates its target. All tiles in a grid share a single drawing schedule. The audio clock, playback speed and linked offsets stay independent of those schedules. If the rate is unavailable, the viewer follows the browser animation callbacks. Mixed refresh rates can still produce uneven callback gaps.

### Unlimited FPS in Tauri

**Viewer options → Display → Unlimited FPS** is off by default. Turn it on to
measure how fast the viewer can render between display refreshes. It can use
more GPU power and memory. The viewer remembers your choice. Linked views
follow the host, with a local override in the grid’s **Viewer options**. Playback speed, audio,
offsets and seeking still follow the original transport.

The **Performance overlay** separates three rates.

- **FPS · render complete** counts returned worker frames for one playfield.
  **FPS · grid complete** counts a set only when every participating tile
  returns the same clock sample with its own chart offset.
- **FPS · rAF** counts browser animation callbacks. The viewer presents the
  newest complete set on a callback. The monitor may scan out fewer images.
- **draws/s** counts individual canvas draws, including work across tiles.

Only independent, recorded or Auto playfields use Unlimited FPS. Combined
views, live feeds and unsupported workers retain refresh-synced rendering.
If a worker fails, toggle the option off and on to retry. Completion rates
disappear when sampling stops. In this build, supported single and four-view
standard WebGPU layouts use a worker with two sets in flight. The grid
shares a single submission across four independent skins. Each tile keeps
its own clock offset, animation settings, input and HUD. Mixed grids or
incompatible settings retain independent tile workers. Only the newest
complete set waits for display. Seeking invalidates earlier samples.

On WebGPU the worker waits for the playfield queue and transfers the composed
bitmap including the HUD. This does not measure final HUD compositing or
monitor scanout. Compatibility paths without a usable queue perform a
synchronous pixel read before transferring a bitmap, which may reduce throughput.
Use the active renderer label when comparing results. A 360 Hz budget is
2.78 ms per frame and a 480 Hz budget is 2.08 ms. Check slow frames and
completion gaps as well as the average before drawing conclusions.

**Skins** shares [session filters](../modules/replay-viewer/src/library.svelte.ts) with the Studio library pattern. Each app owns an independent instance. Returning restores the query, client, page and page size. The selector beside pagination starts at 36 and goes up to 100. The selected skin and the render resolution are longer-lived preferences.

Replay Viewer and Skin Studio share display controls and save independent preferences for audio levels, dim, quality, renderer, cursor size, trails and the mania speed override. In **Viewer options → Display**, set **Render quality** to 100%, 75% or 50%. The [canvas observer](../modules/replay-viewer/src/render-size.ts) scales the backing dimensions after accounting for the display pixel ratio. CSS geometry, time, hit locations and the Editor’s logical coordinates are independent of the quality setting. Linked windows follow the owner’s setting. Clock corrections replace pending animation frames, and hidden replicas receive a fresh snapshot on resume. The host still controls their requested audio.

**Renderer** defaults to Automatic. In desktop builds with GPU support, Automatic tries WebGPU first and then WebGL 2. Each grid tile selects a renderer independently. The desktop GPU paths support unmodded recordings, Auto and common mods such as Hidden, Flashlight, Hard Rock, Easy, Double Time and Half Time. Standard uses the same stacking, circle size and approach timing as Canvas. Mania follows the recorded scroll speed or your speed override, including Mirror and Constant Speed. Catch uses the same converted fruit positions and plate contacts as Canvas. The viewer draws skin feedback such as mania lighting, combo and judgements over the playfield. Comparison overlays, live previews and unsupported mod combinations can still use Canvas. Wait for the performance overlay to refresh after switching renderers.

The classic Canvas renderer opens a WebGL 2 context on demand. It prepares tinted sprites, mania lighting and supported slider bodies for the Canvas 2D compositor. The slider cache normally holds up to 64 layers or 8 million pixels. During dense patterns it can grow to 128 layers or 20 million pixels per renderer to avoid rebuilding visible tracks. It drops older layers as the pattern clears. When a draw needs no new slider bodies, the renderer can prepare one upcoming body. It normally looks 300 ms ahead. For overlapping sliders it can check up to 40 upcoming objects within eight seconds of the visibility window, including the start of the next group when the screen is crowded. For dense groups, Automatic can draw several prepared slider bodies from one texture. A fixed drawing surface avoids repeated WebGL resizes during the transition. If a texture is unavailable, the renderer can still draw the individual bodies.

Identical slider-ball frames share tinted artwork while keeping their original animation timing. On spare draws, the renderer can prepare one tint at a time for small animations. The renderer copies repeated tints into Canvas 2D once and skips fully transparent single-pixel sprites. The sprite cache holds up to 8 million pixels per renderer. Short slider paths with identical geometry, transforms and colors share prepared artwork within a renderer. Each slider retains its own opacity, draw order, timing and judgements. A software adapter, context loss or an unsupported effect falls back to Canvas. **Canvas 2D** disables the custom WebGL layers. The runtime can still accelerate its canvas. The status describes the rendering path, not measured GPU use or a frame rate guarantee.

To verify performance, compare a fixed replay, window size, skin set and play interval. Measure actual backing pixels and frame submissions in the host and children, including paused playback. Check the WebView2 GPU diagnostics for the current machine. Canvas acceleration depends on the runtime and driver. A smaller canvas reduces raster work and does not imply a proportional CPU or frame rate improvement.

## Skin coverage

The [lazer skin model](https://github.com/ppy/osu/blob/master/osu.Game/Skinning/SkinInfo.cs) links installed skins to their hashed assets. The viewer discovers these from a private Realm snapshot and checks the content before use. Stable skin folders, installed lazer skins, archives and dropped folders use the same bounded asset checks. The viewer reads `skin.ini`, `skininfo.json`, `MainHUDComponents.json` and `Playfield.json`, including [ruleset-specific layouts](https://github.com/ppy/osu/blob/master/osu.Game/Skinning/SkinLayoutInfo.cs), nested sprites and common counters. When a skin supplies its own HUD, full screen gives it the full playfield. Move to the bottom or use Tab for controls. Escape returns to the workspace.

A legacy skin with no saved HUD gets [lazer’s legacy defaults](https://github.com/ppy/osu/blob/master/osu.Game/Skinning/LegacySkin.cs). An explicitly empty layout stays empty. The loader reserves room for complete frame sequences before upgrading to high-resolution textures. It skips unused menu and skip-button animations, and can use the standard-density sequence if its high-resolution version would exceed the 32 megapixel decoded image budget. A single oversized optional image or sample triggers a warning. Archive limits and installed-file integrity checks still apply.

The viewer supports numbered frame animations, high-resolution variants, common legacy prefixes, mania key layouts and taiko drum samples. For taiko it uses the [native note dimensions](https://github.com/ppy/osu/blob/master/osu.Game.Rulesets.Taiko/Objects/TaikoHitObject.cs) and [timing meter orientation](https://github.com/ppy/osu/blob/master/osu.Game/Screens/Play/HUD/HitErrorMeters/BarHitErrorMeter.cs). Avatar photos, arbitrary custom drawables and exact procedural base skin effects remain unavailable. The life bar follows a simulated gauge, including when the recording has no health samples. See **Skins** for fallback notices.

## Reading the playback HUD

The default HUD identifies the recorded stable or lazer format and labels emulated playback. In **Inspector**, each attempt uses its own chart clock and difficulty. Both the main inspector and **Pop out event inspector** show each recording’s format, **Recorded final** from the replay header and a separate **Simulated** total when available. **No recorded PP** means the header has no usable PP result. An explicit zero remains 0.0 pp. The simulated score, live accuracy, current combo and **≈ pp** use inferred events. Zero simulated HP does not establish when the original play ended. The inspector labels a failure only when the recording explicitly reports it.

Imported layouts can show the [current, maximum or minimum achievable accuracy](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game/Screens/Play/HUD/GameplayAccuracyCounter.cs). Maximum assumes full credit on every remaining judgement and minimum assumes no further credit. Both use the [full chart denominator](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game/Rulesets/Scoring/ScoreProcessor.cs#L356-L358) even if the recording ends early. Projections show a dash when the timeline or maximum is unavailable or the recording starts after the first object. In standard, lazer counts slider ticks and tails toward accuracy. Classic uses a separate tail tick alongside its slider grade. Stable grades the whole slider.

**Rank display** estimates the current letter grade from the recording’s client and ruleset. [Stable standard and taiko](https://osu.ppy.sh/wiki/en/Gameplay/Grade) use the share of top judgements. In lazer, a miss rules out S or SS in [standard](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game.Rulesets.Osu/Scoring/OsuScoreProcessor.cs#L17-L29) and [taiko](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game.Rulesets.Taiko/Scoring/TaikoScoreProcessor.cs#L35-L47). [Catch](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game.Rulesets.Catch/Scoring/CatchScoreProcessor.cs#L12-L16) has its own cutoffs. In [lazer mania](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game.Rulesets.Mania/Scoring/ManiaScoreProcessor.cs#L56-L70), a mix of only 300s and MAX still earns SS.

**Check online** looks up the current beatmap status on osu! by exact revision. An unknown status means the viewer has no verified result. A successful check updates all session attempts on that revision, including later comparisons and the detached inspector. A different difficulty needs its own check even when it shares the same audio. A missing or failed lookup shows **Status unavailable** in the default HUD and lets you retry during playback. Imported layouts can display the result through **Beatmap attribute → Ranked Status**.

On desktop, **≈ pp** follows the calculated portion of the play. The [Rust calculator](../crates/osu-replay/src/performance.rs) checks the map again and uses gradual rosu-pp 4.0.1 with the replay's fixed speed, supported mods and scoring version. [Judgement summaries](../modules/replay-viewer/src/performance.ts) provide at most 4,096 prefixes per play. Sampling groups judgements at the same instant before thinning a dense recording, so a chord always updates as a whole. Seeking uses the last calculated prefix at or before that attempt's current time. A hold head, a release, a slider checkpoint or a tiny droplet can update the estimate without advancing to a new difficulty object. Pending mania releases receive no automatic credit. The calculator applies to all four native modes. Auto, unsupported settings, unavailable maps or incomplete analysis can leave PP unavailable. A recorded final PP value, when present, appears separately. These offline calculations can differ from server PP.

**Live UR** uses ten times the population standard deviation of successful timed judgements, including timed hold releases. The viewer converts offsets to real milliseconds at the recorded mod rate. Review speed has no effect. Until two timed hits are available the counter shows a dash. Catch has no timed inputs. The event list labels the full replay value separately. The score counter uses the simulated curve or the independent stable standard estimate, and shows a dash if neither is available.

### Skins in a mixed-mode grid

Choose a skin for each attempt in **Grid options**. New tracks restore the last choice for their own mode, including when you add a recording directly to an empty tile. Modes without a saved choice follow the main viewer. **Follow current skin** links the attempt to A for this session. A manual choice affects only that attempt and sets the default for the next recording in that mode. Another recording already on screen keeps its own choice. Up to four decoded mode preferences can stay in memory for the session.

## Player flags

Open **Viewer options → Player flag**. Choose A or B when comparing. **Get flag from osu!** requests the numeric account's public profile and verifies its ID before saving the country. It needs no API key. Subsequent playback works offline. **Refresh from osu!** updates the cached country on success. A manual country or **Hidden** remains selected until you choose **Automatic**. No requests are made for a list of search results.

The viewer uses the [recorded account ID](https://github.com/ppy/osu/pull/28119) or reliable matching score evidence. It never resolves a player solely by username. Confirm a suggestion from an older import with **Use account**, enter an ID yourself, or set a country just for that recording. **Unlink this recording** restores the recording's own choice. This only affects flags. Copies with identical identifying header fields share the recording preference. Auto has a separate preview setting.

The small shared `player-flags-v1.sqlite` file stores country codes, overrides and optional account links. Unidentified recordings use a digest of header fields. Bundled SVGs render the [lazer PlayerFlag layer](https://github.com/ppy/osu/blob/master/osu.Game/Screens/Play/HUD/PlayerFlag.cs) locally. A globe marks an unresolved country. Linked windows follow the main window. Profile pages, flag images from the network and replay frames are never stored in this file.

## Reviewing and comparing

In solo osu!standard playback, open **Viewer options** and turn on **Analysis cursor**. The ring follows the recorded cursor. Dots mark individual frames, × marks a left press and + marks a right press. Holding a button does not repeat the press mark. The path covers the last half second of chart time, capped at 192 frames. The marks show inputs and do not imply a hit. Turn the option off to restore the skin cursor and your trail setting.

To compare several paths, add recordings of the same standard difficulty with **Compare → Add replay**. Open **Pop out comparison** on a pair, or choose **Compare** in the [grid layout](#one-grid-window). Turn on **Analysis cursor** in that window’s **Viewer options**. The listed letters include all matching recordings in the session, including those playing in other windows. The two input panels still follow the selected pair. Change a player’s color in the main roster. Tags identify players even when colors match. Changing the grid layout resets this option. Auto, other revisions, split views and four-game grids have no analysis overlay.

Drag the timeline in either direction. A drag pauses hitsounds and resumes playback only if it was playing before. **Viewer options** includes an optional audio waveform, clock jump, music and hitsound levels, cursor trails, an editable 0–100% background dim level and a loop recorder. Select **Test hit** to check the current skin or fallback sound at the active gain. The recorded HD and FL badges above the playfield toggle their visuals for inspection without changing the score. Simplified playback draws estimated score, combo, accuracy and timing spread where supported. A saved skin can replace or omit these widgets. The main solo timeline shows relative difficulty over time on supported native charts. Peaks combine the relevant ruleset’s strain values at the recorded rate. Heights are relative to that chart’s peak, so they cannot be used to compare star ratings across songs. Object density remains available while the graph loads and for incompatible charts. Comparison and detached timelines retain their density or waveform view. The selected speed multiplies the recorded rate.

The timeline shows estimated misses with an X and slider or hold breaks with a warning triangle. Markers stay visible in the compact view. A dot means nearby events share a marker. Select it repeatedly to cycle through them. The inspector opens with both misses and breaks. Use **Misses**, **Breaks**, or **Hits** to focus the list. Select an event to seek or loop its section. The inspector shows the recorded miss total separately if it differs from the estimates.

Use the chevron to switch between the density or waveform plot and the compact progress bar. Compact view keeps the same range, shortcuts and loop limits. The preference is local. Choosing another plot in **Viewer options** expands the timeline. In Compare, each input channel has a single row covering four seconds, with A above B. Taiko always has four rows. Slot colors follow recordings on swap. Extra lanes expand the page.

| Shortcut        | Action                                                                                   |
| --------------- | ---------------------------------------------------------------------------------------- |
| Space           | Play or pause when focus is on the workspace                                             |
| Left or right   | Seek a second, or five with Shift. On the time slider, seek 10 ms or a second with Shift |
| Comma or period | Previous or next recorded timestamp                                                      |
| Home or End     | First or final instant                                                                   |
| M or Shift + M  | Next or previous estimated miss                                                          |
| E or Shift + E  | Next or previous estimated miss or break                                                 |
| [ and ]         | Set loop boundaries                                                                      |
| L               | Toggle the section loop                                                                  |
| B               | Save a bookmark for this map and mode                                                    |

Choose **Compare** for quick attempts on the current difficulty. **Search replays** opens the full picker. **Add replay** starts a separate window. The search icon beside a name replaces that letter. A is the main play and supplies the soundtrack. Starting a different primary replay clears the comparison session. Each additional letter can represent a recording or Auto. The folder and score-link actions remain available.

- **Placement** can choose the first compatible split, a separate window or a specific available play. For example, add Taiko B, Catch C and Mania D. In B choose **+ Split** or select **Split with B** in the picker for a second Taiko difficulty. Use **Pop out** to separate the second play. **Join** returns it to a free split. Closing a dedicated window removes its plays. A maximum of ten additional preview windows is shared with Skin Studio.
- In the main viewer, the four-second input history under the key lights shows hold lengths around the playhead. Hide or restore it under **Viewer options → Show input hold history in the main viewer**. The viewer remembers this setting. When the inspector is closed, the lanes follow the replay timeline. Compare keeps its paired lanes.
- Use the **Linked windows** sidebar page to manage groups, skins, offsets and hitsounds. **Inputs from** in a popout independently chooses any combination of session inputs. **All inputs** collects them on one page. The main comparison shows the selected group's inputs. **Show input lanes** reveals the detailed timeline when several windows are open.
- The [session controller](../modules/replay-viewer/src/session.svelte.ts) tracks plays separately from native window numbers. A pending detach reserves capacity before switching ownership. In [linked playback](../modules/replay-viewer/src/linked.svelte.ts), map and skin changes are sent separately from clock updates. Selected input rows are sampled in the host. Skin Studio shares the transport and preview components with its own session. It does not join Replay Viewer comparisons.

**Entire mapset** uses the shared catalog to search installed sibling difficulties by mode, including eligible exports and history within a selected collection. The filter resolves direct siblings before pagination. Without a published set, the current revision remains searchable. A file outside that search needs the same positive beatmap set ID for a different difficulty. This narrower search requires compatible fixed-rate playback, equal timing offsets and identical, nonempty song bytes. For other encodings or offsets, use **Across mapsets**. The native bridge checks one bounded track at a time and returns only a match flag. Re-encoded files can fail this check. Each field gets its own map objects, input analysis and Auto path. Swapping keeps the matched song running, updates artwork and switches the bookmark key. A rejected or cancelled selection preserves the current pair.

Same-revision comparisons check ruleset and playfield geometry. Both use map time. A controls speed, the main mix and the inspector estimates. The timeline extends to the later ending, including while B is hidden. Each recording stops providing inputs and hitsounds at its own last frame. Leaving Compare restores A's range. The inspector distinguishes unavailable simulated health from 0% HP.

- **Overlay** is the default for standard and catch. Standard uses the same round cursor and a 360 ms fading trail in each player's color. Letter labels stay visible when paths cross. Catch has two offset catchers with separate dash indicators. The skin HUD belongs to A.
- **Split view** stacks taiko lanes and places mania fields side by side by default. Mania always uses separate fields. Different standard difficulties start in split view and offer an experimental overlay. Adjust the divider, or use **Center** to restore equal space. Each field uses its own ruleset inputs, name, health and supported skin HUD. A single composited canvas also records both fields in an A–B clip. An ended field clears while the other plays.
- Input rows pair A and B by key. Colors follow the attempts on swap. For converted mania the viewer derives stage size using [lazer’s legacy converter](https://github.com/ppy/osu/blob/master/osu.Game.Rulesets.Mania/Beatmaps/ManiaBeatmapConverter.cs#L67-L103) and key modifiers. Matching the number of keys does not reproduce every generated pattern.
- For a mirror, expand **Linked windows** above the playfield and choose **Follow viewer**, A or B for each window. A slot keeps its letter when attempts swap. A dedicated B window remains visible when the main viewer hides B and follows the main view when B is removed. Each window can change its source and skin, adjust its own hitsounds or control the shared playhead. A B-only window uses B's inputs and hitsounds. All new windows start muted.

These choices combine [side-by-side replay review](https://osu.ppy.sh/community/forums/topics/2212932) with the [multi-cursor approach](https://github.com/Wieku/danser-go). Test different durations, missing health, fixed-rate differences, key counts, seek while paused, and B replacement in Toolbox. Use matching real recordings separately from synthetic regression tests. Keep user data outside the repository.

## Taiko motion and sound

The installed and simplified stages use one drum geometry. The simplified drum lights the tapped half, separates centre from rim strikes and uses red and blue note faces. The lane scales with the playfield and clamps extreme aspect ratios. Per-object speed uses the effective beat length, inherited velocity, difficulty and relevant mods. A roll inherits its head speed. The replay clock applies rate once. Follow [lazer's overlapping scroll algorithm](https://github.com/ppy/osu/blob/88a1332373e7a2896d0495dd98c402cdc48ddbe5/osu.Game/Rulesets/UI/Scrolling/Algorithms/OverlappingScrollAlgorithm.cs) and [taiko adjustment](https://github.com/ppy/osu/blob/88a1332373e7a2896d0495dd98c402cdc48ddbe5/osu.Game.Rulesets.Taiko/UI/TaikoPlayfieldAdjustmentContainer.cs). Check spacing in lane units at matching map timestamps, including tempo changes, narrow windows, HD and ultrawide. See [motion regressions](../tests/taiko-motion.spec.ts). Third-party video renders can use their own speed multipliers.

The map decoder projects sample banks, additions, volumes and slider edges. Playback schedules supported skin hitsounds at input or checkpoint time. Beatmap-specific sample files, continuous slider loops, exact live scoring and every client lighting effect remain incomplete.

Playback decodes the short samples its renderer uses. Valid WAV, MP3 and Ogg Vorbis samples can use the bounded native decoder when the webview rejects them, including GSM WAV49, ADPCM WAV and very short Vorbis. Recognized empty-file, silent WAV, zero-sample Vorbis and zero-frame MP3 placeholders explicitly silence the slot. The FFmpeg Vorbis form has two complete validated header pages and no audio, while the MP3 form uses a single complete Info metadata frame. A damaged file or unsupported codec is still reported. Unused menu sounds and continuous loops stay available for individual audition in Skin Studio. Active previews reuse identical decoded samples on the same audio context.

## Replay simulation and client differences

Use [the replay analysis](../modules/replay-viewer/src/review.ts) for judgement estimates in both hosts. One weakly cached result per decoded map and attempt feeds the inspector, sounds, HUD and object animations. Findings use chart time for navigation. The outcome timeline uses actual input edges, the last playable time for a missed note, and nested checkpoint times. Neither a seek nor the order of painting split panels changes the outcome. The inspector reports estimated misses separately from interrupted holds and slider breaks. Only the file's own summary is authoritative.

Reference revisions are [osu!lazer ffe52fc8](https://github.com/ppy/osu/tree/ffe52fc875102cbc92e6780de9e6081c26d204bc) and [osu! wiki 6bc7c922](https://github.com/ppy/osu-wiki/tree/6bc7c922a124c13baa2b7a1ad46ee49784fea7cf). The native Rust decoder still supplies the original frame order and map geometry. For fixed-rate lazer standard, taiko and mania, the [Rust decoder](../crates/osu-replay/src/frames.rs) estimates input timing from the next unchanged samples. The [recorder](https://github.com/ppy/osu/blob/master/osu.Game/Rulesets/UI/ReplayRecorder.cs) forces key changes and normally waits for a 60 Hz interval otherwise. Other events can also force a frame. The decoder estimates scheduling delay at half a millisecond, splits residual error between consecutive samples and bounds corrections to ±490 microseconds. It uses up to two gaps for key modes and four for standard, where it suppresses corrections up to 200 microseconds. These empirical estimates affect only hit grades and dependent judgements. Original frame order, displayed errors, seeking and playback remain on the exported clock. Ties, discontinuities and the native response limit can leave a frame without a correction. Never use final counts, score or HP to infer these offsets.

- **Standard** uses logical input edges for judgement while preserving physical key labels when the recording includes them. Check the [classic lock](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game.Rulesets.Osu/UI/LegacyHitPolicy.cs) separately from modern forced misses. ScoreV1 sliders award a grade for the entire slider. Stable processes [the tail checkpoint](https://github.com/Wieku/danser-go/blob/master/app/rulesets/osu/slider.go) up to 36 ms before that grade. The [recorded update loop](https://github.com/Wieku/danser-go/blob/master/app/dance/rcontroller.go) informed stable checkpoint timing. [Stable scoring geometry](../modules/replay-viewer/src/slider-path.ts) timestamps each path segment in integer milliseconds. Rendering retains fractional progress. During an overlap the earliest unfinished stable slider owns the body updates. Clicks and final grades stay independent. A checkpoint uses the first eligible frame, even if a later frame shares its timestamp. Each update consumes at most one checkpoint. Automatic head misses follow body tracking on a tied update. Replays predating May 2019 can expire heads between updates. Path rounding at integral long-slider ends still uses an estimated one-millisecond allowance. Lazer keeps interpolation. A successful checkpoint awards combo and 30 points even if the replay ends before the grade. Modern heads use timed accuracy. The Classic settings can override those choices. Follow [legacy scaling](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game/Rulesets/Objects/Legacy/LegacyRulesetExtensions.cs) for radius and add eight map units vertically for stable's [storyboard alignment](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game.Rulesets.Osu/UI/OsuPlayfieldAdjustmentContainer.cs). Keep screen HUD anchors fixed. The running [ScoreV1 estimate](https://osu.ppy.sh/wiki/en/Gameplay/Score/ScoreV1/osu%21) uses combo, slider parts, difficulty and mods. Chart breaks affect the difficulty multiplier. Stable spinner movement produces separate rotation and bonus events. Acceleration and cursor movement between updates remain approximations.
- **Taiko** consumes a wrong-colour strike as a miss in the active window. Simultaneous hands cannot accidentally hit a second note. Free drum sounds are independent of results. Stable includes the early outer miss boundary. In lazer the second hand on a [strong note](https://github.com/ppy/osu/blob/master/osu.Game.Rulesets.Taiko/Objects/Drawables/DrawableHit.cs) can follow an unrelated press while the first hand stays down. Rolls award at most one bonus per tick. Lazer sends an exact midpoint to the earlier available tick. Swells count alternating colours. These [bonus sections](https://osu.ppy.sh/wiki/en/Gameplay/Score/ScoreV1/osu%21taiko) supply estimated points without adding ordinary grades or combo. Their points appear together at the section boundary.
- **Catch** shares [seeded object generation](../modules/replay-viewer/src/catch.ts) between Auto, rendering and review. Recheck [JuiceStream](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game.Rulesets.Catch/Objects/JuiceStream.cs) and [position offsets](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game.Rulesets.Catch/Beatmaps/CatchBeatmapProcessor.cs) together. Tiny droplets affect accuracy, not combo. Bananas are bonus objects. For fixed-rate lazer catch, the Rust decoder estimates frame timing within half a millisecond from movement at walking and dash speeds. The viewer samples the motion estimate a quarter millisecond after crossing to approximate the next update. Review and fruit collection use the same estimate. Cursor playback retains the original frames. Timing near the plate edge remains uncertain, especially for hyperdashes. If the optional offsets exceed the response limit, playback falls back to the exported clock. Hard Rock after a shortened slider can differ because the projection supplies a sampled path without the last raw control point.
- **Mania** uses [stable hold mechanics](https://osu.ppy.sh/wiki/en/Gameplay/Judgement/osu%21mania) for older ScoreV1 files. A long note receives a single grade from its press and release. A key still held at expiry does not prove a release edge. ScoreV2 and lazer have separate head and tail judgements. Check [window scaling](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game.Rulesets.Mania/Scoring/ManiaHitWindows.cs) at DT, HT, EZ and HR. Review speed never changes the grades. Stable single-grade holds contribute combo as the key stays down, then one grade on release. Each 100 ms interval from the press awards combo at the first eligible update. The stable ScoreV1 bonus recovers after each 384 combo, including held increments. Lazer preserves key changes in replay order when timestamps coincide. An early release breaks combo and a regrip restarts the interval. Sparse frames and holds on timing boundaries can differ from the recording.
- **Transport** opens at a positive first recorded input up to the first object. Seek to zero to review the intro. [Wind Up and Wind Down](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game/Rulesets/Mods/ModTimeRamp.cs) derive rate from map time. NC and DC shift pitch. DT and HT respect explicit pitch settings. Browser pitch follows effective rate, so custom NC/DC and manual review speeds can sound different from the game. Adaptive Speed, extra Nightcore percussion and independent pitch shifting remain unsupported.

### Verifying every judgement

Use the same skin and map revision, compare at the same cursor sample at 1920 × 1080, seek backwards and compare again. Include a failed run, a late or dropped hold and a second recording with different mods. Never modify inferred judgements to fit a score summary. Keep recordings and captures outside Git.

1. Decode local pairs with `osu_replay::decode` and `osu_replay::beatmap`. Verify the revision and keep the original version, frame order, rate and complete lazer extension. Use `review(map, effectiveReplay(replay))` directly and compare the independent simulation against the recording. Check `available` and the first and last frame times. Include partial recordings in the results and flag missing intervals.
2. For mania tally `events` with `counts` set in numeric grade order (Miss, 50, 100, 300, 200, MAX). Compare against `hits.misses`, `n50`, `n100`, `n300`, `nKatu` and `nGeki`. Check the first four for standard, and Miss, 100 and 300 for Taiko. For Catch compare `catchResult` against fruit, both tick sizes, their misses and banana hits in lazer statistics. Banana misses do not have a dedicated recorded field. A missed tiny droplet affects accuracy only. The same generator handles standard-to-Catch conversions. Avoid estimating Taiko and mania conversions without their converted object timelines.
3. Test exact timestamps separately. Matching the histogram does not establish that every individual note matches. Use the regression tests for simultaneous keys, hold regrips, cutoffs and same-lane lock. For older recordings compare the original client build to the [July 2025 rounding change](https://osu.ppy.sh/home/changelog/lazer/2025.710.0) and [earlier windows](https://github.com/ppy/osu/blob/2025.607.1/osu.Game/Rulesets/Scoring/HitWindows.cs). The [replay encoder](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game/Scoring/Legacy/LegacyScoreEncoder.cs) stores rounded timestamps, which can lose the original side of a boundary. Preserve the distinction between estimates and recorded results.

The [mania evaluator](../modules/replay-viewer/src/mania-judgements.ts) consumes press and release pairs independently for each column. Stable locks early presses, can recover a broken long note and settles an overhold on a recorded update. ScoreV2 input gating is an estimate based on a small local sample. Recheck the [community analysis of stable timing](https://github.com/SWt0619/osumania4k_replay_analyser/tree/69953b5c3ba89b6090d9d77994454e46b76b2a3d) against further replays when changing it. Lazer follows the [ordered hit policy](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game.Rulesets.Mania/UI/OrderedHitPolicy.cs) and [tail lenience](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game.Rulesets.Mania/Objects/Drawables/DrawableHoldNoteTail.cs). In lazer the final eligible instant still accepts a press or release. A regrip uses the normal window and must precede the next note. Only releases get the extended window. A recording that stops exactly at the cutoff with a key held leaves the release unresolved. Stable single-grade heads and combo breaks must never flash as extra scores. Standard uses separate actions for simultaneous input and checks [slider tracking](https://github.com/ppy/osu/blob/ffe52fc875102cbc92e6780de9e6081c26d204bc/osu.Game.Rulesets.Osu/Objects/Drawables/SliderInputManager.cs) between checkpoints. On a late lazer head, check the ball and all overdue ticks and repeats against the same cursor sample. One unreachable checkpoint loses the group even if the ball has returned to the head. Compare [danser's ScoreV2 interpretation](https://github.com/Wieku/danser-go/blob/7cd903284017cb216fde596993dfa81dafca7af6/app/rulesets/osu/scorev2.go) when checking slider head caps.

The Rust [score curve](../crates/osu-replay/src/scoring.rs) takes reconstructed events and chart maxima. Partial plays retain the full chart denominator. Compare the calculated last value independently of the HUD. The [legacy encoder](https://github.com/ppy/osu/blob/master/osu.Game/Scoring/Legacy/LegacyScoreEncoder.cs) stores integer frame times. On clients with fractional hit windows, the original input can lie on either side of a threshold. Do not use final statistics to decide which side.

Local comparison against `ec5a3d6` used 889 native mania recordings with 979,214 recorded grades. Exact matches across all six totals improved from 235 to 846. That includes 458 of 470 in a separate validation batch. Of the combined sample, stable ScoreV1 matched 828 of 844, stable ScoreV2 matched two of three and lazer matched 16 of 42. One recording started roughly 30 seconds into the map. Older lazer Perfect and Great boundaries, rare long-note overlaps and dense ScoreV2 note selection remain unresolved. Stable Catch was unavailable locally.

## Accuracy and limits

- Input frames and summary scores come from the recording. Cursor positions between frames are interpolated. Modern lazer standard replays expose logical left and right actions. The physical input device cannot reliably be recovered.
- Judgements, timing spread and breaks are estimates. Checkpoints and hit windows are approximations. Complex conversions, random geometry, variable rates, some slider shapes, sub-frame catches and differing scroll preferences can diverge from the original client. A standard map converted into another ruleset uses approximate objects. The UI reports limitations where detected. Treat the estimates as review aids.
- Skin files stay local. The viewer limits file sizes, total expanded assets, pixels and decoded hitsounds. A skin archive must have assets at its root or a single unambiguous wrapper directory. Animated image containers and unsupported samples use fallbacks. Local selection grants and game data are read-only.
- A–B recording is limited to two minutes of map time and requires the host’s MediaRecorder and canvas capture support. The recording covers the playfield canvas and viewer audio, excluding the interface and CSS background. The file format depends on the WebView.
- The native bridge caps one replay at 64 MiB and its serialized response at 32 MiB. Recent attempts are a bounded sample of the shared history. A rejected or cancelled load keeps the last successfully loaded play. Cancellation discards late responses and an in-flight network request can still finish.

## Verification

See the [portable decoder tests and synthetic release measurements](../crates/osu-replay/README.md), [renderer tests](../tests/replay-renderer.spec.ts) and [two-host workflow tests](../tests/replay-viewer.spec.ts). Run `pnpm verify` for the project suite. The Playwright tests use synthetic IPC responses. Native commands and limits have separate Rust tests. Rerun native dialog, audio and replay checks on every target platform before release.

## Failed recordings

Replay playback stops and silences music at the primary recording's final input frame. Each attempt has its own health curve, clamped at the final input frame. Unavailable health leaves an empty bar. Auto uses a separate preview. Recorded failure status remains independent of the estimated gauge.

[Health projection](../modules/replay-viewer/src/health.ts) sends map-calibration objects, breaks, modded HP, retries and reconstructed judgements to [the Rust engine](../crates/osu-replay/src/health.rs). It never supplies the saved life graph or result totals. The native command produces a sequence of health values and drain rates in chart milliseconds. A seek finds the latest update and applies the intervening drain. Simultaneous events respect judgement order. A pause, comparison offset or PP calculation does not change the gauge.

The simulation follows [lazer drain](https://github.com/ppy/osu/blob/master/osu.Game/Rulesets/Scoring/DrainingHealthProcessor.cs), [legacy calibration](https://github.com/ppy/osu/blob/master/osu.Game/Rulesets/Scoring/LegacyDrainingHealthProcessor.cs) and ruleset adjustments. Taiko accumulates health. Mania reacts to hits and hold judgements without passive drain. Standard and catch drain over playable time. Stable values are approximate, particularly for taiko and spinner or slider bonuses. Health reaching zero does not truncate a recording.

Use `pnpm replay:parity --trace` with optional `--manifest` to compare explicit pairs offline. With event references the first discrepancy is an observed index. With final totals the first impossible count, combo or monotonic score only gives an upper bound. Potential rounding-sensitive edges are hints. HP comparisons read available life samples only after calculation, with a one-percentage-point tolerance. Missing references and unsupported HP are separate from score mismatches.

Keep the primary and comparison timelines separate. Check that a short recording stops cleanly, a longer comparison stays available at reachable times, and missing health is never counted as a confirmed failure. The two app sessions use separate native load and search generations. A cancel in one app cannot interrupt a pending replay in the other.

## Skin Studio

In Toolbox, right-click an installed skin, use its overflow action, or press Shift+F10. **Edit in Skin Studio** passes the exact source and opaque ID to [Skin Studio](skin-studio.md). The active installed skin picker offers the same action. Returning preserves replay position. The editor opens a full working copy through the native import command. The filtered viewer cache cannot serve as an original. The Studio renderer enables illustrative Auto HUD data explicitly, while Replay Viewer continues to rely on recording evidence.

### Choosing Auto and comparison sources

Use **Include Auto maps** or **Auto only** in the shared picker. Comparison search suggests the current title. Adjust the text, mode and **Placement** before choosing an Auto result. Clear any player or recording-only source filter to make generated plays available. **Filters** exposes the difficulty scope. For a main split, **Auto for B** and **Restore B** switch inputs in place. Generated attempts stay out of score history.

Use **Linked windows → New window replay → B** for an independent skin or speed on the same clock. New windows start muted. The main track follows A and the mixer can enable hitsounds on any window. **Swap A/B** reverses the offset. A positive offset of 250 ms means B shows 1,250 ms when A shows 1,000 ms.

**Across mapsets** asks for confirmation when the audio differs or cannot be verified. Drag B against A, use arrow keys or type a signed millisecond value. Zoom to inspect beat transients. **Apply offset** commits the pair. Cancel preserves the previous attempt. **Align audio** can revise the offset during comparison. Matching artist and title alone cannot establish synchronization. A constant offset cannot fix a different cut, tempo or drift.

The optional [waveform analysis](../modules/replay-viewer/src/alignment.ts) uses `verifier_core::waveform_peaks` to read bounded envelopes one song at a time. The maximum is 60,000 buckets per track. Timing is chart-relative, including file offsets. Compare detrended peaks up to 30 seconds either side and check agreement in multiple parts of the track. Ambiguous or unavailable analyses leave the user in control. Only an explicit apply changes the pair. Seek, stepping, window inputs and event markers share the adjusted clock.

### Mode-specific playback

- In **Viewer options**, choose a taiko timeline order and a separate input layout. **Drums** puts rims over dons. Optional blue and orange flashes apply to taiko alone. Dedicated `taiko-` hitsounds fall back to the skin’s ordinary sample banks before synthesized sounds. At the 24-voice limit, retire older tails first and protect the main track’s strikes.
- Mania reads each key count’s skin layout and image references, including holds, lights and stage pieces. Re-select a previously cached skin if it lacks assets. **Viewer options** can use lane colors for pressed keys. Click a mania view and use **F3/F4** or **Ctrl+−/+** in that window, or type a speed. Reset follows recorded changes. The [mania layout reader](../modules/replay-viewer/src/mania-layout.ts) estimates legacy fixed speed from frame Y, dominant BPM and rate. Native lazer replays can omit it. In that case the default is 8. Check [lazer’s mania configuration](https://github.com/ppy/osu/blob/88a1332373e7a2896d0495dd98c402cdc48ddbe5/osu.Game.Rulesets.Mania/Configuration/ManiaRulesetConfigManager.cs) and its [replay frames](https://github.com/ppy/osu/blob/88a1332373e7a2896d0495dd98c402cdc48ddbe5/osu.Game.Rulesets.Mania/Replays/ManiaReplayFrame.cs) before updating speed handling.
- Catch stores horizontal position and dash. Left and right indicate inferred direction, so opposite held keys and stationary wall inputs cannot be recovered. The catcher plate sits at 86% of the field. Rotations and catch effects are visual approximations. Compare several fixed timestamps using a matching map, recording and skin when changing the renderer.

### Linked windows

Use the arrow on **Event inspector**, **Replay timeline** or **Linked windows** to detach that panel. **Dock** in either window or close the child to restore it. Review inputs in the detached inspector and manage the comparison in the main viewer. The owner sends limited display data and accepts typed transport or mixer actions. Panels count toward the ten-window limit. Leaving the viewer docks control panels. Skin previews have their own lifecycle.

Open **New window skin** to search by name, author or client. Type several words in any order. Enter selects the first match and Escape keeps the old choice. **Pop out replay** opens the new preview. Existing window selectors and the picker inside each preview use the same search. Use [Performance](performance.md) to compare window draw rates and inspect a recorded session.

Expand **Linked windows** to choose a new skin or adjust the mix. **Collapse** leaves every preview playing and keeps its settings. In the main workspace the playfield stays at 16:9 when the panel grows. Scroll the page to reach the timeline if the controls need more space.

Each pop-out keeps the skin picker above its preview. Its single transport contains previous and next events, frame stepping, play or pause, editable song time, a seek bar with separate break and miss markers, and local hitsound volume. Enter seconds or `m:ss.sss` and press Enter to seek. Escape cancels a draft. Frame stepping pauses the group and uses the selected attempt’s frames. Only the main window plays the song.

Open **Linked windows** in Replay Viewer or Skin Studio. Pick a skin and **Pop out replay**. The main window owns one song, the transport, and hit sample gains. Each app persists its own master, music and hitsound levels. The main mixer and the child’s **Window skin** and **Window hitsounds** controls address the same window. Each new window starts with its hitsounds muted. Use the per-window slider or Solo, or turn all hitsounds on. Choosing the current skin follows changes, while choosing an installed skin keeps that window independent. A linked preview can play, pause and seek after returning to Toolbox. Studio and Replay Viewer have separate sessions. Playing, seeking, changing a skin, closing a popout or adjusting volume in one app leaves the other's transport and mix alone. The global music player continues to take priority when started.

A linked Replay Viewer window's **Replay events** markers show the misses and breaks for its selected attempt. Select a marker or use **Prev event** and **Next event** to seek on the shared clock. A window that follows the comparison displays A's events. When space is tight the transport uses icon buttons with accessible names.

One host can have up to ten simultaneous previews across both apps. The shared bridge reserves capacity and enforces the same limit on native creation. Closing a preview releases its slot. Each child receives a unique session token in its channel, native label and close request. The number is only a display label and can be reused independently in each app. Available memory and OS resources limit practical window count. The native handler only lets a child control its own fullscreen state and read its current monitor’s refresh rate. Each origin-local BroadcastChannel exchanges a session handshake, changes to map and visual data, and clock updates. Children extrapolate the shared playback time between updates. Windows never receive decoded hit audio. A child draws gameplay and is view-only for editing. Edit in Studio. Each webview still allocates its own decoded visible skin and replay. Test close, rapid reopen, seeking, loops, device scaling, and suspend/resume on each OS.

## Interpreting playback estimates

The recorded result and simulated points are displayed separately. Simulation uses chart events reconstructed from replay frames. Slider tails, spinner motion, quantized catch positions and mania releases can differ from the original client. Supported recordings display simulated health. Performance is sampled locally on supported maps. Use Check online to request the status of the exact map revision.

## Four-mode demo

Open **Search replays** and select **Four-mode demo**. Search by song or artist, or leave the field blank to search the local beatmap library. The viewer looks for native Standard, Taiko, Catch and Mania maps with matching artist and title across configured installations. It prefers identical audio and checks map offsets against Standard. For different audio files it requires a confident waveform match. An unverified set cannot launch.

Check the offsets and player names before opening. Each mode uses a playable recording for that exact revision or Auto. You can also switch an available recording to Auto. If recording lookup was incomplete, retry after the local index finishes. **Open synchronized windows** replaces the current comparison after three linked windows connect. Standard supplies the clock and audio. Discovery stays local.

## Comparing attempts

Use **Compare** and **Add replay** to follow up to ten plays across the main viewer, linked windows and grids. Choose a split or a separate window. Each comparison partner has a date and a remove button. A owns the soundtrack. Use **Hide players** to collapse the roster. The viewer remembers that choice. The palette beside **Compare attempts** reveals all skin pickers in **Linked windows**.

- **Standard** shares the first playfield. Choose **Use each skin’s cursor and trail** for separate cursor art. A second installed skin on a shared difficulty supplies only cursor and trail artwork and its cursor settings. The default uses matching player-colored cursors on both shared and different difficulties. On two different standard difficulties, enable **Experimental difficulty overlay** to draw both patterns with their own skins. Optional hitcircle colors distinguish the players. The HUD follows A.
- **Catch** uses the first field and translucent catchers. Only catcher artwork is requested from an additional installed skin on the shared field. Select **Generic colored catchers** to use translucent player-colored plates instead. Split views load full skins.
- **Taiko** stacks same-mode tracks on the main comparison when linked tracks are present. Mixed-mode splits retain separate views.
- **Mania** keeps separate playfields with individual speed controls.

Enable **Comparison misses** for same-mode partners on the main timeline. Select letters to filter players and **Tint misses** to match their colors. Linked pairs have their own choices. The event inspector stays on A. Separate rulesets do not contribute markers even when the clock is shared.

Use **Float recorded inputs** beside the lights. Drag anywhere in the app window, or focus the panel and use arrow keys. Shift moves in larger steps. **Dock recorded inputs** returns it to the inspector. Solo hold history covers four seconds and can be disabled in **Viewer options**. Alt and the mouse wheel opens temporary volume controls. Hover Music or Hitsounds to adjust that channel.

## Saved preferences

Viewer remembers playback speed, volume levels, background dim, rendering quality, cursor and trail controls, player colors, catchers, input display and floating position, miss filters, compatible comparison views and divider positions. Linked timeline miss filters and Mania speed overrides are stored by player slots. Skin Studio keeps its own playback speed and display options. Temporary replay overrides such as Hidden and Flashlight reset with the recording.

Existing local settings migrate in place. Valid per-player colors take precedence over the old two-color list. Numeric text settings are converted individually. An invalid setting falls back independently. Partial overlay artwork never replaces a saved full skin.

## Replay graphics

In desktop builds **Viewer options → Renderer → Automatic** tries
WebGPU first, WebGL 2 second and Canvas 2D last. Each view chooses independently.
**WebGPU** and **WebGL 2** each try the chosen renderer and fall back to Canvas 2D. **Canvas + effects**
keeps the original playfield and accelerates selected graphics. **Canvas 2D**
disables those effects. WebGPU and WebGL 2 run the shared Rust renderer through
WebAssembly, while the viewer keeps its controls, timeline, audio and HUD.

The original playfield handles live feeds, combined playfields and unsupported
mod combinations such as Random in mania. A paused image stays visible
after device loss. Recovery starts with the next draw. To check actual output,
enable the **Performance overlay** with draws per second selected. Canvas 2D
describes the drawing API and does not guarantee software rasterization.

The [compatibility build](../tooling/native-grid/README.md) and plain Vite
preview keep the original Canvas playfield with optional WebGL 2 effects.

### WebGPU playback

In the WebView2 hosts, paced and Unlimited playback use [Beam](../tooling/native-grid/README.md#beam-comparison)
for a supported standard main view and for groups of four equal-size
standard playfields. The four views share one sampled time with each
recording's offset. A packed worker draws the feedback over each skin.
The window displays the newest complete frame on its refresh callback.
Unsupported layouts, paused seeks and device recovery keep the existing
renderers. The other rulesets retain their own effects and HUD.

### Slint viewer

Press F9 to toggle the performance overlay in both windows. The pop-out
shows its own render samples. The main window owns performance recordings.
Choose a renderer in **Viewer options → Display** and restart. Automatic,
Vulkan, DirectX 12 and software are available in the Windows build.
The active renderer label shows the backend in use.

Choose **Viewer options → Display → Unlimited FPS** or press **F8** in
either playfield. This setting starts off and is saved across launches.
During GPU playback, the renderer works continuously while the windows
stay synchronized to the display by default. This can increase GPU load and power use.
Pausing, hiding the viewer or switching to software stops the producer.

Turn on **Uncap FPS** or press **Shift+F8** to also let the windows present
as fast as the GPU permits. You can use either switch alone or both together.
Uncapped presentation may cause tearing and resets when you close the app.

The renderer keeps at most two sets in flight. At each draw both
windows use the latest complete set for the current chart position. The
HUD follows that sample. **Show render FPS** reports the window rates and
GPU sets per second separately. A set contains one playfield in a single
window or all five when comparing four linked playfields. F9 measures
window rendering. Neither counter measures physical display scanout.

Native feedback reconstructs visual events from unmodified recordings.
It does not replace saved results or establish scoring parity.

### Replay display choices

For a taiko replay, open **Viewer options** and clear **Flying notes** to
remove successful notes from the lane immediately. The default is on.
Miss fades, drum presses, judgements and scores stay visible. The main
viewer saves this setting. A separate web grid can override it for the
current session.

For a full-resolution, linked standard replay, Slint draws supported
skin counters, health, inputs and timing into all five GPU textures
automatically when the full HUD is enabled.
Incompatible skins and options keep the Slint HUD. Window controls, player
cards and F9 remain part of window composition. Try `--mailbox` to request
the latest complete frame at refresh. A surface without Mailbox support
keeps FIFO. Normal launches still use FIFO.
