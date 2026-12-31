# osu! Toolbox

osu! Toolbox brings 14 apps for osu!stable and osu!lazer together on your desktop. Find a play where you almost got a full combo, loop the tricky part of the replay, or build a practice collection from your favorite maps.

**[Download osu! Toolbox](https://github.com/acrawford0000/osu-toolbox/releases)** · [Getting started](#getting-started) · [Browse the apps](#browse-the-apps) · [Build from source](CONTRIBUTING.md)

![osu! Toolbox home screen with Replay Viewer selected in the app list and a preview of two plays on the same beatmap](docs/images/toolbox-home.png)

## Getting started

1. **Download Toolbox.** Choose the **Tauri** build for your system on the [Releases page](https://github.com/acrawford0000/osu-toolbox/releases). On Windows, run the installer or extract the entire portable ZIP and open `osu-toolbox.exe`. Files with `-slint-` in the name are preview builds.
2. **Try a sample (optional).** Open **Score Explorer → Try sample** to explore fictional scores without adding a game folder.
3. **Add your game folders.** In **Score Explorer**, choose **Import scores → Detect installations**. Select **Add** beside each folder you want, or use **Add installation** to browse. You can add both stable and lazer.
4. **Find a play.** Close osu! and choose **Scan scores**. Once the scan finishes, pick a score to see the details, play the song or watch the replay if one is available.

Your imported scores stay on your computer, so you can browse them offline. For online features like looking up another player’s scores, set up the [osu! API connection](docs/shared-api.md) in **Global Settings**.

## Browse the apps

Press **/** on the home screen to search by name or task. Select an app to preview it, then press **Enter** to open it. The star beside **Open** adds it to your favorites.

| App                                                        | What you can do                                                                                        |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------ |
| [Beatmap Sync](docs/beatmap-sync.md)                       | Compare stable and lazer beatmaps offline and check source sizes before a transfer.                    |
| [Beatmap Auditor](docs/beatmap-auditor.md)                 | Find missing files, changed beatmaps and duplicates across game folders.                               |
| [Beatmap Explorer](docs/beatmap-explorer.md)               | Browse maps by mode or gameplay tag, including ones you haven’t played.                                |
| [Collection Manager](docs/collection-manager.md)           | Organize local copies of your collections, preview maps and restore earlier versions.                  |
| [Lyrics to Storyboard Generator](docs/lyric-storyboard.md) | Turn timed lyrics into an osu! storyboard and preview each line before exporting.                      |
| [Mapping tools](docs/mapping-tools.md)                     | Preview timing offsets in all four modes, edit a Toolbox copy and restore backups.                     |
| [Mapset Verifier](docs/mapset-verifier.md)                 | Spot timing conflicts and compare difficulties. [See what’s checked](docs/mapset-verifier-parity.csv). |
| [Medal Browser](docs/medal-browser.md)                     | Look up hints, see when you earned each medal and pick your next challenge.                            |
| [Music player](docs/music.md) (shared)                     | Use **Browse music** to shuffle a collection while you work in any app.                                |
| [Player Progress](docs/osu-chart.md)                       | Compare your progress with friends over time in any of the four game modes.                            |
| [Playstyle Analyzer](docs/playstyle-analyzer.md)           | Find your strongest skills and check your jump aim in replays.                                         |
| [Replay Manager](docs/replay-manager.md)                   | Find saved replays, check for identical copies and mark favorites to watch later.                      |
| [Replay Viewer](docs/replay-viewer.md)                     | Loop a tricky section, compare attempts or watch four replays in sync.                                 |
| [Score Downloader](docs/score-downloader.md)               | Browse a player’s best, pinned and #1 scores, then save or watch available replays.                    |
| [Score Explorer](docs/score-explorer.md)                   | Filter your plays by player, mode or collection and find near misses worth another try.                |
| [Skin Studio](docs/skin-studio.md)                         | Mix skin elements and compare two skins side by side on the same replay.                               |
| [Tournament Client](docs/tournament-client.md)             | Run a best-of match and open a separate scoreboard for your stream.                                    |

## Make it yours

Choose a [home screen layout](docs/toolbox.md) in **Global Settings → Home layout**. Keep the carousel shown above, switch to compact cards, group apps by task or set up four shortcuts. **Global Settings** also lets you manage game folders, [updates](docs/updates.md) and [performance stats](docs/performance.md).

Open the theme picker to choose a palette or follow your system’s light or dark setting.

![Toolbox theme picker with nine color palettes and a System option](tests/themes.spec.ts-snapshots/picker-win32.png)

[Documentation](docs/README.md) · [App and component catalog](docs/catalog.md) · [Roadmap](TODO.md) · [Third-party notices](THIRD_PARTY_NOTICES.md)

osu! Toolbox is an independent community project unaffiliated with osu! or Monkeytype.
