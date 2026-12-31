# PP Counter

Open **Toolbox → Tools → PP Counter** (`#pp-counter`). Dalton approved [A, gallery with inspector](briefs/pp-counter-A.png). The active window has its own controls above the gallery. You can inspect Orbit while Needle stays on screen.

## Using the app

1. Choose **tosu**. Toolbox looks for a local installation in common folders and checks for an existing process and dashboard. For a portable copy use **Locate tosu** and select the trusted executable. **Start tosu** shows its path and working folder for confirmation. An existing instance can serve the overlay even if Toolbox did not launch it.
2. Choose **Overlays**. Preview the six original designs offline, from Mono’s single value to Orbit’s PP, accuracy gauge and combo. Samples are illustrative. **Install** saves a choice in this Toolbox profile. **Show** opens the borderless desktop window. Confirm to replace the active design. The browser preview uses sample values.
3. Drag the counter or choose **Move** and use the arrow keys. Right-click or press **Shift+F10** for **Always on top**, **Reset position** and **Close overlay**. Escape closes the focused output. Reset after changing monitors. The window stays open through Home and closes with Toolbox.
4. For a browser source, use **Copy to tosu**, select the companion’s `static` directory and confirm the destination. Refresh the dashboard to find the new counter. This creates `Toolbox-<Name>` with an HTML page, local script and metadata. An existing directory blocks copying. Removing a starter from Toolbox leaves exported copies alone. Community links open the provider’s gallery for separate installation.

### Keeping tosu up to date

**tosu manages its own updates.** Updating Toolbox does not replace tosu. Toolbox never downloads or launches a release installer. Use the **tosu** page to check for updates between plays or streams.

