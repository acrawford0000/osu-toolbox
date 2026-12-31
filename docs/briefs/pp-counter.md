# PP Counter working brief

**Updated** 2026-12-31 · **Stage** Awaiting design choice · **Owner** PP Counter

**Next action** Dalton chooses A, B or C in the PP Counter design chat. Record the explicit choice, changes and selected image here before any scaffolding. This phase ends at the decision.

## User goal and scope

- [Planned app](../../TODO.md#pp-counter) in unified Tauri Toolbox only. Tools → `#pp-counter` → detect an existing tosu or locate and launch a chosen copy → browse, preview, install and show an overlay. Offer upstream updates, external dashboard access and a separate JKPS rail page with theme previews, launch and close.
- Keep page, filters, selection, scroll, focus context, shared playback and active output through `#tools`. Reconcile actual state on return. No companion actions on Home startup. Keep installed choices and samples usable offline. Identify stable or lazer from fresh feed data. No game writes, score imports, credentials or vendoring.

## Decisions

- **Design pending.** The three rendered `PP-Counter-{A,B,C}.png` attachments in the design chat use Explorer Dark at 1440 × 900. Needle is visible while Orbit is inspected. A shows six cards and an inspector, B compares two samples above a list, C steps through large previews. All names and readings are synthetic. Independent visual review found all three distinct and retained the key workflow. Added dimensions to B.
- **Workflow and controls.** Reuse AppShell, RailGroup/RailItem, PageHeader, Panel, LabelValue, Badge, Note live, StateView, SearchField quick, Select, Collection with MediaCard or MediaRow, Checkbox and Button. Follow [Skin Studio](../skin-studio.md) selection, [Tournament Client](../tournament-client.md) output and AppUpdates release states. Use AssetTile and InputLights for JKPS. Native checked menus belong to the host. No shared edits.
- **Project and backend.** Keep the proposed companion lifecycle in a typed adapter with thin Toolbox window commands. Reuse [osu_media path checks](../../crates/osu-media/src/files.rs) and the [picker pattern](../../packages/score-bridge/src/managed/pool/host/launch.rs). Retain owned child handles and revalidate before acting. Never kill by name or adopt a replacement. The [preview guard](../../packages/score-bridge/src/managed/preview.rs) covers only preview labels. Require a separate restricted entry, projected fresh data, no raw packets or third-party code in the main view. Investigate dashboard embedding only in a separate webview with demonstrated isolation.

## Current work

- **Done** Project, product, backend, workflow, component, design and visual reviews at `7721e0a`. Research and pins are in the accompanying `PP-Counter-research.md`. No module or guide exists yet.
- **Product findings** [tosu 4.27.0](https://github.com/tosuapp/tosu/blob/ebf3d22b36e535133ff026feded2c3730df1500d/packages/common/utils/config.ts) has configurable endpoints and auto-update. Offer explicit release checks and a handoff to the upstream updater. Recheck ownership after restart. Distinguish install, process, dashboard, feed and desktop window states.
- **Open** Check each [tosu gallery license](https://github.com/tosuapp/counters/blob/530924582a0bed4015293c92449ee029bdf8419f/CONTRIBUTING.md#licensing), [StreamCompanion dependencies](https://github.com/Piotrekol/StreamCompanion-overlays/tree/a88268b44741be9b168bf1b90f6d433f78d75d87) and [JKPS theme](https://github.com/Tonetfal/JKPS/blob/4b79cfb891bb7fd81ffdff9796931464cbcad8f8/Wiki/Themes.md) before distribution. Preserve notices and test per provider, version and client. Prefer original compact, multi-stat and wide starters. Keep unverified items discovery-only.

## Acceptance and verification

- [ ] Synthetic offline, missing, duplicate, occupied port, external and owned cases → Locate, Start, Retry or dashboard as appropriate. No duplicate launch. Idle or stale feed clears PP. Cancelled checks, installs and updates retain the working setup.
- [ ] Slash searches, clear retains filters, reset clears them, Escape returns focus. Inspect → Install → Show explicitly replaces Needle. Drag, right-click or Shift+F10 for Always on top, keyboard Move, Reset position and Close work across Home, monitor changes and reopen.
- [ ] Preview JKPS independently of capture. Distinguish active and next theme, confirm restart when required, close only the owned instance gracefully and preserve settings on failure.
- **Checked** Source and capability discovery plus isolated static renders with one browser worker. **Unverified** Live compatibility, package rights, native lifecycle, denied IPC, zoom, narrow layouts and platform behavior. After approval and implementation verify the launcher path, repeat project and visual reviews and run full integration checks.
