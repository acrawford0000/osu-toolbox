# PP Counter

Open **Toolbox → Tools → PP Counter** (`#pp-counter`). Dalton approved [A, gallery with inspector](briefs/pp-counter-A.png). The active window has its own controls above the gallery. You can inspect Orbit while Needle stays on screen.

## Using the app

1. Choose **tosu**. Toolbox looks for a local installation in common folders and checks for an existing process and dashboard. For a portable copy use **Locate tosu** and select the trusted executable. **Start tosu** shows its path and working folder for confirmation. An existing instance can serve the overlay even if Toolbox did not launch it.
2. Toolbox remembers **Locate tosu** and **Locate JKPS** on this computer. Counters install in `static` beside tosu. For a custom setup choose **Static folder somewhere else?** on the tosu page. **Use default folder** or selecting a different tosu resets the override. Changing this destination leaves existing files in place.
3. Choose **Overlays**, preview a design, then choose **Install**. Confirm the destination. Toolbox creates the HTML, script and metadata in a new folder. Earlier Toolbox-only selections need installing once. If you have a modified or outdated copy, move its folder outside `static` before reinstalling. Start tosu and choose **Show**. For Lazer Prism, Toolbox checks the served page and script and opens `http://127.0.0.1:24050/Toolbox-Prism/` in your browser. Use this URL in OBS. Live PP requires gameplay. If unavailable, check the running tosu uses the selected static folder and restart tosu.
4. **Desktop window** opens the same verified tosu URL in a borderless native Tauri window. Drag the counter to move it. Right-click it or press **Shift+F10** for **Always on top**, **Reset position** and **Close overlay**. **Always on top**, **Reset position** and **Close** are available above the gallery. The window stays open through Home and closes with Toolbox. If tosu is unavailable, start it and try again.

### Keeping tosu up to date

**tosu manages its own updates.** Updating Toolbox does not replace tosu. Toolbox never downloads or launches a release installer. Use the **tosu** page to check for updates between plays or streams.

