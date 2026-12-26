# osu! Toolbox

Browse your osu!stable and osu!lazer scores, compare replays, check mapsets and edit skins in one desktop app. Add your game folders once and use them across Toolbox.

**[Download osu! Toolbox](https://github.com/acrawford0000/osu-toolbox/releases)** · [Getting started](#getting-started) · [Build from source](CONTRIBUTING.md)

![Score Explorer showing local plays in the dark theme](tests/score-explorer.spec.ts-snapshots/explorer-dark-win32.png)

## Getting started

1. Open [Releases](https://github.com/acrawford0000/osu-toolbox/releases) and choose the download for your operating system. If you choose the Windows portable ZIP, extract the whole archive and run `osu-toolbox.exe`.
2. Open **Score Explorer → Import scores → Detect installations**. Select **Add** for each folder you want, or choose **Add installation** to browse manually. You can use stable and lazer together.
3. Close osu! and choose **Scan scores**. Once the scan finishes, select a play to see its details, listen to the song or watch an available replay.

You can also try **Score Explorer → Try sample** before adding a game folder. Your imported history stays on your computer and works offline. Online features such as player history lookups need an internet connection.

Choose a [Home screen layout](docs/toolbox.md) in **Global Settings**. The carousel shows offline previews in your theme. You can also browse compact cards, group apps by task or set up four shortcuts.

## Explore your library

| App                                                         | What you can do                                                                                                                             |
| ----------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| [Playstyle Analyzer](docs/playstyle-analyzer.md)            | Inspect skills and supporting scores, check jump aim and compare confirmed tablet periods offline.                                          |
| [Score Explorer](docs/score-explorer.md)                    | Filter plays by player, mode or collection. Find scores worth retrying, compare players and explore your plays on the Score Map.            |
| [Tournament Client](docs/tournament-client.md)              | Run a best-of match offline and show a linked scoreboard in a separate capture window.                                                      |
| [Medal Browser](docs/medal-browser.md)                      | Search medal hints, check earned dates and browse saved player progress offline.                                                            |
| [Score Downloader](docs/score-explorer.md#score-downloader) | Browse Best, Pinned and #1 scores, watch public replays or import compatible plays into a game.                                             |
| [Replay Manager](docs/replay-manager.md)                    | Find local recordings, verify copies, favorite a play and open it in Replay Viewer.                                                         |
| [Collection Manager](docs/collection-manager.md)            | Edit local copies of stable and lazer collections, preview difficulties and restore prior versions.                                         |
| [Lyrics to Storyboard Generator](docs/lyric-storyboard.md)  | Turn timed text into an osu! storyboard and preview each cue offline.                                                                       |
| [Beatmap Auditor](docs/beatmap-auditor.md)                  | Check indexed .osu files for missing copies, changed revisions and matching contents.                                                       |
| [Beatmap Explorer](docs/beatmap-explorer.md)                | Explore every installed difficulty, including maps you haven’t played. Select a circle to inspect the mapset or press **/** to search.      |
| [Replay Viewer](docs/replay-viewer.md)                      | Open a recording or watch Auto. Compare two cursors on the same standard map, stack taiko lanes or watch four games in a synchronized grid. |
| [osu! Chart](docs/osu-chart.md)                             | Add players and compare their history over time. Hover over the chart to see the closest readings for each player.                          |
| [Music player](docs/music.md)                               | Select **Browse music** in the sidebar to search songs or shuffle a collection. Playback continues as you switch apps.                      |

## Create and review

- **[Skin Studio](docs/skin-studio.md)** lets you edit a working copy, mix elements from different skins and preview changes on a replay. Compare two skins side by side before exporting.
- **[Mapset Verifier](docs/mapset-verifier.md)** checks saved mapsets from stable or lazer. Jump to an issue on the timeline or compare difficulties in the matrix. [Check coverage](docs/mapset-verifier-parity.csv) is still evolving, so review skipped checks and consider the mapper’s intent.

## Make it yours

Use **Global Settings** to manage game folders, [updates](docs/updates.md), [performance stats](docs/performance.md) and an optional [osu! API connection](docs/shared-api.md). Choose a theme at the bottom of the sidebar.

![Theme picker with nine palettes](tests/themes.spec.ts-snapshots/picker-win32.png)

[Third-party notices](THIRD_PARTY_NOTICES.md)

osu! Toolbox is an independent community project unaffiliated with osu! or Monkeytype.
