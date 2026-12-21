# Replay Viewer

The user chose [A](replay-viewer-design/A.png) as the default, [B](replay-viewer-design/B.png) when the event inspector closes and [C](replay-viewer-design/C.png) for comparisons. They also requested two simultaneous cursors with independent colors. Use one map clock and an exact revision match. Keep one song playing. Each linked window has its own hitsound gain. Preserve the current replay and position on a comparison failure.

The [design review and parser assessment](replay-viewer-design/Plan.md) records proposals and acceptance checks at selection time. The UI workflow review called for direct Watch replay access and a keyboard-accessible seek control independent of event selection. Component review identified the shared shell and media controls. Project and visual review led to a clear second replay picker in C. The feature review called for distinct identities even when both colors match and a clear separation between recorded inputs and estimated outcomes.

## Watching a play

- In Toolbox, open **Play details** from a result or a Score Map selection. Choose **View Replay** for a local recording. If a file is missing, use **Check online** to verify availability first. Mouse Back restores the play details and selection. Export and download are separate actions.
- In either viewer, drop one `.osr`, use **Open replay**, choose a local play under **Search replays**, or paste an official osu! score link. Only the online option needs the shared osu! connection. Availability depends on the score and server access.
- If the matching map is missing, choose its `.osu` or `.osz` using **Locate beatmap**. This reads the exact revision without installing or extracting the set. Missing music leaves visual playback available.
- Select a skin next to the title or open **Skins** to search by name or author. Choose an installed skin, import an `.osk` or choose a skin folder. You can also drop a skin file or folder in the viewer and confirm **Apply skin**. The viewer remembers the most recent custom skin per mode locally. It keeps just one custom skin decoded at once. Installed selections retain the opaque skin ID and client in the same IndexedDB entry as the preview files. Older caches and loose archives have no known installation. Select an installed copy again to establish its origin. See the [Skin Studio handoff](skin-studio/README.md).

## Previewing installed beatmaps

Open **Search replays** and check **Show maps without replays**. The same field now searches title, artist, mapper, difficulty and checksum. Choose a client, native mode or collection. Each row is one installed revision, even when several installations contain it. **Recordings** narrows the play search to that exact revision. **Watch Auto** works without any recorded plays. If the catalog is empty, register folders in Global Settings, then choose **Refresh beatmaps**. This refreshes the shared catalog without requiring a score import.

The [shared search controls](../packages/ui/src/components/LibrarySearch.svelte) also serve the music browser. Replay Viewer keeps the last query, filters, page, selected action and bounded results in memory while navigating. It checks for changes on return. **Reset filters** starts over. Compare has its own exact-map search. A collection is an ID and revision pair, independent of the client selector. Changing it does not change the music queue.

The native command `viewer_beatmap` rechecks the live, authorized bytes via `Profile::beatmap_bytes` and decodes the native mode with the existing size and cancellation limits. [Auto](../modules/replay-viewer/src/auto.ts) builds a temporary input stream for the usual scrubbing, loops, bookmarks, audio and skin renderer. No score, replay file, user identity or judgement history is created. **Compare with Auto** adds a generated B if B is empty. **Watch Auto** or **V** replaces the primary inputs in place. **Return to replay** restores the recording. The inspector offers the same switch for B. The generated input stream follows the effective ruleset, fixed rate, mirror, difficulty and visibility flags. It keeps no player identity, recorded health or score. Unsupported random geometry and dynamic clocks disable the switch. Converted objects remain approximate.

Changing inputs keeps the current map time, play state, speed, skin, bookmarks and any loop that fits. If the recording is shorter and nothing else covers the playhead, the viewer pauses on the last frame and explains the change. Returning to a longer attempt is possible without reloading the song. The inspector shows objects for direct seeking.

Our motion is a visual approximation. It follows the viewer's stacking, slider paths and reversals, spins, drum hands and rolls, catcher movement, lane chords and hold releases. Sustained motion has a fixed sample budget independent of duration. It does not simulate every ruleset judgement, convert a map to another mode or reproduce the official cursor interpolation exactly. Reference implementations for future comparisons are [standard](https://github.com/ppy/osu/blob/master/osu.Game.Rulesets.Osu/Replays/OsuAutoGenerator.cs), [taiko](https://github.com/ppy/osu/blob/master/osu.Game.Rulesets.Taiko/Replays/TaikoAutoGenerator.cs), [catch](https://github.com/ppy/osu/blob/master/osu.Game.Rulesets.Catch/Replays/CatchAutoGenerator.cs) and [mania](https://github.com/ppy/osu/blob/master/osu.Game.Rulesets.Mania/Replays/ManiaAutoGenerator.cs).

## Finding recordings

