# Skin Studio working brief

**Stage** Verification · **Owner** Main agent

Keep edits in the existing working copy with save, undo and export. Preserve the current library and layout editor. The Folders tab navigates two skins independently. Skin 2 is a source and the active working copy is the destination. Confirm overwrites and show the destination. Empty folders are temporary until populated.

Layer actions use the existing layout editor. Use Actions, right-click or Shift+F10 on a layer name or preview outline. Locks follow layer identities through edits and history within the current workspace, scene and mode. Verify both hosts with the layer commands fixture in tests/skin-studio.spec.ts. Preview options stay separate from Replay Viewer. Independent element and replacement page sizes, Help and fullscreen are included.

The approved workspace now adds Player Info and Current Map Info from the lazer gameplay Layers list. Studio stores a movable parent in the working copy and saved layouts. Export composes its transform onto native elements. Replay data has no team artwork, so only lazer resolves that flag. Verify with the linked HUD groups tests in both hosts and the Studio layout tests. Native import remains a release check.

Further checks cover external image opening, reverse copies, live detached editing, persistent empty folders and results-screen parity.