1. **Check releases** requests the latest stable tag from [tosu’s GitHub releases](https://github.com/tosuapp/tosu/releases/latest). This only checks availability. The installed version is shown when the running dashboard reports it in an upgrade banner. If the version is unknown, compare against the version in tosu itself. The dashboard UI version is separate.
2. Choose **Open dashboard** to open the local page in your system browser. In **Settings** check [Auto Update Client](https://github.com/tosuapp/tosu/blob/ebf3d22b36e535133ff026feded2c3730df1500d/packages/server/utils/counters.ts#L585-L596). In v4.27.0 this defaults to enabled (`ENABLE_AUTOUPDATE` in `tosu.env`). When enabled, tosu can update and restart at launch. Toolbox leaves this setting alone. For a pending offer, review the dashboard banner and use tosu’s update action when ready.
3. For a manual update use **Get or update tosu**. Read the release notes, back up `tosu.env`, settings and your customized `static` folder, close tosu, then follow the upstream instructions for your platform. Keep the working copy until the new version is verified. If you moved the executable, use **Locate tosu** again.
4. Restart tosu once and choose **Refresh status**. A replacement process is treated as external. Check dashboard access, then verify **Receiving data** during play. Recheck any browser sources. Toolbox never overwrites existing exports. Re-export into a fresh destination to pick up changes to a starter.

If GitHub is offline or rate-limited, retry later. Release checks and dashboard connectivity are independent. A failed check says nothing about whether your installation is current.

## Automatic design discovery

When the desktop launcher opens, PP Counter loads bundled presets, local additions and the last valid catalog. It checks the [published index](https://raw.githubusercontent.com/acrawford0000/osu-toolbox/main/assets/counters/index.json) once per session with a six-second network deadline. No account or game data is sent. New IDs become available in the gallery and JKPS selector without another build. The current session keeps loaded designs stable. Revisions to cached IDs take effect after a subsequent restart. Bundled IDs retain their built-in rendering. A failed check keeps the saved collection usable.

Use **Discover more → Open custom folder** to open `counters` under Toolbox app data. Add `tosu/<id>/design.json` or `jkps/<id>/design.json` and restart. Keep the managed `catalog.json` cache separate. See [folder examples, limits and publishing instructions](../assets/counters/README.md). The catalog contains data for fixed renderers. Arbitrary third-party overlay scripts remain in the separate community libraries.

Windows Classic has raised panels and a title bar. Sakura uses cherry blossoms. Lazer Prism animates falling triangles on the selected preview, desktop window and tosu copy, respecting reduced motion. Cards show still frames.

## JKPS on Windows

Choose a color preset and use **Save and select preset** to create its own new folder. Confirm the location, then launch when ready. Existing folders are protected. To reuse a previously saved preset select its configuration with **Add local theme**. Presets set button and text colors and use JKPS defaults for the rest. They do not launch JKPS automatically.

Choose **JKPS**, locate a trusted `JKPS.exe` and preview the installation folder or choose a trusted theme’s `JKPS.cfg`. Key lights use synthetic input and approximate colors. No key capture occurs in Toolbox. **Launch JKPS** starts the external key monitor in the selected working folder after confirmation. Back up settings first. JKPS may write its configuration, statistics and logs there. Close the owned instance and relaunch to apply a different theme. Close external instances in JKPS itself. A denied or slow close never triggers a forced shutdown.

## Search, navigation and recovery

- Press **/** to search overlays. Clearing text keeps status and layout filters. **Reset filters** clears all three. On narrow screens use the jump links between results and details. Returning from Tools preserves the current page, filters and selection and rechecks companion state.
- Desktop checks the local dashboard at `http://127.0.0.1:24050/`. If the port is occupied or more than one instance is running, resolve that in tosu, then refresh. Custom ports are outside the desktop adapter. Detection matches dashboard markup and is not proof of publisher identity.
- For blank values, check the local server and its origin allowlist, then resume play in stable or lazer. Keep access local. The v2 feed uses `/websocket/v2`. Paused, idle, malformed or stale data clears live values. Gallery samples stay available offline.
- For a failed copy, inspect the new folder before retrying. Metadata is written last. Preserve any custom files and choose a regular, writable local directory outside managed game and Toolbox data.

## Add a counter to Skin Studio

1. Choose **Overlays → Source → Toolbox** and preview a design. You can send it to Studio before installing it as a desktop window.
2. Choose **Add to Skin Studio**. Search **Lazer working copy** by name, or choose **New lazer skin** and give it a name. For an installed skin, first open it in [Skin Studio](skin-studio.md) to make a working copy. Studio excludes stable skins from this picker.
3. Review the differences, then choose **Add to skin**. Studio selects the new group in the global gameplay HUD. Drag the group, adjust individual layers or use **Undo** to remove the whole addition. Switching copies keeps the previous draft in recovery and clears its Undo history. Finish any pending preview first.
4. Check for overlapping values. Studio preserves existing and inherited elements, including other counters. Export a copy from Studio when ready. Toolbox leaves your installed skin alone.

**Save to Studio Favorites** works without an open skin. Go to **Skin Studio → Favorites → PP counters → Add to skin** to reuse the original design. Each insertion is independent. Edits stay in that working copy. **Unfavorite** leaves existing layers in place.

| Design          | Native elements                                      | Visible differences                                            |
| --------------- | ---------------------------------------------------- | -------------------------------------------------------------- |
| Needle          | Panel, accent, dividers, PP, accuracy and combo      | Native PP label replaces the mint suffix.                      |
| Orbit           | Round and rectangular panels, PP, accuracy and combo | Accuracy stays numeric without the animated arc.               |
| Mono            | Large standalone PP                                  | Native label and digits without the shadow.                    |
| Delta           | Panel, top accent, PP, accuracy and combo            | A lavender edge replaces the peak.                             |
| Ribbon          | Panel, gold accent, PP, accuracy and combo           | Straight edges replace the slant. The changing bar is omitted. |
| Split           | Two panels, PP, accuracy and combo                   | A darker PP panel keeps the light digits legible.              |
| Windows Classic | Panel, accent, PP, accuracy and combo                | Native counters omit desktop borders.                          |
| Sakura          | Panel, accent, PP, accuracy and combo                | Blossoms are omitted.                                          |
| Lazer Prism     | Panel, accent, PP, accuracy and combo                | Animated triangles are omitted.                                |

The [2026.1231.0-lazer layout format](https://github.com/ppy/osu/blob/fbbb469a0f91864804a1bd2b1f39a03b020a8add/osu.Game/Skinning/SkinLayoutInfo.cs) uses version 1. PP and accuracy are global. [Combo is scoped per ruleset](https://github.com/ppy/osu/blob/fbbb469a0f91864804a1bd2b1f39a03b020a8add/osu.Game/Skinning/Skin.cs#L333-L365). The [native counter](https://github.com/ppy/osu/blob/fbbb469a0f91864804a1bd2b1f39a03b020a8add/osu.Game/Screens/Play/HUD/PerformancePointsCounter.cs) uses lazer’s own performance calculations. Values and typography may differ from tosu. Studio flattens the [supported groups](../modules/pp-counter/src/lazer.mjs) into native elements on export, keeping legacy migration behavior for version zero. A damaged, unsupported or oversized layout can block insertion. Correct the working copy or choose a new skin. Third-party HTML, scripts and animations have no automatic conversion.

## Community libraries

Choose **Overlays → Source** or **Discover more**. The included catalog lists 64 [tosu counters](https://github.com/tosuapp/counters/tree/530924582a0bed4015293c92449ee029bdf8419f/counters) with [dashboard metadata](https://tosu.app/api.json) and 10 [StreamCompanion packages](https://github.com/Piotrekol/StreamCompanion-overlays/tree/a88268b44741be9b168bf1b90f6d433f78d75d87/overlays). **OverlayElements** contains eight widgets. Some tosu listings also advertise StreamCompanion support. The source determines the download folder and management rules.

- Press **/** to search by name, creator, use, resolution or compatibility. Select a result to inspect its details. **Star** saves it under **Status → Starred** for that source. Stars survive restarts and are separate from reusable Studio Favorites. The catalog works offline. Desktop requests static creator previews from GitHub where available. A missing image does not block a download.
- On desktop, tosu downloads use the same remembered static folder as Toolbox counters. **Change folder** affects both. For StreamCompanion select `Files/Web/overlays` each session. **Refresh** checks that folder for changes.
- Review the creator’s terms, the script warning and the exact destination before confirming. **Cancel download** stops a pending transfer before files are written. If GitHub is unavailable or limits requests, try again later. On a conflict, inspect the existing directory and choose a different destination or move it yourself. Toolbox never overwrites another copy.
- Refresh the tosu dashboard or open the downloaded layout in StreamCompanion’s web server. The latter supplies shared libraries. **Bundled** means an original `SC_` copy was found. Download creates a separate `Toolbox-` copy and includes the upstream license. Some overlays require external sites or services. Only run code you trust. Toolbox displays package details and still images and never loads the community page into its desktop overlay window.
- **Open folder** shows the files. To remove a Toolbox download from the library, close it in the companion and use **Archive**. Choose a directory outside the library on the same drive. Confirm the move to a fresh folder with your edits intact. A missing or mismatched receipt blocks archiving. Existing, bundled and conflicting folders stay put.

The third-party community catalog is a snapshot. **Refresh** rescans disk. **Check releases** concerns the tosu application. To refresh the shipped list, maintainers update both [repository revisions](../crates/pp-companion/src/community.rs) and the [index](../modules/pp-counter/src/community.json) together. Match each folder with an entry point to its Git tree ID, file count, total bytes and provider metadata. Check preview paths, notice hashes and creator terms. Run the package tests and the opt-in `cargo test --locked -p osu-toolbox public_overlay_sources -- --ignored` network check before shipping. Review existing receipts when moving to new revisions. A changed package is protected as a conflict.

## Ownership and checks

- [Svelte module](../modules/pp-counter/src/) uses [shared controls](catalog.md#tauri-components) and one [renderer](../modules/pp-counter/src/counter.js) for previews, desktop output and export. Desktop installation status comes from the selected static folder. Executable selections and the static override are saved locally in `pp-locations.json`. JKPS theme paths remain session-only. No account, score import or game write is involved.
- [Host adapter](../apps/desktop/toolbox/src/pp-counter.ts), [companion commands](../apps/desktop/toolbox/src-tauri/src/counter.rs) and [window commands](../apps/desktop/toolbox/src-tauri/src/output.rs) own native prompts, browser handoff and a restricted first-party window. The child can check readiness and request window gestures. It cannot launch companions. No third-party overlay code runs in Toolbox.
- [pp-companion](../crates/pp-companion/src/) owns discovery, retained child handles, bounded HTTP checks and non-overwriting export. The renderer rejects messages over 1,048,576 UTF-16 code units and extracts only client, play state, PP, accuracy and combo. No packets are stored.
- For an upstream change compare [tosu v4.27.0](https://github.com/tosuapp/tosu/tree/ebf3d22b36e535133ff026feded2c3730df1500d) against the candidate’s config defaults, updater, dashboard markers, v2 fields and static metadata. Recheck [JKPS v0.4.1](https://github.com/Tonetfal/JKPS/tree/4b79cfb891bb7fd81ffdff9796931464cbcad8f8) working-directory behavior and theme keys. Both remain external. No binaries, third-party themes or provider scripts ship here. The [tosu gallery](https://github.com/tosuapp/counters/blob/530924582a0bed4015293c92449ee029bdf8419f/CONTRIBUTING.md#licensing) has per-author terms. [StreamCompanion overlays](https://github.com/Piotrekol/StreamCompanion-overlays/tree/a88268b44741be9b168bf1b90f6d433f78d75d87) have an MIT notice and separate dependencies. Verify individual licenses, credits and compatibility before redistribution.
- Run `cargo test --locked -p pp-companion` and `pnpm test:affected --spec tests/pp-counter.spec.ts` (or build Toolbox and run [the Playwright spec](../tests/pp-counter.spec.ts) directly). Check rejected versions, no-overwrite behavior, gallery → install → show → Home → return, filtered selection, a wrong service, stale data and ownership. Test with synthetic input. Real companion upgrades, game feeds and non-Windows desktop behavior need separate validation. See [remaining work](../TODO.md#pp-counter).

## Verification record

The approved gallery and inspector were reviewed in Toolbox with desktop and narrow layouts. [PP Counter tests](../tests/pp-counter.spec.ts) cover companion state, filtering, stars, cancel and retry, archive and conflicts. [Handoff tests](../tests/pp-studio.spec.ts) cover saved groups, choosing a different copy, undo and stale revisions. [Layout tests](../tests/studio-layout.spec.ts) cover all six designs, sibling preservation, legacy scopes, movement and component limits. Run `node --test modules/pp-counter/experiments/lazer.test.mjs` for the reader checks across four modes.

The public-source check retrieved Simplistic and StreamCompanion PP Counter in memory without executing either overlay. Temporary-folder tests cover publishing, protected copies and archiving. A Windows WebView2 debug run with a synthetic dashboard and sample values exercised output, pin, nudge, reset, replacement, Escape and window permissions. Native picker interaction, real companion execution, appearance in lazer, physical dragging, multi-monitor use and other desktop platforms still need manual validation.

The integration build passed Svelte checks, Clippy, 1,021 Rust tests and both engine tests. All 536 Chromium cases passed on a full browser rerun after an intermittent Tournament Lobby width assertion in the first run. The seven standalone reader checks also passed. The Windows run retrieved a static provider preview, rejected an invalid package ID and verified that the detached output cannot manage the library.
