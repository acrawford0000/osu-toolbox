# Toolbox app and component catalog

[Documentation](README.md) · [Choose a control](../DESIGN_SYSTEM.md) · [Search behavior](search.md) · [UI development](ui-development.md) · [Slint catalog](../packages/ui/native/README.md)

Generated from the launcher, public UI exports and showcase. Run `pnpm catalog --write` from the repository root after changing those sources. Run `pnpm catalog` to check without writing.

## Tauri apps

Open a route in the [Toolbox dev server](http://127.0.0.1:1420) after starting `pnpm dev`. The app name links to its guide. For Slint, look for a `native/` sibling in the module. Find active work in [briefs](briefs/) by ID.

<!-- prettier-ignore -->
| App guide | Toolbox route | Svelte source | Primary test |
| --- | --- | --- | --- |
| [Score Explorer](score-explorer.md) | [`#score-explorer`](http://127.0.0.1:1420/#score-explorer) | [Module](../modules/score-explorer/src) | [score-explorer.spec.ts](../tests/score-explorer.spec.ts) |
| [Player Progress](osu-chart.md) | [`#chart`](http://127.0.0.1:1420/#chart) | [Module](../modules/chart/src) | [osu-chart.spec.ts](../tests/osu-chart.spec.ts) |
| [Stats Signature](stats-signature.md) | [`#stats-signature`](http://127.0.0.1:1420/#stats-signature) | [Module](../modules/stats-signature/src) | [stats-signature.spec.ts](../tests/stats-signature.spec.ts) |
| [Mapset Verifier](mapset-verifier.md) | [`#mapset-verifier`](http://127.0.0.1:1420/#mapset-verifier) | [Module](../modules/mapset-verifier/src) | [mapset-verifier.spec.ts](../tests/mapset-verifier.spec.ts) |
| [Beatmap Explorer](beatmap-explorer.md) | [`#beatmap-explorer`](http://127.0.0.1:1420/#beatmap-explorer) | [Module](../modules/beatmap-explorer/src) | [beatmap-explorer.spec.ts](../tests/beatmap-explorer.spec.ts) |
| [PP Recommender](pp-recommender.md) | [`#pp-recommender`](http://127.0.0.1:1420/#pp-recommender) | [Module](../modules/pp-recommender/src) | [pp-recommender.spec.ts](../tests/pp-recommender.spec.ts) |
| [Replay Viewer](replay-viewer.md) | [`#replay-viewer`](http://127.0.0.1:1420/#replay-viewer) | [Module](../modules/replay-viewer/src) | [replay-viewer.spec.ts](../tests/replay-viewer.spec.ts) |
| [Score Downloader](score-downloader.md) | [`#score-downloader`](http://127.0.0.1:1420/#score-downloader) | [Module](../modules/score-downloader/src) | [score-downloader.spec.ts](../tests/score-downloader.spec.ts) |
| [Mapping tools](mapping-tools.md) | [`#mapping-tools`](http://127.0.0.1:1420/#mapping-tools) | [Module](../modules/mapping-tools/src) | [mapping-tools.spec.ts](../tests/mapping-tools.spec.ts) |
| [Skin Studio](skin-studio.md) | [`#skin-studio`](http://127.0.0.1:1420/#skin-studio) | [Module](../modules/skin-studio/src) | [skin-studio.spec.ts](../tests/skin-studio.spec.ts) |
| [Collection Manager](collection-manager.md) | [`#collection-manager`](http://127.0.0.1:1420/#collection-manager) | [Module](../modules/collection-manager/src) | [collection-manager.spec.ts](../tests/collection-manager.spec.ts) |
| [Medal Browser](medal-browser.md) | [`#medal-browser`](http://127.0.0.1:1420/#medal-browser) | [Module](../modules/medal-browser/src) | [medal-browser.spec.ts](../tests/medal-browser.spec.ts) |
| [Replay Manager](replay-manager.md) | [`#replay-manager`](http://127.0.0.1:1420/#replay-manager) | [Module](../modules/replay-manager/src) | [replay-manager.spec.ts](../tests/replay-manager.spec.ts) |
| [Beatmap Sync](beatmap-sync.md) | [`#beatmap-sync`](http://127.0.0.1:1420/#beatmap-sync) | [Module](../modules/beatmap-sync/src) | [beatmap-sync.spec.ts](../tests/beatmap-sync.spec.ts) |
| [Beatmap Auditor](beatmap-auditor.md) | [`#beatmap-auditor`](http://127.0.0.1:1420/#beatmap-auditor) | [Module](../modules/beatmap-auditor/src) | [beatmap-auditor.spec.ts](../tests/beatmap-auditor.spec.ts) |
| [Lyrics to Storyboard Generator](lyric-storyboard.md) | [`#lyric-storyboard`](http://127.0.0.1:1420/#lyric-storyboard) | [Module](../modules/lyric-storyboard/src) | [lyric-storyboard.spec.ts](../tests/lyric-storyboard.spec.ts) |
| [Playstyle Analyzer](playstyle-analyzer.md) | [`#playstyle-analyzer`](http://127.0.0.1:1420/#playstyle-analyzer) | [Module](../modules/playstyle-analyzer/src) | [playstyle-analyzer.spec.ts](../tests/playstyle-analyzer.spec.ts) |
| [Tournament Client](tournament-client.md) | [`#tournament-client`](http://127.0.0.1:1420/#tournament-client) | [Module](../modules/tournament-client/src) | [tournament-client.spec.ts](../tests/tournament-client.spec.ts) |
| [PP Counter](pp-counter.md) | [`#pp-counter`](http://127.0.0.1:1420/#pp-counter) | [Module](../modules/pp-counter/src) | [pp-counter.spec.ts](../tests/pp-counter.spec.ts) |

## Shared screens

Open these from the Toolbox window. Use the screen ID with `pnpm task:start` or `pnpm context`.

<!-- prettier-ignore -->
| Screen ID and guide | Svelte source | Primary test |
| --- | --- | --- |
| [toolbox](toolbox.md) | [App.svelte](../apps/desktop/toolbox/src/App.svelte) | [home.spec.ts](../tests/home.spec.ts) |
| [global-settings](toolbox.md#global-settings) | [GlobalSettings.svelte](../packages/api-bridge/src/GlobalSettings.svelte) | [global-settings.spec.ts](../tests/global-settings.spec.ts) |
| [music](music.md) | [MusicBrowser.svelte](../packages/ui/src/components/MusicBrowser.svelte) | [playback.spec.ts](../tests/playback.spec.ts) |

## Tauri components

Import through `@osu-toolbox/ui`. Open `pnpm showcase` for live examples. The component name links to its implementation and the example links to a rendered use. Run `pnpm ui:find <name>` for props and consumers.

<!-- prettier-ignore -->
| Component | Usage notes | Showcase example |
| --- | --- | --- |
| [AppCarousel](../packages/ui/src/components/AppCarousel.svelte) | [Home layouts](../DESIGN_SYSTEM.md#home-layouts) | [HomeExamples.svelte](../apps/showcase/src/HomeExamples.svelte) |
| [AppShell](../packages/ui/src/components/AppShell.svelte) | [Collection workspaces](../DESIGN_SYSTEM.md#collection-workspaces) | [App.svelte](../apps/showcase/src/App.svelte) |
| [AssetTile](../packages/ui/src/components/AssetTile.svelte) | [Asset editing](../DESIGN_SYSTEM.md#asset-editing) | [History.svelte](../apps/showcase/src/History.svelte) |
| [AtlasWorkspace](../packages/ui/src/components/AtlasWorkspace.svelte) | [Playback and details](../DESIGN_SYSTEM.md#playback-and-details) | [History.svelte](../apps/showcase/src/History.svelte) |
| [AudioPlayer](../packages/ui/src/components/AudioPlayer.svelte) | [Playback and details](../DESIGN_SYSTEM.md#playback-and-details) | [History.svelte](../apps/showcase/src/History.svelte) |
| [Badge](../packages/ui/src/components/ui/badge/badge.svelte) | [Public inventory](../DESIGN_SYSTEM.md#public-inventory) | [Controls.svelte](../apps/showcase/src/Controls.svelte) |
| [BeatmapStats](../packages/ui/src/components/BeatmapStats.svelte) | [Public inventory](../DESIGN_SYSTEM.md#public-inventory) | [Workspace.svelte](../apps/showcase/src/Workspace.svelte) |
| [Brand](../packages/ui/src/components/Brand.svelte) | [Public inventory](../DESIGN_SYSTEM.md#public-inventory) | [App.svelte](../apps/showcase/src/App.svelte) |
| [Button](../packages/ui/src/components/ui/button/button.svelte) | [Public inventory](../DESIGN_SYSTEM.md#public-inventory) | [App.svelte](../apps/showcase/src/App.svelte) |
| [Checkbox](../packages/ui/src/components/Checkbox.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [History.svelte](../apps/showcase/src/History.svelte) |
| [ClientSelect](../packages/ui/src/components/ClientSelect.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [Controls.svelte](../apps/showcase/src/Controls.svelte) |
| [Collection](../packages/ui/src/components/Collection.svelte) | [Collection workspaces](../DESIGN_SYSTEM.md#collection-workspaces) | [Workspace.svelte](../apps/showcase/src/Workspace.svelte) |
| [CollectionPicker](../packages/ui/src/components/CollectionPicker.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [Controls.svelte](../apps/showcase/src/Controls.svelte) |
| [ComparisonFields](../packages/ui/src/components/ComparisonFields.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [Controls.svelte](../apps/showcase/src/Controls.svelte) |
| [ComparisonPanel](../packages/ui/src/components/ComparisonPanel.svelte) | [Comparing two results](../DESIGN_SYSTEM.md#comparing-two-results) | [Workspace.svelte](../apps/showcase/src/Workspace.svelte) |
| [ComparisonRow](../packages/ui/src/components/ComparisonRow.svelte) | [Comparing two results](../DESIGN_SYSTEM.md#comparing-two-results) | [Workspace.svelte](../apps/showcase/src/Workspace.svelte) |
| [ConnectionGraph](../packages/ui/src/components/ConnectionGraph.svelte) | [Playback and details](../DESIGN_SYSTEM.md#playback-and-details) | [History.svelte](../apps/showcase/src/History.svelte) |
| [ContextAction](../packages/ui/src/components/ContextAction.svelte) | [Asset editing](../DESIGN_SYSTEM.md#asset-editing) | [History.svelte](../apps/showcase/src/History.svelte) |
| [CopyAction](../packages/ui/src/components/CopyAction.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [Controls.svelte](../apps/showcase/src/Controls.svelte) |
| [Dialog](../packages/ui/src/components/Dialog.svelte) | [Public inventory](../DESIGN_SYSTEM.md#public-inventory) | [App.svelte](../apps/showcase/src/App.svelte) |
| [EventTimeline](../packages/ui/src/components/EventTimeline.svelte) | [Playback and details](../DESIGN_SYSTEM.md#playback-and-details) | [History.svelte](../apps/showcase/src/History.svelte) |
| [Field](../packages/ui/src/components/Field.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [Controls.svelte](../apps/showcase/src/Controls.svelte) |
| [FileButton](../packages/ui/src/components/FileButton.svelte) | [Before building a screen](../DESIGN_SYSTEM.md#before-building-a-screen) | [History.svelte](../apps/showcase/src/History.svelte) |
| [FilterPanel](../packages/ui/src/components/FilterPanel.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [Controls.svelte](../apps/showcase/src/Controls.svelte) |
| [HistoryChart](../packages/ui/src/components/HistoryChart.svelte) | [Shared app sidebar and history](../DESIGN_SYSTEM.md#shared-app-sidebar-and-history) | [History.svelte](../apps/showcase/src/History.svelte) |
| [HomeCards](../packages/ui/src/components/HomeCards.svelte) | [Home layouts](../DESIGN_SYSTEM.md#home-layouts) | [HomeExamples.svelte](../apps/showcase/src/HomeExamples.svelte) |
| [Icon](../packages/ui/src/components/Icon.svelte) | [Public inventory](../DESIGN_SYSTEM.md#public-inventory) | [App.svelte](../apps/showcase/src/App.svelte) |
| [Identity](../packages/ui/src/components/Identity.svelte) | [Shared app sidebar and history](../DESIGN_SYSTEM.md#shared-app-sidebar-and-history) | [History.svelte](../apps/showcase/src/History.svelte) |
| [InputLights](../packages/ui/src/components/InputLights.svelte) | [Replay and media controls](../DESIGN_SYSTEM.md#replay-and-media-controls) | [App.svelte](../apps/showcase/src/App.svelte) |
| [InputTimeline](../packages/ui/src/components/InputTimeline.svelte) | [Replay and media controls](../DESIGN_SYSTEM.md#replay-and-media-controls) | [App.svelte](../apps/showcase/src/App.svelte) |
| [LabelValue](../packages/ui/src/components/LabelValue.svelte) | [Collection workspaces](../DESIGN_SYSTEM.md#collection-workspaces) | [Workspace.svelte](../apps/showcase/src/Workspace.svelte) |
| [Layout](../packages/ui/src/components/Layout.svelte) | [Collection workspaces](../DESIGN_SYSTEM.md#collection-workspaces) | [App.svelte](../apps/showcase/src/App.svelte) |
| [LibrarySearch](../packages/ui/src/components/LibrarySearch.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [Controls.svelte](../apps/showcase/src/Controls.svelte) |
| [MediaCard](../packages/ui/src/components/MediaCard.svelte) | [Collection workspaces](../DESIGN_SYSTEM.md#collection-workspaces) | [Workspace.svelte](../apps/showcase/src/Workspace.svelte) |
| [MediaControl](../packages/ui/src/components/MediaControl.svelte) | [Replay and media controls](../DESIGN_SYSTEM.md#replay-and-media-controls) | [App.svelte](../apps/showcase/src/App.svelte) |
| [MediaCover](../packages/ui/src/components/MediaCover.svelte) | [Collection workspaces](../DESIGN_SYSTEM.md#collection-workspaces) | [Workspace.svelte](../apps/showcase/src/Workspace.svelte) |
| [MediaRow](../packages/ui/src/components/MediaRow.svelte) | [Related collections](../DESIGN_SYSTEM.md#related-collections) | [Workspace.svelte](../apps/showcase/src/Workspace.svelte) |
| [Metrics](../packages/ui/src/components/Metrics.svelte) | [Public inventory](../DESIGN_SYSTEM.md#public-inventory) | [App.svelte](../apps/showcase/src/App.svelte) |
| [Modal](../packages/ui/src/components/Modal.svelte) | [Playback and details](../DESIGN_SYSTEM.md#playback-and-details) | [History.svelte](../apps/showcase/src/History.svelte) |
| [NavItem](../packages/ui/src/components/NavItem.svelte) | [Public inventory](../DESIGN_SYSTEM.md#public-inventory) | [App.svelte](../apps/showcase/src/App.svelte) |
| [Note](../packages/ui/src/components/Note.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [App.svelte](../apps/showcase/src/App.svelte) |
| [PageHeader](../packages/ui/src/components/PageHeader.svelte) | [Public inventory](../DESIGN_SYSTEM.md#public-inventory) | [App.svelte](../apps/showcase/src/App.svelte) |
| [Pager](../packages/ui/src/components/Pager.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [Workspace.svelte](../apps/showcase/src/Workspace.svelte) |
| [Panel](../packages/ui/src/components/Panel.svelte) | [Public inventory](../DESIGN_SYSTEM.md#public-inventory) | [App.svelte](../apps/showcase/src/App.svelte) |
| [PlayedFilters](../packages/ui/src/components/PlayedFilters.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [Controls.svelte](../apps/showcase/src/Controls.svelte) |
| [PointAtlas](../packages/ui/src/components/PointAtlas.svelte) | [Playback and details](../DESIGN_SYSTEM.md#playback-and-details) | [History.svelte](../apps/showcase/src/History.svelte) |
| [PreviewFrame](../packages/ui/src/components/PreviewFrame.svelte) | [Asset editing](../DESIGN_SYSTEM.md#asset-editing) | [History.svelte](../apps/showcase/src/History.svelte) |
| [PreviewGrid](../packages/ui/src/components/PreviewGrid.svelte) | [Replay and media controls](../DESIGN_SYSTEM.md#replay-and-media-controls) | [App.svelte](../apps/showcase/src/App.svelte) |
| [PreviewWindow](../packages/ui/src/components/PreviewWindow.svelte) | [Replay and media controls](../DESIGN_SYSTEM.md#replay-and-media-controls) | [App.svelte](../apps/showcase/src/App.svelte) |
| [RailGroup](../packages/ui/src/components/RailGroup.svelte) | [Collection workspaces](../DESIGN_SYSTEM.md#collection-workspaces) | [Workspace.svelte](../apps/showcase/src/Workspace.svelte) |
| [RailItem](../packages/ui/src/components/RailItem.svelte) | [Collection workspaces](../DESIGN_SYSTEM.md#collection-workspaces) | [Workspace.svelte](../apps/showcase/src/Workspace.svelte) |
| [RangeField](../packages/ui/src/components/RangeField.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [Workspace.svelte](../apps/showcase/src/Workspace.svelte) |
| [ReplayTransport](../packages/ui/src/components/ReplayTransport.svelte) | [Replay and media controls](../DESIGN_SYSTEM.md#replay-and-media-controls) | [App.svelte](../apps/showcase/src/App.svelte) |
| [ReplayWorkspace](../packages/ui/src/components/ReplayWorkspace.svelte) | [Replay and media controls](../DESIGN_SYSTEM.md#replay-and-media-controls) | [App.svelte](../apps/showcase/src/App.svelte) |
| [Scoreboard](../packages/ui/src/components/Scoreboard.svelte) | [Scoreboards](../DESIGN_SYSTEM.md#scoreboards) | [History.svelte](../apps/showcase/src/History.svelte) |
| [SearchField](../packages/ui/src/components/SearchField.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [Controls.svelte](../apps/showcase/src/Controls.svelte) |
| [SearchPicker](../packages/ui/src/components/SearchPicker.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [Controls.svelte](../apps/showcase/src/Controls.svelte) |
| [Select](../packages/ui/src/components/Select.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [App.svelte](../apps/showcase/src/App.svelte) |
| [SkinRow](../packages/ui/src/components/SkinRow.svelte) | [Asset editing](../DESIGN_SYSTEM.md#asset-editing) | [App.svelte](../apps/showcase/src/App.svelte) |
| [SplitCollection](../packages/ui/src/components/SplitCollection.svelte) | [Related collections](../DESIGN_SYSTEM.md#related-collections) | [Workspace.svelte](../apps/showcase/src/Workspace.svelte) |
| [StateView](../packages/ui/src/components/StateView.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [App.svelte](../apps/showcase/src/App.svelte) |
| [Swatches](../packages/ui/src/components/Swatches.svelte) | [Public inventory](../DESIGN_SYSTEM.md#public-inventory) | [App.svelte](../apps/showcase/src/App.svelte) |
| [Table](../packages/ui/src/components/ui/table/table.svelte) | [Public inventory](../DESIGN_SYSTEM.md#public-inventory) | [Controls.svelte](../apps/showcase/src/Controls.svelte) |
| [TextEditor](../packages/ui/src/components/TextEditor.svelte) | [Asset editing](../DESIGN_SYSTEM.md#asset-editing) | [History.svelte](../apps/showcase/src/History.svelte) |
| [ToggleFilter](../packages/ui/src/components/ToggleFilter.svelte) | [Choosing a search control](../DESIGN_SYSTEM.md#choosing-a-search-control) | [Controls.svelte](../apps/showcase/src/Controls.svelte) |
| [ToolCard](../packages/ui/src/components/ToolCard.svelte) | [Public inventory](../DESIGN_SYSTEM.md#public-inventory) | [App.svelte](../apps/showcase/src/App.svelte) |
| [VolumeOverlay](../packages/ui/src/components/VolumeOverlay.svelte) | [Replay and media controls](../DESIGN_SYSTEM.md#replay-and-media-controls) | [App.svelte](../apps/showcase/src/App.svelte) |
| [WaveformAlign](../packages/ui/src/components/WaveformAlign.svelte) | [Replay and media controls](../DESIGN_SYSTEM.md#replay-and-media-controls) | [App.svelte](../apps/showcase/src/App.svelte) |
| [Welcome](../packages/ui/src/components/Welcome.svelte) | [Public inventory](../DESIGN_SYSTEM.md#public-inventory) | [App.svelte](../apps/showcase/src/App.svelte) |