The viewer and the **Search replays** sidebar entry share the search form. Press **/** to focus it. Search song or artist names, difficulties, players, mod abbreviations, dates or exported filenames. Filter by game client, collection, recording type and mode. **Compare** searches the same sources, restricted to the loaded difficulty revision and mode. Opening a search result rechecks its source before decoding.

- **Score history** uses the shared import. Scan in Score Explorer after adding folders in Global Settings or when stable `Data/r` or lazer's linked recordings are out of date. Search evaluates the whole history before paging through matching files. Each request can examine 256 candidates and show up to 24 results. Continue past missing recordings with **Next**.
- **Exported files** checks the configured stable `Replays` and lazer `exports` folders independently, without a score import. The first inventory runs in the background. Refresh after exporting, renaming or replacing files. File counts, header reads and retained metadata are bounded. The viewer reports incomplete inventories.
- **All recordings** groups exports first and imported scores second. While the first inventory runs, you can already use the score history. When new results change page boundaries, browsing returns to page one. The same play can exist as a separate exported file and a history entry.
- The same [drop prompt](../modules/replay-viewer/src/DropPrompt.svelte) handles Studio and Replay Viewer in the main window. A single dropped recording opens a confirmation naming the file and destination. **Cancel** and Escape revoke the offer. New offers replace older ones. They expire after a minute. Only the native process holds the path.

## Skin coverage

The [lazer skin model](https://github.com/ppy/osu/blob/master/osu.Game/Skinning/SkinInfo.cs) links installed skins to their hashed assets. The viewer discovers these from a private Realm snapshot and checks the content before use. Stable skin folders, installed lazer skins, archives and dropped folders use the same bounded asset checks. The viewer reads `skin.ini`, `skininfo.json`, `MainHUDComponents.json` and `Playfield.json`, including [ruleset-specific layouts](https://github.com/ppy/osu/blob/master/osu.Game/Skinning/SkinLayoutInfo.cs), nested sprites and common counters. When a skin supplies its own HUD, full screen gives it the full playfield. Move to the bottom or use Tab for controls. Escape returns to the workspace.

A legacy skin with no saved HUD gets [lazer’s legacy defaults](https://github.com/ppy/osu/blob/master/osu.Game/Skinning/LegacySkin.cs). An explicitly empty layout stays empty. The loader reserves room for complete frame sequences before upgrading to high-resolution textures. It skips unused menu and skip-button animations, and can use the standard-density sequence if its high-resolution version would exceed the 32 megapixel decoded image budget. A single oversized optional image or sample triggers a warning. Archive limits and installed-file integrity checks still apply.

The viewer supports numbered frame animations, high-resolution variants, common legacy prefixes, mania key layouts and taiko drum samples. For taiko it uses the [native note dimensions](https://github.com/ppy/osu/blob/master/osu.Game.Rulesets.Taiko/Objects/TaikoHitObject.cs) and [timing meter orientation](https://github.com/ppy/osu/blob/master/osu.Game/Screens/Play/HUD/HitErrorMeters/BarHitErrorMeter.cs). Avatar photos, live PP, online status, arbitrary custom drawables and exact procedural base skin effects are unavailable. The life bar starts full, then follows the recorded health graph if available. The PP counter shows zero during the intro and a dash once play begins. Current score and judgements are estimates. See **Skins** for fallback notices.

## Reviewing and comparing

Drag the timeline in either direction. A drag pauses hitsounds and resumes playback only if it was playing before. **Viewer options** includes an optional audio waveform, clock jump, music and hitsound levels, cursor trails, visibility overrides, dimming and a loop recorder. Object density is available immediately without decoding the song. The selected speed multiplies the recorded rate.

| Shortcut        | Action                                                                                   |
| --------------- | ---------------------------------------------------------------------------------------- |
| Space           | Play or pause when focus is on the workspace                                             |
| Left or right   | Seek a second, or five with Shift. On the time slider, seek 10 ms or a second with Shift |
| Comma or period | Previous or next recorded timestamp                                                      |
| Home or End     | First or final instant                                                                   |
| M or Shift + M  | Next or previous estimated miss                                                          |
| [ and ]         | Set loop boundaries                                                                      |
| L               | Toggle the section loop                                                                  |
| B               | Save a bookmark for this map and mode                                                    |

Open **Compare** and choose a local file, score link or recorded attempt for B. Confirming a dropped replay in this layout replaces B after compatibility checks. Both recordings must be the same difficulty revision with compatible geometry and ruleset. Both use map time. A controls speed, the main mix and the inspector estimates. The timeline extends to the later ending, including while B is hidden. Each recording stops providing inputs and hitsounds at its own last frame. Leaving Compare restores A's range. The inspector distinguishes a missing life graph from 0% HP and identifies a later final sample separately.

- **Overlay** is the default for standard and catch. Standard uses a circle and diamond. Catch has two offset catchers with separate dash indicators. The skin HUD belongs to A.
- **Split view** stacks taiko lanes and places mania fields side by side by default. Every mode supports either view. Adjust the divider, or use **Center** to restore equal space. Each field uses its own ruleset inputs, name, health and supported skin HUD. A single composited canvas also records both fields in an A–B clip. An ended field clears while the other plays.
- Input rows pair A and B by key. Colors follow the attempts on swap. For converted mania the viewer derives stage size using [lazer’s legacy converter](https://github.com/ppy/osu/blob/master/osu.Game.Rulesets.Mania/Beatmaps/ManiaBeatmapConverter.cs#L67-L103) and key modifiers. Matching the number of keys does not reproduce every generated pattern.
- Under **Linked windows**, choose **Follow viewer**, A or B for each window. A slot keeps its letter when attempts swap. A dedicated B window remains visible when the main viewer hides B and follows the main view when B is removed. Each window can change its source and skin, adjust its own hitsounds or control the shared playhead. A B-only window uses B's inputs and hitsounds. All new windows start muted.

These choices combine [side-by-side replay review](https://osu.ppy.sh/community/forums/topics/2212932) with the [multi-cursor approach](https://github.com/Wieku/danser-go). Test different durations, missing health, fixed-rate differences, key counts, seek while paused, and B replacement in both hosts. Use matching real recordings separately from synthetic regression tests. Keep user data outside the repository.

## Accuracy and limits

- Input frames and summary scores come from the recording. Cursor positions between frames are interpolated. Modern lazer standard replays expose logical left and right actions. The physical input device cannot reliably be recovered.
- Judgements, timing spread and breaks are estimates. Checkpoints and hit windows are approximations. Complex conversions, random geometry, variable rates, some slider shapes, catch banana locations and differing scroll preferences can diverge from the original client. A standard map converted into another ruleset uses approximate objects. The UI reports limitations where detected. Treat the estimates as review aids.
- Skin files stay local. The viewer limits file sizes, total expanded assets, pixels and decoded hitsounds. A skin archive must have assets at its root or a single unambiguous wrapper directory. Animated image containers and unsupported samples use fallbacks. Local selection grants and game data are read-only.
- A–B recording is limited to two minutes of map time and requires the host’s MediaRecorder and canvas capture support. The recording covers the playfield canvas and viewer audio, excluding the interface and CSS background. The file format depends on the WebView.
- The native bridge caps one replay at 64 MiB and its serialized response at 32 MiB. Recent attempts are a bounded sample of the shared history. A rejected or cancelled load keeps the last successfully loaded play. Cancellation discards late responses and an in-flight network request can still finish.

## Verification

See the [portable decoder tests and synthetic release measurements](../crates/osu-replay/README.md), [renderer tests](../tests/replay-renderer.spec.ts) and [two-host workflow tests](../tests/replay-viewer.spec.ts). Run `pnpm verify` for the project suite. The Playwright tests use synthetic IPC responses. Native commands and limits have separate Rust tests. Rerun native dialog, audio and replay checks on every target platform before release.

## Failed recordings

Replay playback stops and silences music at the primary recording's final input frame. The map and health graph can both extend past that frame. The viewer keeps the last cursor and key state for inspection and ignores later hit objects when estimating misses. Health uses the most recent recorded sample at the current playback time. The viewer cannot infer an exact failure time from that sample. Some exports omit health entirely. The empty track after the first object can then mean unavailable health. The same limitations apply in mania.

Keep the primary and comparison timelines separate. Check that a short recording stops cleanly, a longer comparison stays available at reachable times, and missing health is never counted as a confirmed failure. The two app sessions use separate native load and search generations. A cancel in one app cannot interrupt a pending replay in the other.

## Skin Studio

In Toolbox, right-click an installed skin, use its overflow action, or press Shift+F10. **Edit in Skin Studio** passes the exact source and opaque ID to [Skin Studio](skin-studio.md). The active installed skin picker offers the same action. Returning preserves replay position. The editor opens a full working copy through the native import command. The filtered viewer cache cannot serve as an original. The Studio renderer enables illustrative Auto HUD data explicitly, while Replay Viewer continues to rely on recording evidence.

### Linked windows

Open **Linked windows** in Replay Viewer or Skin Studio. Pick a skin and **Pop out replay**. The main window owns one song, the transport, and hit sample gains. Each app persists its own master, music and hitsound levels. The main mixer and the child’s **Window skin** and **Window hitsounds** controls address the same window. Each new window starts with its hitsounds muted. Use the per-window slider or Solo, or turn all hitsounds on. Choosing the current skin follows changes, while choosing an installed skin keeps that window independent. A linked preview can play, pause and seek after returning to Toolbox. Studio and Replay Viewer have separate sessions. Playing, seeking, changing a skin, closing a popout or adjusting volume in one app leaves the other's transport and mix alone. The global music player continues to take priority when started.

One host can have up to ten simultaneous previews across both apps. The shared bridge reserves capacity and enforces the same limit on native creation. Closing a preview releases its slot. Each child receives a unique session token in its channel, native label and close request. The number is only a display label and can be reused independently in each app. Available memory and OS resources limit practical window count. The native handler rejects custom commands from children. Each origin-local BroadcastChannel exchanges a session handshake, changes to map and visual data, and clock updates. Children extrapolate the shared playback time between updates. Windows never receive decoded hit audio. A child draws gameplay and is view-only for editing. Edit in Studio. Each webview still allocates its own decoded visible skin and replay. Test close, rapid reopen, seeking, loops, device scaling, and suspend/resume on each OS.
