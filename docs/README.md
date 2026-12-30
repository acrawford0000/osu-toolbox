# osu! Toolbox documentation

Start with the [player guide](../README.md) for downloads and first launch. The [app and component catalog](catalog.md) connects launcher names to guides, modules, Toolbox routes, browser tests and the public Tauri controls. Use the [Slint library](../packages/ui/native/README.md) for native components and galleries.

## Find the right starting point

| I need to…                           | Start here                                           | Then check                                                                                                                                           |
| ------------------------------------ | ---------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| Understand an app                    | [App catalog](catalog.md#tauri-apps)                 | [Current briefs](briefs/) and the [open roadmap](../TODO.md)                                                                                         |
| Trace Home, Global Settings or Music | [Shared screens](catalog.md#shared-screens)          | Try `pnpm task:start music --topic collections` or `pnpm context global-settings --topic installations`                                              |
| Change a Tauri screen                | [Fast UI development](ui-development.md)             | [Design system](../DESIGN_SYSTEM.md) and [component catalog](catalog.md#tauri-components)                                                            |
| Compare searches and pickers         | [Search behavior plan](search.md)                    | [Score Explorer](score-explorer.md), [Replay Viewer](replay-viewer.md), [Music](music.md) and [Collection Manager](collection-manager.md)            |
| Work on Slint                        | [Native components](../packages/ui/native/README.md) | [Integration](slint-port.md), [journeys](slint-workflows.md) and [coverage](slint-coverage.md)                                                       |
| Trace a command or data change       | [Architecture](architecture.md)                      | [Backend discovery](../BACKEND.md) and the [capability map](extraction.json)                                                                         |
| Add an app                           | [App lifecycle](new-program.md)                      | [Brief template](briefs/TEMPLATE.md), [app guide example](mapset-verifier.md) and [verification](../CONTRIBUTING.md#verify-a-change)                 |
| Coordinate agents                    | [Repository instructions](../AGENTS.md)              | [Agent setup](agent-setup.md), [task tools](development-tools.md#task-tools) and [shared UI sessions](ui-development.md#one-owner-per-shared-server) |
| Test, investigate or release         | [Development commands](development-tools.md)         | [Contribution guide](../CONTRIBUTING.md), [updates](updates.md) and [third-party notices](../THIRD_PARTY_NOTICES.md)                                 |

## Shared systems

- **Window and playback** — [Home and navigation](toolbox.md), [music and collections](music.md), [replay renderer](../crates/replay-renderer/README.md) and [performance counters](performance.md).
- **Installation data** — [Storage ownership](shared-score-storage.md), [startup checks](score-explorer.md#update-saved-scores), [beatmap catalog](beatmap-catalog.md), [collection readers](../runtime/lazer/COLLECTIONS.md) and [account access](shared-api.md).
- **Analysis** — [Gameplay tags](gameplay-tags.md), [atlas](atlas.md), [score backend](score-explorer-backend.md) and [mapset verification maintenance](mapset-verifier-maintenance.md).
- **Measurements** — [Beatmaps](beatmap-benchmark.md), [osu-sync comparison](osu-sync-comparison.md), [cards](card-benchmark.md), [gameplay](gameplay-benchmark.md) and [replay grid](../tooling/native-grid/README.md).

## Keep information in one place

| Information                                             | Home                                                                                                                                                         |
| ------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Current behavior, host differences, recovery and checks | App guide. Keep user steps first and link shared services.                                                                                                   |
| Reusable controls, design rules and examples            | Public UI package, design system and showcase. Update the generated index with `pnpm catalog --write`.                                                       |
| Current scope, decision, blocker or handoff             | One [working brief](new-program.md#maintain-the-working-brief) per active effort. Replace stale notes and link long investigations.                          |
| Unfinished behavior or verification                     | [TODO.md](../TODO.md). Describe what a user should be able to do and how to check it. Remove finished work.                                                  |
| Shipped outcomes and investigation evidence             | Release notes for players. Put reproducible technical findings with the relevant guide or benchmark and link them from the brief. Never include player data. |
