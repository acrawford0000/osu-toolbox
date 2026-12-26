# Skin Studio working brief

**Stage** Verification · **Owner** Main agent

Keep edits in the existing working copy with save, undo and export. Preserve the current library and layout editor. The Folders tab navigates two skins independently. Skin 2 is a source and the active working copy is the destination. Confirm overwrites and show the destination. Empty folders are temporary until populated.

Layer actions use the existing layout editor. Use Actions, right-click or Shift+F10 on a layer name or preview outline. Locks follow layer identities through edits and history within the current workspace, scene and mode. Verify both hosts with the layer commands fixture in tests/skin-studio.spec.ts. Preview options stay separate from Replay Viewer. Independent element and replacement page sizes, Help and fullscreen are included.

The approved workspace now adds Player Info and Current Map Info from the lazer gameplay Layers list. Studio stores a movable parent in the working copy and saved layouts. Export composes its transform onto native elements. Replay data has no team artwork, so only lazer resolves that flag. Verify with the linked HUD groups tests in both hosts and the Studio layout tests. Native import remains a release check.

### Editor precision

Keep the approved A editor. B playtest is the second choice for unobstructed viewing. C remains the separate comparison workflow. This fixes the existing controls and geometry within those views. Window shortcuts and the Workspace button share confirmed host state. Keep the exit action in its own sticky row after both host reviews found that a floating exit obscured Properties. Entering fullscreen keeps the editor mounted.

Verify the transformed target and external fullscreen exit cases in `tests/skin-studio.spec.ts` in both hosts, plus `tests/studio-workspace-geometry.spec.ts` and `tests/fullscreen.spec.ts`. Test with synthetic art. The editor samples dynamic HUD widgets at most once per 100 ms of playback time and measures paused frames directly. Scratch reads are bounded to 64 widgets per pass. Missing paint and overflow use layout estimates. Recheck real native window restoration on release.

Further checks cover external image opening, reverse copies, live detached editing, persistent empty folders and results-screen parity.
