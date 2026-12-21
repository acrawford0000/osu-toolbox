# What a drag can save in osu!stable

**A stable health bar cannot be moved freely by rewriting `skin.ini`.** The game fixes the origin, fill behaviour and marker position. A full editor can still give the user a drag handle, but that handle must explain what it changes. Show the target client beside the preview and mark each handle **Layout**, **Artwork** or **Fixed**. This is an implementation proposal for Skin Studio.

## Export contract

| User goal                                                              | Stable result                                                                               | What to show during editing                                                                                                                  |
| ---------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| Move a health bar anywhere on screen                                   | No general position keys. A decorative frame can sometimes be shifted within its own image. | Outline the fixed fill and marker path. Drag only the decorative layer within the art canvas. Offer a real HUD transform in lazer mode.      |
| Move the hit area of an osu!mania stage                                | Update the appropriate `[Mania]` section for the selected `Keys` value.                     | Move connected stage hint and hit lighting together. Show the numeric value and the affected key count.                                      |
| Move the score, accuracy display or input overlay in standard gameplay | No general X/Y keys. Textures can change visible margins in limited cases.                  | Keep the origin visible. Changes to font advances and transparent margins can affect every glyph using the same prefix.                      |
| Change hit circle numbers and scoreboard text                          | Edit the relevant `[Fonts]` prefixes and overlap settings or replace the relevant assets.   | Preview 0–9, decimal point, percent, combo suffix and representative long and short values. Show other uses before changing a shared prefix. |
| Add a new counter, graph or conditional label                          | Stable has no general editor object model for these.                                        | Preserve the layer in the project and the compatible lazer layout. List it as excluded from the stable export.                               |
| Adjust the cursor hotspot                                              | `CursorCentre` switches the origin convention. It does not store a free hotspot.            | Preview the actual input location and the relationship between cursor, middle and trail.                                                     |

These limits follow the [stable configuration reference](https://osu.ppy.sh/wiki/en/Skinning/skin.ini), [interface assets](https://osu.ppy.sh/wiki/en/Skinning/Interface#scorebar) and [client comparison](https://osu.ppy.sh/wiki/en/Help_centre/Upgrading_to_lazer). Never write invented settings or silently bake a visual approximation into the user's original files.

## Worked example — a health bar

1. Load `scorebar-bg`, the static or numbered `scorebar-colour` frames and the marker or legacy ki images as one family. Keep native texture boundaries, including transparent borders, frame timing and both densities.
2. Draw the background from its fixed top-left origin. In the reference coordinate system, a skin with a marker starts the fill at (12, 12). Otherwise the offset is (5, 16). Simulate clipping at multiple health values. The marker follows the end of the crop. In mania the fill is rotated 90 degrees anticlockwise, scaled to 70% and located beside the stage. [Official positioning and animation rules](https://osu.ppy.sh/wiki/en/Skinning/Interface#scorebar)
3. Display **0%, 25%, 50%, 100%** and a short drain/recovery preview. If the artist moves a decorative portrait, update that layer's transform in the project and render a new background on export. Doing the same to the fill can change the apparent health percentage or clip the moving marker. Keep that operation separate and show the actual crop.
4. In lazer mode, a compatible HUD component has its own transform. Store that separately. When switching to stable, offer to keep the existing stable artwork, edit a copy or cancel. Never act as though the stable client will move the widget with the imported JSON.

A [reported legacy mania discrepancy](https://github.com/ppy/osu/issues/22362) illustrates why both clients need independent checks. The report is a regression case, not proof that the current release still has the bug.

## Stable mania handles

Use the [official mania section reference](https://osu.ppy.sh/wiki/en/Skinning/skin.ini#mania). Resolve the selected key-count section and its actual version before exposing controls. Convert pointer coordinates from the letterboxed viewport back through the stage transform. Keep native logical units and round integer fields only when writing the edit. A surface measured at 1080 screen pixels is not a 1080-unit `HitPosition` range.

| Handle or field           | Stored property                                     | Constraint                                                                                |
| ------------------------- | --------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| Stage left edge           | `ColumnStart`                                       | One horizontal origin. Keeping widths fixed moves the stage.                              |
| Column extent             | `ColumnRight`                                       | Drawing extent, not another origin.                                                       |
| Lane widths and gaps      | `ColumnWidth`, `ColumnSpacing`, `ColumnLineWidth`   | Preserve scalar/list conventions and boundary counts. Check special and split columns.    |
| Note height reference     | `WidthForNoteHeightScale`                           | Affects note proportions when column widths differ.                                       |
| Hit line                  | `HitPosition`                                       | A vertical integer. Stage hint and note lighting track it. The documented default is 402. |
| Stage lights              | `LightPosition`                                     | A separate vertical integer for `StageLight`. The documented default is 413.              |
| Judgement popup           | `ScorePosition`                                     | Vertical centre of hitbursts. This does not move the score readout.                       |
| Combo                     | `ComboPosition`                                     | Vertical centre of the stage combo display.                                               |
| Line and light dimensions | `BarlineHeight`, `LightingNWidth`, `LightingLWidth` | Apply to the relevant asset or column, not the entire display.                            |

For example, moving a 4K judgement line from 402 to 390 changes just the value token of `HitPosition` in the intended 4K section. An existing 7K block, an unrelated comment and the encoding of the file should survive unchanged. Validate transformations with upside-down play, side selection, split stages, non-uniform lanes, and versions where those settings differ. Disable unsupported handles when the client version or scope is ambiguous.

## A reversible file workflow

- Import to a private working project. Store original bytes and relative names separately from previews. Preserve inaccessible or unsupported settings in the project and flag unsafe paths before export. The current playback decoder intentionally keeps only a subset of assets, folds names and selects one rendering density. It cannot be the save format.
- Use an ordered document model. Keep unknown fields, repeated sections, comments, original case, spacing, encoding, BOM and newline convention. Show conflicts for duplicate effective keys. Edit a specific token or explicitly insert a missing field in the intended section. Include a byte-identical no-op save test.
- Support undo per gesture, recoverable drafts, reversion to the source and a file diff. Keep the original timing, asset origins and paired resolutions when rasterizing art. A missing sprite, inherited sprite and transparent one have distinct meanings. A hidden sprite must not reappear through fallback.
- Validate safe relative names, duplicate names after client normalization, file sizes and image dimensions. Keep arbitrary project files out of the game export. Preserve nested paths referenced by the skin. Offer a newly named [ZIP-based .osk](https://osu.ppy.sh/wiki/en/Client/File_formats#creating-.osz-and-.osk-files) with skin files at the archive root. Import into the target game explicitly. Never modify the live Realm store.
- Test a copy in the intended stable client. Reload the selected test skin using `Ctrl+Alt+Shift+S` and compare the same beatmap at the same time. Verify aspect ratio, SD and HD, gameplay, menus, ranking screen and hitsounds. Check [stable skinning FAQ](https://osu.ppy.sh/wiki/en/Skinning/FAQ), [taiko assets](https://osu.ppy.sh/wiki/en/Skinning/osu%21taiko) and attribution before sharing.

## Other editors worth inspecting

- [Ludeo’s osu! skin editor](https://github.com/Ludeo/osu-skin-editor) provides a useful comparison for working with stage geometry and asset composition.
- [OsuSkinMixer](https://github.com/rednir/OsuSkinMixer) is relevant to picking parts from multiple donor skins, especially related sample sets.
- [SkinForge](https://github.com/RiaLnN/SkinForge) documents a source-to-export workflow covering stable and lazer. Verify the specific revision and licensing before reusing any implementation.
