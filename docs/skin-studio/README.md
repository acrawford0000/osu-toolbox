# Skin Studio research

See [the app guide](../skin-studio.md) for implemented behavior, verification and remaining compatibility checks.

This is a design and compatibility reference for a future Toolbox app. It covers the in-game editor, the components available to lazer layouts and the more limited placement settings that stable can save.

| Goal                             | Reference                                                                                                                                                                                |
| -------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Understand the editing flow      | [Video walkthrough and source notes](lazer-editor.md) with timestamps, selection, layers, undo, serialization, migration and export.                                                     |
| Find a component or its artwork  | [Element catalog](elements.md) with 65 source candidates, their data dependencies, placement restrictions and pinned references to drawables and art. A specific screen offers a subset. |
| Determine what a drag can export | [Stable editing and compatibility](stable.md) with a health-bar example, mania positioning keys, asset families and validation.                                                          |

## Chosen workspace

The user approved the three layouts together. [A](A.png) is the editor, [B](B.png) is playtest, and [C](C.png) compares two skins on one timeline. The user added a draggable wipe, a full mode-aware library with donor previews, new stable or lazer projects, editable configuration and audio, custom image placement, interactive song selection, and resumable drafts. Keep the draft and player alive through navigation. Use the same search and drawing pipeline as Replay Viewer. The workflow review favored one clock, one selection and one draft. The component review calls for shared controls with a dedicated ratio-preserving viewport. Never save the lossy viewer preview in place of source files.

The workflow and component reviews favor a shared app shell, a persistent client label, independent export target, visible draft state and the Replay Viewer transport. The three proposals use Afterglow by Nori on osu!lazer at the same point in a replay. These are the visual references for implementation.

- [A · Canvas and layers](A.png) keeps the layer list, fixed-ratio preview and properties visible for precise edits.
- [B · Playtest](B.png) gives playback the most space. The selected layer has quick controls below the timeline.
- [C · Asset comparison](C.png) puts original and draft side by side with a searchable asset tray and shared playhead.

### Entry from Replay Viewer

See the [Replay Viewer context menu](replay-skin-edit.png) and [stable artwork proposal](stable-artwork-preview.png). The mockups use fictional data. A frame-size test measured 16:9 at 1600 × 1000 and 4:3 at 940 × 760 for every option. Test actual editor hit targets and exported placement separately when building the chosen design.

On an installed skin row or the active skin trigger, right-click or use Shift+F10 or the visible overflow menu, then **Edit**. Use an accessible shared menu and restore focus on Escape. An individual option in a native select is an unreliable context-menu target. Keep the current client visible in the trigger and list. Pass the exact opaque installation-scoped ID and source, never the name, path or UI index. Two copies of Afterglow in stable and lazer must open distinct drafts. Resolve the ID again against the current installation. A stale ID should offer a refresh, with no fallback to a different copy. An imported file or older cached asset needs explicit import or source selection.

Open a working copy, retain the current replay, skin and playhead, and offer a direct way back. Support the same action for keyboard users. Validate the client badge after a mode change and restart, plus the return path with a missing installation. The viewer passes the selected identity to the editor in Toolbox.

The UI review identified layer visibility and ordering as important in the comparison view, so C also includes **Layers**. Player reports of [editor scaling](https://github.com/ppy/osu/issues/25628) and [aspect differences](https://github.com/ppy/osu/discussions/14887) inform the fitting checks below.

## Product direction

**Keep the preview at the player's aspect ratio.** Store the target width and height independently of the editor window. Fit a centred rectangle inside the remaining workspace using the smaller of the available width and height scale factors. Convert pointer coordinates through the inverse preview transform. Changing the inspector width, opening a drawer or zooming the canvas must leave the exported placement unchanged. Test a 4:3 scene in a widescreen window and an ultrawide scene on a smaller monitor. Provide fit, actual size and a clean preview without tools.

**Give each target an honest export preview.** Start from a copy of an installed skin or an imported archive. Show custom, inherited, missing and intentionally transparent assets. Use the current replay and playhead for comparisons. Keep native layout edits separate from artwork edits. Preserve unrecognized content during a round trip.

- In **lazer mode**, choose the target screen and scope before adding an element. Expose placement, scale, order and component settings. Show why a dependency or duplicate rule makes a component unavailable.
- In **stable mode**, write only genuine configuration settings. Dragging supported mania handles can update `skin.ini`. A health bar has fixed placement rules. Make decorative adjustments on a copy of its artwork and preview clipping throughout the health range.
- Before export, list excluded layers, invalid paths, unsupported settings and affected file families. Give each client a separate output. Keep game installations and the live Realm database read-only.

## Maintaining the reference

The linked research uses a pinned client and matching resource package. When updating, compare registration, component attributes, placement filters, default layers, file format migrations and actual exported layouts. Retain a distinction between features observed in video, behavior inspected in source and proposed Toolbox features. Refresh resource links with the corresponding client package version. No source checkout, commercial artwork, player data or game screenshots are stored in this reference.