1. **Check releases** requests the latest stable tag from [tosu’s GitHub releases](https://github.com/tosuapp/tosu/releases/latest). This only checks availability. The installed version is shown when the running dashboard reports it in an upgrade banner. If the version is unknown, compare against the version in tosu itself. The dashboard UI version is separate.
2. Choose **Open dashboard** to open the local page in your system browser. In **Settings** check [Auto Update Client](https://github.com/tosuapp/tosu/blob/ebf3d22b36e535133ff026feded2c3730df1500d/packages/server/utils/counters.ts#L585-L596). In v4.27.0 this defaults to enabled (`ENABLE_AUTOUPDATE` in `tosu.env`). When enabled, tosu can update and restart at launch. Toolbox leaves this setting alone. For a pending offer, review the dashboard banner and use tosu’s update action when ready.
3. For a manual update use **Get or update tosu**. Read the release notes, back up `tosu.env`, settings and your customized `static` folder, close tosu, then follow the upstream instructions for your platform. Keep the working copy until the new version is verified. If you moved the executable, use **Locate tosu** again.
4. Restart tosu once and choose **Refresh status**. A replacement process is treated as external. Check dashboard access, then verify **Receiving data** during play. Recheck any browser sources. Toolbox never overwrites existing exports. Re-export into a fresh destination to pick up changes to a starter.

If GitHub is offline or rate-limited, retry later. Release checks and dashboard connectivity are independent. A failed check says nothing about whether your installation is current.

## JKPS on Windows

Choose **JKPS**, locate a trusted `JKPS.exe` and preview the installation folder or choose a trusted theme’s `JKPS.cfg`. Key lights use synthetic input and approximate colors. No key capture occurs in Toolbox. **Launch JKPS** starts the external key monitor in the selected working folder after confirmation. Back up settings first. JKPS may write its configuration, statistics and logs there. Close the owned instance and relaunch to apply a different theme. Close external instances in JKPS itself. A denied or slow close never triggers a forced shutdown.

## Search, navigation and recovery

- Press **/** to search overlays. Clearing text keeps status and layout filters. **Reset filters** clears all three. On narrow screens use the jump links between results and details. Returning from Tools preserves the current page, filters and selection and rechecks companion state.
- Desktop checks the local dashboard at `http://127.0.0.1:24050/`. If the port is occupied or more than one instance is running, resolve that in tosu, then refresh. Custom ports are outside the desktop adapter. Detection matches dashboard markup and is not proof of publisher identity.
- For blank values, check the local server and its origin allowlist, then resume play in stable or lazer. Keep access local. The v2 feed uses `/websocket/v2`. Paused, idle, malformed or stale data clears live values. Gallery samples stay available offline.
- For a failed copy, inspect the new folder before retrying. Metadata is written last. Preserve any custom files and choose a regular, writable local directory outside managed game and Toolbox data.

## Lazer conversion study

The [non-writing prototype](../modules/pp-counter/experiments/lazer.mjs) maps three known first-party designs. It creates a group of independently positioned elements in memory. No overlay scripts are imported. The prototype is separate from **Copy to tosu** and does not install a skin.

| Design | Preserved                                                 | Differences                                       |
| ------ | --------------------------------------------------------- | ------------------------------------------------- |
| Needle | Dark strip, mint accent, dividers, PP, accuracy and combo | Native PP label replaces the mint suffix.         |
| Orbit  | Two rounded panels, PP, accuracy and combo                | Accuracy stays numeric. No animated accuracy arc. |
| Mono   | Large standalone PP                                       | Native label and digits, no shadow.               |

The [2026.1231.0-lazer layout format](https://github.com/ppy/osu/blob/fbbb469a0f91864804a1bd2b1f39a03b020a8add/osu.Game/Skinning/SkinLayoutInfo.cs) uses version 1. PP and accuracy are global. [Combo is scoped per ruleset](https://github.com/ppy/osu/blob/fbbb469a0f91864804a1bd2b1f39a03b020a8add/osu.Game/Skinning/Skin.cs#L333-L365). The [native counter](https://github.com/ppy/osu/blob/fbbb469a0f91864804a1bd2b1f39a03b020a8add/osu.Game/Screens/Play/HUD/PerformancePointsCounter.cs) uses lazer’s own performance calculations. Values and typography may differ from tosu. The returned JSON is a **fragment**. Replacing `MainHUDComponents.json` with it would discard other layers.

Run `node --test modules/pp-counter/experiments/lazer.test.mjs` on a Node version with TypeScript stripping. Four synthetic checks passed using Toolbox’s existing reader across osu!, taiko, catch and mania. That confirms component recognition, offsets and scope separation. Actual in-game rendering, font metrics and safe merging with an existing HUD remain unverified.

## Ownership and checks

- [Svelte module](../modules/pp-counter/src/) uses [shared controls](catalog.md#tauri-components) and one [renderer](../modules/pp-counter/src/counter.js) for previews, desktop output and export. Only the installed IDs persist under `osu-toolbox.pp-counter.starters.v1`. Executable selections and theme paths are session-only. No account, score import or game write is involved.
- [Host adapter](../apps/desktop/toolbox/src/pp-counter.ts), [companion commands](../apps/desktop/toolbox/src-tauri/src/counter.rs) and [window commands](../apps/desktop/toolbox/src-tauri/src/output.rs) own native prompts, browser handoff and a restricted first-party window. The child can check readiness and request window gestures. It cannot launch companions. No third-party overlay code runs in Toolbox.
- [pp-companion](../crates/pp-companion/src/) owns discovery, retained child handles, bounded HTTP checks and non-overwriting export. The renderer rejects messages over 1,048,576 UTF-16 code units and extracts only client, play state, PP, accuracy and combo. No packets are stored.
- For an upstream change compare [tosu v4.27.0](https://github.com/tosuapp/tosu/tree/ebf3d22b36e535133ff026feded2c3730df1500d) against the candidate’s config defaults, updater, dashboard markers, v2 fields and static metadata. Recheck [JKPS v0.4.1](https://github.com/Tonetfal/JKPS/tree/4b79cfb891bb7fd81ffdff9796931464cbcad8f8) working-directory behavior and theme keys. Both remain external. No binaries, third-party themes or provider scripts ship here. The [tosu gallery](https://github.com/tosuapp/counters/blob/530924582a0bed4015293c92449ee029bdf8419f/CONTRIBUTING.md#licensing) has per-author terms. [StreamCompanion overlays](https://github.com/Piotrekol/StreamCompanion-overlays/tree/a88268b44741be9b168bf1b90f6d433f78d75d87) have an MIT notice and separate dependencies. Verify individual licenses, credits and compatibility before redistribution.
- Run `cargo test --locked -p pp-companion` and `pnpm test:affected --spec tests/pp-counter.spec.ts` (or build Toolbox and run [the Playwright spec](../tests/pp-counter.spec.ts) directly). Check rejected versions, no-overwrite behavior, gallery → install → show → Home → return, filtered selection, a wrong service, stale data and ownership. Test with synthetic input. Real companion upgrades, game feeds and non-Windows desktop behavior need separate validation. See [remaining work](../TODO.md#pp-counter).

## Verification record

The approved gallery was compared with the integrated Toolbox route. The project and backend reviewers rechecked filtered selection, the detached feed guard and JKPS theme changes. The [six PP Counter tests](../tests/pp-counter.spec.ts) and the full 528-test Chromium suite passed. All five companion tests passed. A shared Windows test executable was in use on the first workspace run. The retry completed with 1,018 Rust tests passed and 36 ignored. Both engine integration tests passed. Additional checks covered 480-pixel keyboard navigation through Home, 125% zoom and nine palette previews.

An isolated Windows WebView2 debug run used the production frontend, a synthetic dashboard and generated v2 messages. Orbit, Needle and Mono displayed the supplied value. Pin, nudge, reset, replacement, close, reopen and Escape worked. The child rejected main-window commands and a failed dashboard check. This exercised native commands and the output window. Physical drag and the platform context menu, real companion launches and upgrades, native file dialogs, multiple displays, WKWebView and WebKitGTK remain unverified.
