# Shared Slint components

Start here for native Toolbox and standalone screens. The files in this folder are the public Slint library. Import from the owning file. For the web UI use [the Svelte exports](../src/index.ts).

Run these from the repository root with Node 24 or newer. No app build, package install or game profile is needed for lookup.

```sh
node packages/ui/native/catalog.mjs search
node packages/ui/native/catalog.mjs Pager --from modules/medal-browser/native/view.slint
node packages/ui/native/catalog.mjs --json
node packages/ui/native/catalog.mjs --check
node --test packages/ui/native/catalog.test.mjs
```

An exact symbol returns its import, definition line, purpose and examples. Otherwise words narrow the list. Use `--from` with the intended Slint **file** to copy a relative import. JSON includes all direct consumers in the native source trees. Open the source for the current property types and callbacks.

## Choose a component

### Controls and themes

- [Action ActionVariant ActionSize](controls.slint) — Buttons and selectable rows. Use primary for the main action, ghost for quiet actions, destructive for removal and row with row-selected for a choice.
- [Panel Heading Copy Note](controls.slint) — Surface, title, body and muted helper text. Use the existing typography and spacing of the surrounding screen.
- [FocusRing ControlColors ThemeSample](controls.slint) — Keyboard focus, semantic status colors and theme swatches.
- [Palette](palette.slint) — Generated theme tokens. Also available through controls.slint. Edit the source tokens and use generate.mjs to update this file.
- [ThemePicker ThemeDialog ThemeState](theme.slint) — Theme choice and dialog. The host resolves System, synchronizes native widgets and persists the selection.
- [CheckBox Slider](adjustments.slint) — Boolean toggle or bounded numeric adjustment with keyboard control. Bind checked or value and provide an accessible label.

### Search, filtering and results

- [SearchField](search-field.slint) — Text query with clear, keyboard focus and slash shortcut. Use edited for live filtering or accepted for submit. Clear emits edited with an empty string and then cleared, so schedule the reset only once.
- [LibrarySearch](library-search.slint) — Search plus adjacent filters. Children follow the query in keyboard order. Use stack with space for two rows on compact screens.
- [SearchablePicker](searchable-picker.slint) — Choose one item from a searchable list. Return original model indices from filter so duplicate labels remain distinct.
- [PlayFilters](play-filters.slint) — Shared score and replay ranges for stars, PP, accuracy, mistakes, dates and mods.
- [ReplayFilters](play-filters.slint) — Filter editor with mode, order, collection, origin and validation. The host owns draft, apply and cancellation.
- [MediaCover](media-cover.slint) — Host-supplied artwork with thumbnail, banner and hero layouts and fallback imagery.
- [MediaCard](media-card.slint) — Selectable card with keyboard activation, independent nested actions and explicit focus restoration.
- [MediaRow](media-row.slint) — Compact media result with primary and optional secondary actions. Allocate height for its artwork and any footer.
- [MetricGrid](metric-grid.slint) — Read-only summary statistics. Align labels, values and notes by index. The grid changes from four to two columns below 570 px.
- [StateView StateKind](state-view.slint) — Empty, loading and error states with recovery actions such as retry or clear.
- [Pager](pager.slint) — Indexed pagination or cursor navigation. The caller commits page changes and page size.

### Host integration

- [NavigationHeader NavigationRail RailGroup RailItem NavigationMetrics](navigation.slint) — Shared sidebar, drawer and page header. Compose with the host's routes and keyboard navigation.
- [Settings Preferences](settings.slint) — Global settings surface and host-owned preferences.
- [MusicBar MusicState](music.slint) — Soundtrack player and host playback actions.
- [MetricsOptions MetricsOverlay MetricsState](metrics.slint) — Performance telemetry controls and overlay. For ordinary summary values use MetricGrid.

## Preview and exercise

Open a file below in the Slint extension or pass its absolute path to Slint MCP `check_slint`. With the matching Slint viewer installed, use `slint-viewer packages/ui/native/results-gallery.slint` and substitute either other filename. Check dark and light themes. These are offline example windows, never app imports.

- [Gallery](gallery.slint) — Cycle all nine palettes, switch status messages and reset the theme. Confirm the disabled reset and visible keyboard focus.
- [ResultsGallery](results-gallery.slint) — At 880 × 472 and 440 × 460, inspect the row, activate Pin on the card and confirm the inspected row stays selected. Change page size, page to the end, then press / and type an unmatched prefix. Clear search should restore page one and focus. Choose Loading, then Error, then Retry. Expect Ready with the collection retained.
- [PickerGallery](picker-gallery.slint) — At 720 × 500 and 400 × 500, type A on the player trigger. Choose the second Aki with arrows and Enter. The selected source index should be 2. Search for Z, try Enter, then Escape. The selection should remain unchanged and focus return to the trigger. Adjust the target with arrow keys, toggle full combo with Space and reset.

## Compose and verify

The galleries show live bindings and callbacks. Keep data access and session state with the caller.

1. Choose **one** search policy. On a submit-only screen keep draft text separate from the applied query. Route unhandled keys to `search.shortcut(e)` only in the active view. Call `search.focus-and-select()` when opening a picker. Avoid refocusing after each asynchronous result.
2. For two 40 px search rows give LibrarySearch 88 px including the gap. Bind the query and filter choices to the host. A changed filter normally starts at page zero. Restoring history should restore the saved query, filters, page and selection together.
3. For play filters copy the eleven strings into an editable model. Use the existing host validation and commit callbacks. See [native play filters](../../../apps/native/src/play_filters.rs) and [Replay Manager](../../../modules/replay-manager/native/view.slint). The gallery does not perform a library scan.
4. For indexed paging bind page, total and size. Handle step, jump and resize, which receives a **choice index**. With a cursor, leave size at zero and supply previous, next and summary. For images let the [host artwork loader](artwork.rs) own decoding.
5. Run `node packages/ui/native/catalog.mjs --check` after changes. It checks the inventory, local Slint imports, gallery boundaries and palette freshness. It does not compile Slint or run callbacks. Preview changed examples and exercise a real consumer in both hosts for behavioral changes. Check narrow and wide layouts, focus order, Escape, empty results and retry.

When adding an export, update the linked symbol list above, choose an example or a host consumer and rerun the checks. Keep the examples synthetic. See [the design system](../../../DESIGN_SYSTEM.md) for shared conventions.
