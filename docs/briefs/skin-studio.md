# Skin Studio working brief

**Stage** Verification · **Owner** Main agent

Keep edits in the existing working copy with save, undo and export. Preserve the current library and layout editor. The Folders tab navigates two skins independently. Both Studio working copies can receive files. Installed originals, raw files and the same active ID cannot be right-side destinations. Confirm overwrites and show the destination. Empty folders are temporary until populated.

**Toolbox folder handoff** The Studio session retains both paths, pages, temporary folders and thumbnail size for the active working copy. Selection and cancellation return to the originating Folders, Element library, Sounds or comparison view. The [browser fixtures](../../tests/skin-studio.spec.ts) cover folder collision handling, nested transfers, preview, confirmation, Undo, Home, cancellation and separate bulk donor searches. Only an explicitly loaded second Studio revision accepts **Copy right**. The indexed save checks its head and preserves the active Undo history and pinned edits. Browser fixtures also exercise installed identity collisions, concurrent changes, repeated copies and restoring Skin 2. The main desktop window opens temporary PNG copies from both panes. The folder fixtures cover distinct pixels at matching names, keyboard access, launch failure, retry, malformed input and navigation. The score-bridge image tests use a fake viewer for cleanup and file identity. Verify real viewer handoff and lock release on each platform.

Layer actions use the existing layout editor. Use Actions, right-click or Shift+F10 on a layer name or preview outline. Locks follow layer identities through edits and history within the current workspace, scene and mode. Verify both hosts with the layer commands fixture in tests/skin-studio.spec.ts. Preview options stay separate from Replay Viewer. Independent element and replacement page sizes, Help and fullscreen are included.

The approved workspace now adds Player Info and Current Map Info from the lazer gameplay Layers list. Studio stores a movable parent in the working copy and saved layouts. Export composes its transform onto native elements. Replay data has no team artwork, so only lazer resolves that flag. Verify with the linked HUD groups tests in both hosts and the Studio layout tests. Native import remains a release check.

**Results** The existing scene supports the global Argon and Legacy layouts. Browser fixtures cover catalog insertion, focus, editing, grade changes, Undo, reload and geometry for the 15 results entries. [Support and evidence](../skin-studio.md#lazer-results) track the upstream target and remaining fidelity checks.

**Vector artwork** A bounded static SVG subset uses the [existing replacement workflow](../skin-studio.md#convert-svg-artwork). Only generated PNG data enters Toolbox uploads. Browser checks cover unsupported inputs, pixel bounds, empty artwork, two uploads with the same name, persistence and complete slot Undo. Pixel checks also cover numeric RGB and RGBA plus nested translation, rotation, scaling and matrix transforms. Platform WebViews and file pickers remain unverified. Complex paints and embedded content stay outside the static subset. Reusable themes need a separate design and storage review.

**Matching artwork** The existing Combo colors & cursor controls generate a ring, dot and fading trail at both densities. The browser fixtures check six exported PNGs, a folder collision, keyboard focus, cancellation, mixed-case replacements and CursorCentre recovery in one Undo. Native cursor appearance in each game remains unverified. Generation bakes the chosen color into this set. Persistent themes and per-element bindings still require design and storage review.

### Editor precision

Keep the approved A editor. B playtest is the second choice for unobstructed viewing. C remains the separate comparison workflow. This fixes the existing controls and geometry within those views. Window shortcuts and the Workspace button share confirmed host state. Keep the exit action in its own sticky row after both host reviews found that a floating exit obscured Properties. Entering fullscreen keeps the editor mounted.

Verify the transformed target and external fullscreen exit cases in `tests/skin-studio.spec.ts` in both hosts, plus `tests/studio-workspace-geometry.spec.ts` and `tests/fullscreen.spec.ts`. Test with synthetic art. The editor samples dynamic HUD widgets at most once per 100 ms of playback time and measures paused frames directly. Scratch reads are bounded to 64 widgets per pass. Missing paint and overflow use layout estimates. Recheck real native window restoration on release.

Further checks cover external image opening, live detached editing, persistent empty folders and results-screen parity.

**[Tauri search](../search.md)** Keep SkinSearch shared with Replay Viewer. Use ClientSelect for installed skin origins and retain the Studio favorite filter. A skin name is plain text even if it contains a score comparison.

## Slint migration

User approved the released Toolbox layout for Toolbox and standalone and waived the A/B/C pause. Preserve newer behavior, accessibility and offline use. The skin-studio workstream owns the module. Parent owns the host, verification and sign-off.

- Reuse Asset grants, Viewer and the shared native controls.
- Inspect working copy, edit, undo and recover. Check cancellation, restart and failure recovery.
- [Workflow evidence](../slint-workflows.md) and [integration status, revisions and reviews](../slint-port.md). Native parity is pending.

### Compiled evidence

- Run hosts15, ff44def, Toolbox and standalone, WGPU and software. The callback checks passed with temporary data. Checks skin.ini defaults, edit, undo and redo. Sample preview has a frame and duration and keeps the edit.
- Next release comparison against v0.10.1, a1b3b61. Save a working copy, edit again and reopen after interruption. Distinguish the recovered draft from the saved version.
- f98585e adds working-copy history shortcuts, the standard mod picker and nested HUD layer operations. Verify key routing inside editable fields.

### Native mod and HUD workstream

- Compared with v0.10.1 at a1b3b61. Stable F1 now offers four mode-specific selections, variant cycling, direct mania keys, an illustrative multiplier and working-copy PNG previews with fallback badges. Check that F1, 1, 2 and Escape stay inside the preview and that cycling D selects Nightcore artwork.
- In Gameplay HUD, test nested locks, alignment, property edits, invalid input and history. Locks are session-only and travel with undo and redo. Unlock before replacing the HUD. Editing covers position, scale and rotation on explicit MainHUDComponents.json layers.
- Slint 1.19.1 diagnostics and synthetic picker and property previews passed. Parent owns Rust execution and verification in both hosts. Standalone controls still differ from the full Song Select scene and the complete lazer canvas inspector.
