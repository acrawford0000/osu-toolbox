# Tournament Client

Open **Create → Tournament Client** in [Toolbox](toolbox.md) or start the standalone app. The same desk works offline for either osu! client, or without a game installation. The operator supplies totals and decides which games count. Skip warmups.

## Run a series

1. Give the two sides distinct names of up to 40 characters. Choose an odd best-of from 1 to 15. **Start match** focuses the first total.
2. Optionally name the beatmap (128 characters). Tab through the two totals. Each accepts 1–12 decimal digits, including zero. Check the draft winner, then choose **Record result**. A tie logs both totals, keeps the title and replays the same map without awarding a point.
3. **Swap sides** moves each team with its draft, points and history. **Edit teams** corrects names throughout the series. **Pause** shows intermission and locks scoring until **Resume**.
4. **Undo last** returns a result to the inputs. Confirm replacement of an existing draft. **Correct** edits an older result and recalculates the series, including later map numbers. A change that would leave games after a win is blocked. Undo later results first.
5. The first team to the displayed target wins. Recording stops until a correction or undo reopens the series. **New match** clears this match after confirmation, including the audience view. The layout stays selected.

## Show the score

Choose **Open scoreboard**. Capture the separate scoreboard window with [Window Capture](https://obsproject.com/kb/window-capture-sources). Use F11 or Alt+Enter for fullscreen. Horizontal shows paired sides, Stacked uses rows and Score strip puts a short overlay at the top for cropping. The strip is opaque. The window has no controls or private draft fields. Change Layout or the shared theme during play. The linked window updates automatically, even during intermission.

Reopen the window if disconnected. After ten seconds without a response the view waits for the operator. The operator can return to Toolbox without ending the session. Use one operator window. If another window changes the save, load it or confirm which copy to keep. Saves are local to the host and profile. There is no cross-host sync or archive. Reload restores the last saved draft, results, pause state, side order and layout. Retry failed saves before closing. Unreadable data requires explicit replacement.

## Boundaries and verification

- [Program](../modules/tournament-client/src/Program.svelte) owns setup, recovery and the single localStorage record `osu-toolbox.tournament-client.v1`. [Match logic](../modules/tournament-client/src/match.ts) validates recovery and derives series totals from recorded results. No game files, credentials or external match operations are needed. The [official endpoint](https://osu.ppy.sh/docs/#matches-get-match) returns paginated events. The [shared client](shared-api.md) lacks a match reader and event history alone cannot adjudicate warmups. No API call was made.
- [Window bridge](../packages/score-bridge/src/managed/preview.rs) restricts the scoreboard to the app origin, a UUIDv4 session and preview-only IPC. The ten-window cap includes other previews. [Link](../modules/tournament-client/src/link.ts) uses sessionStorage key `tournament.output` and a session-specific BroadcastChannel. Only presentation data and palette identifiers are published. No streaming server is involved.
- The user delegated design selection. A paired operator desk ranked first and C contributed the large spectator display. Both use the shared [Scoreboard](../DESIGN_SYSTEM.md#scoreboards). See the [integration brief](briefs/tournament-client.md).
- Development uses port 1434 and preview uses 4434. Run `pnpm test:affected --spec tests/tournament-client.spec.ts` according to the [tooling guide](development-tools.md) or use the [browser suite](../tests/tournament-client.spec.ts) with both built hosts. Expect the same offline series and detached updates, keyboard recovery, long-name wrapping and conflict handling. Check native fullscreen, window capture and restoring a closed output on each shipping platform before release.

A Windows standalone debug build with embedded assets passed a WebView2 smoke test using fictional inputs and an isolated profile. The detached native window received a recorded total and intermission. Both browser hosts passed the linked-window suite. Native Toolbox, OBS capture and other operating systems still need release checks.
