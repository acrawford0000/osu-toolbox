# Toolbox design system

Every desktop program, feature and internal preview uses [one public UI package](packages/ui/src/index.ts). Run `pnpm showcase` and open [the library](http://127.0.0.1:1421). Change the theme from the header. Try a keyboard-only dialog, enter a long name, filter the table to zero rows, and try the retry path on Patterns.

![Shared components in Explorer Dark](tests/foundation.spec.ts-snapshots/components-dark-win32.png)

## Before building a screen

Use the [complete Tauri catalog](docs/catalog.md#tauri-components) for source and showcase links, [live development](docs/ui-development.md) for the shared preview, and the [Slint catalog](packages/ui/native/README.md) for native equivalents. `pnpm ui:find "music search"` shows a control, rendered example and consumers.

For a new program, UI migration or major redesign, follow the [three-mockup process](AGENTS.md#get-the-users-design-choice-before-implementation). Use the workflow and reuse map from step 1 to prepare the options. Wait for the user's choice before implementing step 2.

1. Map the task, keyboard path, recovery and reusable controls. Involve reviewers according to [risk](AGENTS.md#route-by-risk). Read the inventory and inspect the existing source and showcase.
2. Compose public exports from `@osu-toolbox/ui`. Modules own workflow, content and placement. The host owns the window, navigation and active theme. A dense results view and a full-window editor can have different layouts.
3. When an interaction is missing, extend a shared variant if the behavior is the same. Put a new reusable component in `packages/ui` only after explaining the gap. Keep domain-specific interaction in the module. Never introduce another UI library without approval.
4. Update the inventory, live examples, relevant behavior checks and visual baselines together. Verify each consumer. A generated component needs the same review as hand-written code.

For Score Explorer migrations, review and reuse suitable Rust logic. Rebuild the UI with the shared components and nine approved palettes. Leave the original stylesheets and component tree behind.

Use `FileButton` for a single operator-selected local file. The button accepts the same file again after a failed read. Validate bytes and size in the feature before using the file. See History in the showcase.

## Choosing a search control

For shared score and replay filters, start with the public `Checkbox` for each mod and `Select` for an exclusive choice. Keep the mode and selected values in the query model. The [mod filter plan](docs/search.md#mod-filters) covers DT / NC equivalence, strict matching and the proposed Fun mods shortcut. A mixed group indicator would require a shared extension.

| Task                         | Start with                                        | State owner                                                                                                                  |
| ---------------------------- | ------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| Type free text               | `SearchField`, or `Field` for a specialized input | The screen owns the query. Keep clearing text distinct from resetting all filters.                                           |
| Choose a client or mode      | `Select`                                          | Use stable values and labels that distinguish game client, installation and recording source.                                |
| Find one item in a long list | `SearchPicker`                                    | The current picker resets its internal search when opened. Remembered searches across linked slots need session-owned state. |
| Search a library             | `LibrarySearch` and its optional controls         | The caller owns the query, source scope, collection and paging.                                                              |
| Choose a saved version       | `CollectionPicker` and `CopyAction`               | Retain the exact revision. Keep game collections and Toolbox copies distinct.                                                |
| Apply numeric limits         | `RangeField` plus a feature query model           | The query model validates bounds and missing data. Sorting by a number is separate from filtering by it.                     |
| Browse results               | `Pager`, `StateView` and `Note`                   | Keep selection and position on return. Distinguish unavailable, partial and empty results.                                   |

Compare the nearest existing screen before adding a prop. Keep the control independent of game data. The [search behavior plan](docs/search.md) records intended improvements and test cases separately from current APIs.

Use `ClientSelect` for game clients. Its empty value means All clients. Keep installation and recording-origin selectors separate. In `LibrarySearch`, binding `client` narrows the collection choices. In a `SearchPicker`, pass each option's scope separately from the label, bind the query to the comparison session, and use the filters snippet to change scope. Keep selected IDs per slot. Omitting the query binding gives transient search on each open.

Use `PlayedFilters` to compose mod buttons, optional ranges and played difficulty fields. Keep comparisons, score-only examples, saved exclusions and reset behavior in the calling feature. Use compact `SearchField` with `quick` in dense toolbars. Leave labels visible in dialogs.

Use `FilterPanel` to show more filters directly below the entire toolbar. Render its toggle inside the `toolbar` snippet, then put live controls in `children`. Escape in this group collapses it and returns focus. Keep the query, session state and reset policy in the app. Use `ComparisonFields` with the shared `numericInput` model for fields that edit comparison tokens in a search box. See [search behavior](docs/search.md).

Use `ToggleFilter` for a set of independently selectable boxes with two matching modes. Bind `selection` to the owning search session. Supply `modOptions()` from score-queries for the shared recording and score controls. Keep selected options visible when collapsing the list. Group related limits in `filter-pair` layouts inside `filter-limits` so a minimum and maximum always wrap together.

Use `activeCondition` for a restored condition that conflicts with the second matching mode and the exclusive choice. Provide a short explanation, a clear label and a callback. Clearing it preserves individual choices and returns focus to the first mode. The calling feature handles incompatible saved combinations before binding them.

## Collection workspaces

Use `CollectionPicker` for grouped game and Toolbox filters. Supply the existing game options, including the reset choice. The picker preserves the selected copy version when the head changes. Place `CopyAction` beside an exact revision to append it or start a named copy. Without a hash it creates an empty copy. Both use the host’s shared library provider. Keep music queues and game-only browsers on the default `LibrarySearch` path.

Use `LibrarySearch` for collection-aware searches in music, beatmaps and recordings. Pass the shared collection list and bind the selected ID. The optional `controls` snippet adds client and mode between the search and collection. Keep collection revisions and paging in the caller. Use `collectionChoices` for the same duplicate-name labels in specialized controls.

Use `SearchPicker` for a long, locally available list where only one value can be applied. Pass the stable ID in `value`, a readable `label` and optional searchable `detail` on each option. Its `SearchField` filters all words using `matchWords`. Escape preserves the selection. Arrow keys navigate and Enter selects. **Show more** focuses the first newly revealed choice. Escape and selection both return focus to the trigger. Short, fixed lists continue to use `Select`.

Use `SearchField` for one-line searches in libraries, pickers and comparison panes. It uses `Field` and adds a clear button that returns focus. Enable `quick` for the one active search destination that owns the slash shortcut. Keep the query on the left, filters on the right and pagination below results. Search timing, cancellation and filters belong to the app.

Use the [Patterns preview](apps/showcase/src/Workspace.svelte) for interactive examples. A collection needs separate keyboard targets for selection and secondary actions, plus a persistent detail surface that can be removed without clearing the selection. The launcher card and generic panels keep their existing roles.

- `AppShell` accepts a rail and footer. Put `RailItem` actions in labeled `RailGroup` sections. Use the shell actions for **Back to Toolbox** in embedded workspaces. The compact header exposes the same actions and a navigation drawer.
- `Collection` arranges cards with optional detail, pagination or a selection bar. `MediaCard` takes an accessible selection label, children and independent footer actions. `MediaCover` accepts a trusted image URL or falls back to a themed graphic. Its media foreground and shade stay readable across palettes.
- `Pager` owns keyboard navigation, boundary focus and the optional page-size selector. Keep the selector in the results footer beside the page buttons, including on single-page results. The footer reserves space for the widest range, page buttons and ellipses so changing pages keeps the arrows and selector in place. Let the footer wrap in narrow panels.
- `LabelValue` provides tabular type, emphasis and tone. Keep view switches immediately before the rightmost Back action in a page header. `RangeField` accepts bounded numeric values. Compact Field and Select keep accessible labels. Use password mode for secrets.
- Use `Layout` for toolbars, grouped controls, comparison rows and insets. Table density can be normal, compact or dense. Keep the same data, focus target and selection when changing presentations.

### Comparing two results

Keep search and filter toolbars consistent across apps. Start with the widest field for search, follow with player selectors in display order, then mode and any additional filters. Use compact controls with accessible names. Keep the same DOM and keyboard order when they wrap.

Use `ComparisonPanel` when a paged set of pairs needs filters, counts and a pager that stay visible while the results scroll. Give the results a descriptive `label`. Supply the `controls`, `summary` and `pagination` snippets as needed. A change to `pageKey` scrolls the results back to the start. Set `busy` while refreshing.

Use `ComparisonRow` for a single subject with two independently inspectable sides. Supply `heading`, `byline` and two records named `left` and `right`. Add artwork in `src`, a `meta` snippet and a short `tag` with optional `tagTitle` as needed. Each side has a `name`, a position `label` and up to four uniquely labeled `metrics` with a formatted `value` and optional `detail`. Set `empty` for a missing side. Supply `onclick` and an unambiguous `actionLabel` together to open a dialog. The app decides when to display a `lead` badge. For the denser presentation, render the same rows with `list` inside a three-column `Table.Body` with subject and side headings.

### Related collections

For a split inspector between search controls and a selection bar, use `inset` to reserve vertical space. A compact `MediaRow` can use `leading` for a checkbox and `selected` for the inspected row. Keep those two states independent.

Use `SplitCollection` for related lists with their own headings and scroll areas, such as recommendations and pins. Pass a per-session plain `positions` object with numeric `main` and `side` offsets to preserve the two scroll areas across navigation. Pass `resetKey` to reset only the main list on a filter or page change. In a panel with its own height, use `compact`. Use `MediaRow` for horizontal artwork with a title, byline, optional metrics and separate actions. For a tall results footer that combines a pager and a selection, set `stickyPager` to false on `ComparisonPanel` so it cannot cover table rows. The optional `open` control covers only the media area. Keep secondary buttons outside it. `MediaCover` size `tile` fills an existing frame with artwork or its fallback.

## Public inventory

These are selected usage notes. See [all exports and rendered examples](docs/catalog.md#tauri-components). Check the index with `pnpm catalog` and refresh it with `pnpm catalog --write`.

Props below are the intended composition surface. Read the exported source for exact TypeScript types. Content and actions are Svelte snippets.

| Export         | Use and contract                                                                                                                                                                                                                                                                                         |
| -------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `mountApp`     | Call once with the root Svelte component. Loads the shared stylesheet, applies the stored palette before mount and mounts at `#app`.                                                                                                                                                                     |
| `AppShell`     | One per window. Accepts `name`, `navigation`, `actions` and children. Supplies the brand, skip link, theme picker, main landmark and content width.                                                                                                                                                      |
| `Brand`        | Shared pink toolbox mark and osu! program name. Every host receives it through AppShell. Reuse the mark in the OS icon set.                                                                                                                                                                              |
| `ToolCard`     | Launcher or first-use feature with title, description, a Lucide icon and actions. Use the same hit-circle motif for every program.                                                                                                                                                                       |
| `Select`       | Native single choice with a visible label, unique value/label pairs in options and bind:value.                                                                                                                                                                                                           |
| `BeatmapStats` | Use inside an expanded difficulty inspector or play dialog. Apply play settings to the exact base revision at display time. Label base fallbacks. Show AR, CS, OD and HP to one decimal and stars to two. Supply the same exact-revision reader in both apps. Only the difficulty inspector shows SS PP. |
| `Metrics`      | Four related summaries. Supply items with unique labels, formatted values and optional explanatory notes.                                                                                                                                                                                                |
| `NavItem`      | Inside shell navigation. Pass `href`, `current`, `icon` and link text. Exactly one current page.                                                                                                                                                                                                         |
| `PageHeader`   | One visible page title. Pass `title`, optional `description` and `actions`.                                                                                                                                                                                                                              |
| `Layout`       | Choose `kind` of `stack` (default), wrapping `row` responsive two-column `grid`, `between` for opposing actions or `filters` for a responsive control row. Compose these instead of adding CSS to a program.                                                                                             |
| `Panel`        | Named section with `title`, optional `icon` and `action`, plus children. Use `joined` on sibling panels inside a `frame` layout to group related sections with a divider.                                                                                                                                |
| `Note`         | Supporting text. Set `live` for a concise non-urgent status change.                                                                                                                                                                                                                                      |
| `Icon`         | Choose a Lucide `name` from `IconName`. Sizes 14, 16, 18, 20, 24 and 32. Icons are decorative. Give an icon-only control its own accessible name.                                                                                                                                                        |
| `Button`       | Native button semantics by default. Use `onclick` for actions or `href` for navigation. Variants are default, secondary, outline, ghost and destructive. Sizes are sm, default, lg and icon-sm. Use `disabled` only with a clear reason.                                                                 |
| `Field`        | Text or search input with a visible `label`, `bind:value`, optional `placeholder`, `disabled`, `error` and `bind:ref`. The error is linked to its input. Restore focus with the ref after clearing a filter.                                                                                             |
| `Badge`        | Short labels. Variants are default, secondary, outline, success, info, warning and destructive. Always name the status.                                                                                                                                                                                  |
| `Dialog`       | `trigger`, contextual `triggerLabel` for repeated actions, optional `icon`, `title`, `description`, optional children. Supply `confirm` and `onconfirm` together for an action, plus `destructive` when relevant. Escape cancels and returns focus. Use a separate progress view for long work.          |
| `Table`        | Compose Root, Header, Body, Row, Head and Cell. Name the table with `aria-label`, use `scope` for headings and a stable row key. Set `wrap` for long titles and `numeric` for tabular figures on Cell. Caption and Footer are available for summaries. Horizontal overflow becomes keyboard scrollable.  |
| `Welcome`      | A sparse first-use screen with `title`, `description` and optional `action`.                                                                                                                                                                                                                             |
| `StateView`    | Inline `kind` of empty, loading or error. Supply `title`, `description` and an optional retry, reset or cancel `action`. Preserve focus when content changes.                                                                                                                                            |
| `Swatches`     | Developer reference for every color role in the active palette.                                                                                                                                                                                                                                          |

### Example

```svelte
<script lang="ts">
  import { Button, SearchField, Layout, PageHeader } from '@osu-toolbox/ui';
  let filter = $state('');
</script>

<PageHeader title="Library" />
<Layout>
  <SearchField label="Filter library" bind:value={filter} />
  <Layout kind="row">
    <Button variant="outline" disabled={!filter} onclick={() => (filter = '')}>Clear filter</Button>
  </Layout>
</Layout>
```

## Style ownership

- [tokens.css](packages/ui/src/tokens.css) owns 45 semantic color entries and the base radius. [styles.css](packages/ui/src/styles.css) maps them to Tailwind, loads local Inter Variable and handles focus and reduced motion. Keep styles within the package. Use the Tailwind spacing scale, shared type hierarchy and sizes. Only use computed geometry for a documented layout or visualization need.
- The System preference follows device changes. Explorer Dark and Explorer Light are the system pair. Seven other palettes are selectable in every shell. The setting persists per webview origin. There is no dependency on Score Explorer, a network request or a shared database.
- Use `brand` only for palette samples and decoration. Use `primary` for interactive emphasis, `ring` for focus, `field` for input surfaces and `input` for their boundaries. Pair a solid fill with its foreground role. Reserve `border` for subtle dividers. Error text accompanies the invalid outline.
- Use `primary` for one series, `chart-1` through `chart-5` in stable order for comparisons and the chart surface, axis, cursor and grid tokens for supporting elements. Provide labels, distinct shapes, patterns or line styles. Use separating strokes for adjacent colors. Do not rely on hue to distinguish series, clients or outcomes.
- Keep normal text at 4.5∶1 or better, meaningful controls, focus and graphics at 3∶1 or better. Test against each actual surface, including hover and selection. See [text contrast](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html) and [non-text contrast](https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast.html).
- For new themes, add a named choice and scheme in `theme.ts`, supply every palette entry, and verify preview, persistence, defaults, status tints and chart colors. Preserve source attribution. For a new role update tokens, Tailwind mapping, Swatches and contrast tests together.

## Adding a primitive

Inspect local wrappers first. The shadcn MCP returns Svelte examples for reference. Only the shared library has a [components.json](packages/ui/components.json). For an approved addition run `pnpm --filter @osu-toolbox/ui exec shadcn-svelte add <component> --no-deps-install`. Never overwrite curated code in bulk. Review generated imports, replace `$lib` paths with package-relative imports, retain accessible ref forwarding, normalize variants and semantic tokens, and review dependency changes before `pnpm install`. Keep a narrow public export with typed props. Do not expose raw styling as an app extension point.

## Verification

`pnpm check:ui` checks the public inventory, shell setup, shared color literals, source boundaries and negative fixtures. Dynamic code still needs review. `pnpm build && pnpm test` exercises both built surfaces, keyboard behavior, responsive layouts, automated accessibility and every palette. On Windows, compare both themes and the picker against the committed Chromium screenshots. Inspect diffs in `test-results` before accepting an intentional visual change with `pnpm test:visual`. Review and commit the new images. A failure is a reason to inspect the affected screen.

## Shared app sidebar and history

Every desktop app uses the same `AppShell` sidebar. Supply `name`, `rail`, and `settings`. Use `backToToolbox="#tools"` when embedded. The shell renders the app name, return link, app sections, optional footer, settings and theme in that order. On narrow windows the header retains the name and return link and the rest moves into the navigation drawer. Keep one module instance when switching apps. The internal showcase may retain its horizontal developer navigation.

Use `HistoryChart` for navigable time series with independent observations and exact per-series timestamps. Keep raw data available for cursor lookup even when visual marks are reduced. `Select` supports grouped options. `Identity` supplies a shared cover, avatar and text fallback. Use `Checkbox` for a labeled, independent option. Preview all four in the History section of the showcase.

## Playback and details

Use the shared `AudioPlayer` with the per-window `playback` controller. The controller owns the audio element and object URL independently of the active view, keeping the same track, position and volume across app changes. The host configures `playback.configure(music)` once. Every AppShell with a configured provider shows **Browse music** even before a track is selected. Pass an indexed `Song` to `playback.playSong(song)` from any program. Routes must keep pending requests alive. Use Stop or a newer selection to cancel. See [the shared contract](docs/music.md). No raw paths leave native code. The user can float, move and dock a player inside the current window.

Use `Layout kind="field-action"` for a labeled field with a bottom-aligned action such as Refresh collections. Choose `stackable-field-action` for longer controls that need separate rows below 24rem.

Use `Modal` when many existing triggers share one controlled, scrollable detail view. Keep the original results mounted, return focus to the opener and support Escape. Use `Dialog` for a confirmation or a single dedicated trigger. Shared dialogs fade in unless reduced motion is enabled. Closing is immediate so keyboard focus can return to the opener. Use `Layout kind="inset"` for modal forms, notices and actions. The sticky header provides its own spacing. Check alignment at both edges, including the bottom action row, in narrow and wide windows. See the History showcase.

Use `EventTimeline` for elapsed milliseconds in an ordered recording. Supply sorted events, selection and a keyboard-accessible list alongside it. Dense locations form buttons that cycle through nearby events. Use `MediaCover` with size `banner` for selected media and actions. The responsive `Layout` variants `inspector`, `details`, `review`, `item`, `selected` and `search` place evidence beside a list, group review actions and stack content in compact windows.

Use `AtlasWorkspace` to keep a filter bar, a full-height `PointAtlas` and one compact `MediaRow` together. Supply stable point coordinates and region paths via `AtlasData`. Filter by passing matching indices without repositioning the points. Bind the camera for return navigation, center it on explicit jumps and provide a synchronized keyboard-accessible list for dense datasets. Atlas land and dot tokens keep a dark, labeled map in every palette. Actions and selection use the current theme. See History in the showcase.

Use `ConnectionGraph` for a selected item and its strongest relationships. Give the group a `label`, pass a `center` with a short label, count in `value` and descriptive `detail`, and give each neighbor a unique `id` for `select`. The shared time charts have a chronological axis, while this graph uses line width and button diameter to show relative counts. Up to eight buttons surround the center, or four in narrow spaces. Supply a separate selector for the full list. The History showcase demonstrates keyboard selection.

## Replay and media controls

Use `PreviewWindow` for linked player windows. It sizes the canvas from the space between the selectors and transport. Reuse `ReplayTransport` for playback, frame stepping, event jumps and typed time. Supplying a window volume adds the seek rail, event markers and independent gain control. Numeric sliders include direct entry. Percentage controls use displayed units, frame controls count from one and clocks accept seconds or minutes with fractional seconds.

For compact `MediaRow` results with multiple score columns, use `spacedMetrics="wide"` to stack statistics under the media description when available width is tight. Use the default spacing for simple media lists. For a persistent selection below a canvas, `spacedMetrics="aligned"` gives three single-line metrics equal columns and stacks actions at a consistent width. Pair it with titled, truncated values. A short `status` can replace the byline for live feedback without adding a row.

Replay markers have separate rows for misses and breaks. Keep the event labels and seek targets available in both timeline sizes.

Use `PreviewGrid` for two or four equal, touching canvases. Fit 16:9 tiles to both dimensions with docked readouts outside the matrix. With four games and floating inputs, size each canvas to half the available width and height and let the renderer scale gameplay uniformly. For floating inputs, pass indexed positions and move callbacks with the adjacent snippet. Each panel moves over the whole stage without reserving space. The toolbar and transport leave the stage in native fullscreen. Main audio controls remain in the host. Use `ReplayTransport` with `seekBar` for a synchronized view without a second volume control.

Use `InputLights` for read-only key activity. Use paired rows for opposing hands and keep key labels visible with either skin or theme colors. Use `InputTimeline` for four-second key histories. Group related inputs by channel in comparisons and use separate dense timelines for independent viewports. Use `WaveformAlign` for a draggable two-track preview with an editable signed offset in milliseconds and an explicit apply action. Detachable timelines reuse `ReplayWorkspace` in timeline-only mode. See Playback and timeline controls in the Patterns showcase.

Use `ReplayWorkspace` for an interactive canvas paired with a persistent time range, markers, transport actions and optional inspection or comparison panes. Supply normalized `difficulty` bins for the solo graph. Waveform takes precedence when requested and the density rail remains available for unsupported charts. Set `fullscreenTimeline` on the solo workspace to show or hide its compact graph and pass the controls snippet’s `minimal` argument through to `ReplayTransport`. Leave this option unset in other layouts. Event selection remains independent of the playhead. The module supplies frames, seek policy, labels and domain actions. Use `VolumeOverlay` to expose temporary music and hitsound levels with Alt and the mouse wheel. Keep keyboard-accessible alternatives in the workspace. Use `MediaControl` for volume, size and color controls with an accessible name and visible value. Use `compactColor` for small player swatches without desktop sampling. Keep the fuller sampler for skin assets. Numeric `MediaControl` values are editable by default. A sample index slider can display a bounded `trend` with one entry per step. Use null for missing readings and display the scale and selected value beside it. Use `unit="time"` with milliseconds or `unit="frame"` with the actual frame number. In compact timelines keep the same seek range, miss actions and keyboard behavior. Group compared inputs by channel with A above B and grow the timeline to fit all rows. See Playback and timeline controls in the Patterns showcase.

### Asset editing

Use the optional `AssetTile` preview snippet for a read-only canvas, with the same thumbnail and large preview sizing as image files. Keep all interaction on the tile button or outside it. A separate sample control must never seek live playback.

Use `SkinRow` and `SkinSearch` for installed-skin selection in Replay Viewer and Skin Studio. The skin name selects directly. A separate centered **Skin 2** action is available with a Studio draft. Keep favorites and restore controls independent. Use `Layout kind="list-row"` for long selection lists with actions far from their labels. A full-width separator and a shared hover and focus background identify the row. For replay selection use the shared `ReplayBrowser` and `ReplaySearch` workflow with a separate filter instance per screen. Keep recording cards as the default and let users opt into Auto results.

Use `ContextAction` for an additional right-click or Shift+F10 action on a control. Provide the same destination in the library. Use `AssetTile` for image, sample, or HUD choices with a name and source detail. `TextEditor` edits plain text. Bind `ref` for focus and supply `file` with accepted extensions and a selection callback to use `openFile()` from a shared Button. The app validates the file before replacing text. `PreviewFrame` constrains canvases to an explicit ratio and shares normalized positioning, keyboard nudges and optional comparison split controls. Sized points can supply a local `matrix` around their first corner for transformed hit targets. Set `zoom` to a multiplier of the fitted preview for scrolling within the same frame. Use `Layout` with `sticky-actions` for persistent fullscreen controls. Supply `actions` for a point dialog opened by right-click, Shift+F10 or the Menu key. The callback receives the point ID and focus return button. Provide a visible equivalent. Draw presentation data from the app renderer. Keep controls and layout in the UI package. Use `Layout` with editor, compact, strip, scroll, tiles, small-grid and duo variants.

### Asset editing and linked previews

Use the `Layout` mixer for the current slot and alternatives. At narrow widths the controls stack. `AssetTile` accepts compact rows, source details, grouped frame URLs and a rate. Set play only when the motion preference permits it. Expose keyboard and visible equivalents for context actions. Keep a source's client visible in comparisons. For color commits use `MediaControl` with `commitColor` and the host sampler where available. Desktop sampling always starts from a user gesture. The OS controls any magnification and cancellation. Use the same `PreviewFrame` ratio in edit, presentation, comparison and linked windows.

## Home layouts

The History showcase includes a launcher switcher. Use `AppCarousel` for selecting an app and expanding an offline preview. The host provides the catalog, favorite IDs, and a local preview directory. The public theme picker supplies the active palette, including System changes. The showcase uses the illustration fallback. Use `HomeCards` for compact, task-grouped and editable shortcut layouts. Each layout uses the same destination links and artwork as `ToolCard`. The launcher variant of `AppShell` keeps the shared player and settings accessible in a horizontal header on wide displays.

### Scoreboards

Use `Scoreboard` for two sides with a shared target. Supply the displayed order and stable numeric identities for chart colors. Horizontal and stacked layouts show the last result. Score strip omits detail for cropping. Set `large` in a clean presentation window. Use `PreviewFrame fullscreen` for a control-free canvas fitted to the output window with its aspect ratio preserved. See History in the showcase.
