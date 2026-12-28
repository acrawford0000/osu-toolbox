# Score Downloader working brief

**Stage** Implementation · **Owner** Main agent

**Next action** Verify both packaged hosts and monitor launcher failures.

## User goal and scope

Find a player, choose osu!, taiko, catch or mania, inspect Best, Pinned or #1s and save or watch replays in Toolbox and standalone. Keep the batch, focus and scroll on return. Online requests use the [shared connection](../shared-api.md). Keep saved files usable offline. Public browsing and file exports leave games untouched. The user authorized explicit native game imports with backups before live testing.

## Decisions

- **Design** User explicitly approved [B, split inspector](../score-downloader-B.png). Separate inspection from checkbox selection. Enter searches or inspects, Space selects and Escape restores focus.
- **Reuse** AppShell, Field, Select, Pager, Checkbox, Button, StateView and live Note. Use compact Table for A, SplitCollection and MediaRow for B, Collection and MediaCard for C. Keep domain state in the module.
- **Evidence** [Best caps at 200](https://github.com/ppy/osu-web/blob/master/app/Models/Traits/UserScoreable.php). Fetch two pages of 100, preserve pin order and page firsts independently. Extend osu-api for typed lists and score-engine online_replays for safe online-only exports. Reuse score-bridge playback and [catalog](../beatmap-catalog.md) by replay hash.

## Current work

- **Done** Implemented B in Toolbox and standalone. Shared score lookup, batch controls, map lookup and Viewer return use the existing bridge. Tested one public stable-format play on an installed map. Backed up both live databases first, verified the original replay in both stores and observed both source records in Score Explorer. No personal fixtures are checked in.
- **Automation** Choose the first stable database, lazer or both. One registered score location skips the destination prompts. Save & watch uses the same selection path. Missing sets go through the shared mirror queue and bounded ZIP checks. Stable verifies its backup and map before publishing a replay. Lazer imports the set through the launcher and must confirm active membership and exact bytes before receiving the recording. Partial results keep the successful half on retry. Viewer-only fallback charts stay out of the game.
- **Open** A missing historical revision can require manual location. Lazer handoff is asynchronous and targets the configured launcher. Stable database import is Windows only. In-game playback and non-Windows launcher tests remain open. See [Replay Viewer](replay-viewer.md).

## Acceptance and verification

- [ ] Test both hosts, four modes, numeric names, changed queries, cross-page selection and deduplication by score ID.
- [ ] Test missing credentials, offline, missing file, throttling, cancellation and retry without overwriting saved files.
- [ ] Check exact revisions in both clients, Viewer return, keyboard, compact layout and both themes. Run pnpm verify and native smoke tests.

## Slint migration

User approved the released Toolbox layout for Toolbox and standalone and waived the A/B/C pause. Preserve newer behavior, accessibility and offline use. The score-downloader workstream owns the module. Parent owns the host, verification and sign-off.

- Reuse osu-api, downloads and the shared native controls.
- Verify queue recovery with simulated destinations only. Check cancellation, restart and failure recovery.
- [Workflow evidence](../slint-workflows.md) and [integration status, revisions and reviews](../slint-port.md). Native parity is pending.

### Compiled evidence

- Run hosts15, ff44def, Toolbox and standalone, WGPU and software. The callback checks passed with temporary data. Category index 2 and an empty filter result show local import guidance.
- Next release comparison against v0.10.1, a1b3b61. Mock a lookup and two destinations. Fail one import, retry only that destination and verify the successful one receives no duplicate.
