# Skin Studio research

This is a design and compatibility reference for a future Toolbox app. It covers the in-game editor, the components available to lazer layouts and the more limited placement settings that stable can save.

| Goal                             | Reference                                                                                                                                                                                |
| -------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Understand the editing flow      | [Video walkthrough and source notes](lazer-editor.md) with timestamps, selection, layers, undo, serialization, migration and export.                                                     |
| Find a component or its artwork  | [Element catalog](elements.md) with 65 source candidates, their data dependencies, placement restrictions and pinned references to drawables and art. A specific screen offers a subset. |
| Determine what a drag can export | [Stable editing and compatibility](stable.md) with a health-bar example, mania positioning keys, asset families and validation.                                                          |

## Product direction

**Keep the preview at the player's aspect ratio.** Store the target width and height independently of the editor window. Fit a centred rectangle inside the remaining workspace using the smaller of the available width and height scale factors. Convert pointer coordinates through the inverse preview transform. Changing the inspector width, opening a drawer or zooming the canvas must leave the exported placement unchanged. Test a 4:3 scene in a widescreen window and an ultrawide scene on a smaller monitor. Provide fit, actual size and a clean preview without tools.

**Give each target an honest export preview.** Start from a copy of an installed skin or an imported archive. Show custom, inherited, missing and intentionally transparent assets. Use the current replay and playhead for comparisons. Keep native layout edits separate from artwork edits. Preserve unrecognized content during a round trip.

- In **lazer mode**, choose the target screen and scope before adding an element. Expose placement, scale, order and component settings. Show why a dependency or duplicate rule makes a component unavailable.
- In **stable mode**, write only genuine configuration settings. Dragging supported mania handles can update `skin.ini`. A health bar has fixed placement rules. Make decorative adjustments on a copy of its artwork and preview clipping throughout the health range.
- Before export, list excluded layers, invalid paths, unsupported settings and affected file families. Give each client a separate output. Keep game installations and the live Realm database read-only.

## Maintaining the reference

The linked research uses a pinned client and matching resource package. When updating, compare registration, component attributes, placement filters, default layers, file format migrations and actual exported layouts. Retain a distinction between features observed in video, behavior inspected in source and proposed Toolbox features. Refresh resource links with the corresponding client package version. No source checkout, commercial artwork, player data or game screenshots are stored in this reference.
