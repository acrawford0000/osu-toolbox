# Score Downloader

Open Score Downloader in Toolbox. Configure the shared osu! connection in Settings. Look up a player, choose the ruleset and browse Best (up to 200), Pinned or #1s. Public score listings can include unavailable replays. The Details button and the selection checkbox are independent.

In Tauri, choose **Beatmaps** to look up a difficulty ID or link. Use **View leaderboard** on a score to inspect the same difficulty. Each leaderboard lookup starts a fresh selection. Switching between Player scores and Beatmaps preserves their separate selections.

## Save or watch a replay

**Save & watch** downloads a verified recording once and opens it in Replay Viewer when the exact chart is ready. With one registered score database, game imports go there directly. With several, choose stable, lazer or both. Stable targets the first registered stable score database, including when importing into both games. An offline first installation stays unavailable. Toolbox leaves later stable databases alone.

**View replay** opens the recording without a game import. **Save .osr** and the batch export actions save separate files. Back to scores restores your selection.

## Import into a game

**Import into game**, **Download selected** and **Download all** check the replay revision separately in each chosen client. Missing mapsets are downloaded without video, checked for matching difficulty and set ID, and installed before the recording. If the online revision has changed, you may need the original map. A single recovered difficulty can be used in Viewer but never replaces a lazer set.

- Close stable for Windows imports. Toolbox backs up scores.db, installs missing maps into Songs, then stores compatible scores and original replays in Data/r. Lazer-only scores require lazer.
- Lazer manages its own Realm. Toolbox uses your configured launcher and may open the game. It checks that the exact map is active before sending the replay and refuses to replace a different local revision. If map confirmation times out, check the installation and retry. **Sent** means a replay is awaiting confirmation.
- **Downloads** shows both outcomes. **Partial** means one destination succeeded or accepted a replay and another could not. **Retry failed** skips successful destinations and incompatible stable formats. Score Explorer refreshes after a batch. If the game still holds its database, close it and scan scores.

Toolbox waits up to 45 seconds for the exact map and up to eight seconds for the recording. If the launcher exits with an error, Toolbox keeps checking until the game confirms the import or the wait expires. An unconfirmed failure appears in **Downloads**. Check the selected installation, then use **Retry failed**. A clean launcher exit alone leaves an unconfirmed recording marked **Sent**. Check the game before sending it again.

Score Explorer checks registered installations after import, at startup and on return. Use Scan scores after the client has finished importing. Saving .osr files alone does not add scores to a game. Rate-limited requests wait and retry. Cancellation keeps completed items.

To choose download sources, open [Beatmap mirrors](toolbox.md#choose-beatmap-mirrors) in Toolbox Global Settings. If every source is disabled, existing maps stay available. Enable one and retry to fetch a missing set.

## Ownership and checks

The [screen](../modules/score-downloader/src/Program.svelte) owns the workflow. The [queue](../modules/score-downloader/src/queue.svelte.ts) coordinates parallel transfers using the [shared connection](shared-api.md). The [Tauri adapter](../packages/score-bridge/src/managed/downloader.rs) calls the shared services. [Toolbox](../apps/desktop/toolbox/) mounts the module at `#score-downloader`.

Use `pnpm test:affected --spec tests/score-downloader.spec.ts` to exercise the [browser scenarios](../tests/score-downloader.spec.ts). Check cancel and retry, duplicate selection across pages, missing map recovery and Back from [Replay Viewer](replay-viewer.md). Browser fixtures cannot verify an installed game launcher. Keep desktop import checks on disposable data and record any unverified handoffs in the [roadmap](../TODO.md).
