# Tournament Client working brief

**Stage** Live viewer integration · **Owner** Tournament Client · 2026-12-26

## Mappool handoff

The operator can start with just a difficulty ID. Round storage is separate from layouts and match results. Keep the same controls in both hosts and separate staging a lobby command from sending it or changing the live scene. The five workflow additions cover spreadsheet validation, source-specific preflight with missing links, reusable rounds with per-slot replacement, a deduplicated export with receipts, and selection from the pool in the lobby.

[Pool tests](../../tests/tournament-pool.spec.ts) cover both hosts, including no-installation entry. [Catalog tests](../../crates/score-engine/tests/tournament.rs) cover local matching and exact packaging. [Native exports](../../packages/score-bridge/src/managed/pool.rs) check source revisions, group selected siblings, preserve repeated slots in the manifest and publish to a new destination outside the games. Browser fixtures stand in for the file picker and public title lookup. Windows smoke checks exercise command registration, invalid input and round entry. Verify real client login, import and live room behavior separately. See the [operator guide](../tournament-client.md#prepare-and-share-a-mappool).

## Official spectator workflow

The operator chose official clients on the broadcast PC. Stable uses osu!tourney, copyable multiplayer commands, BanchoBot slot import and optional local tosu or historical lookup. Lazer uses a room link and optional explicit referee connection through the existing OAuth client. Only the host adds referees. Keep private room data out of outputs. Always require the operator to pick a game window. Preserve offline scoring and both local output methods. Pairing is an opt-in experiment only.

Toolbox resolves a reported lobby difficulty with the installed tournament catalog or an exact tosu revision via the shared beatmap search. The private **Use in preview** action stages song and cover, with audio still waiting for **Play preview**. Reject late responses and unload stale audio. Verify with synthetic referee changes and verified BanchoBot replies. Real lobby observations, audio formats and installation changes still need a supervision pass.

A verified stable settings reply now provides a local readiness snapshot and player choices for team and slot commands. The start shortcut only prepares a line. Refresh after changes and keep command copying separate from roster replacement. Lazer reports ready participants separately from spectators in the existing referee view.

In Toolbox the custom room timer and game start delay are independent. Timer presets send immediately in a connected lazer room. Starting play still requires confirmation, including a zero-second start. Stable prepares commands only. Group the staged mappool selector by the same mod groups as the desk, preserving duplicate difficulty slots. No map selection alone should send a command or change the scene.

The lobby tests use fixture data in both hosts and synthetic SignalR responses. Verify role restrictions, room changes, loss recovery, team assignments and real-world latency in a supervised tournament before claiming live parity.

## Earlier direct spectating experiment

The experimental path draws gameplay in Toolbox. Keep the approved canvas and inspector. Use an independent operator link per slot, consent on the player desktop, exact operator-approved local maps, bounded rolling input and the shared Replay Viewer renderer. The public referee service has no player frame subscription for Toolbox credentials. Use stable or lazer tosu V2 and precise inputs on the player's loopback only, with an approximate primary-display pointer for standard. Keep capture separate. Both hosts share the scoreboard and the optional local browser source. Only the masked program frame reaches the latter. The native window uses physical pixels, and the browser source holds the canvas at 1080p.

Exercise separate player and operator sessions without getDisplayMedia. Test map changes, disconnected and stale inputs, taiko strikes, focus, score totals, privacy, direct Settings return and independent OBS output. Record synthetic checks separately from real matches. Room-by-ID viewing, tablet alignment, arbitrary rulesets, audio and remote event latency remain open.

## Scene controls

Keep the approved private preview and staged take. Add Starting Soon and Announcer with editable titles, named scenes and duplicates. Use shared branding by default with optional scene and gradient overrides. The five product review recommendations were independent scene copies, a visible sharing count with a return path, undo and redo, layer locking and two-axis centering. Keep the immediate hide switches separate from the draft, including a persistent chat action when collapsed. Require fresh consent for live chat after changing previews or hiding chat. Test the audience window across takes, motion preferences, breaks and reloads in both hosts.

The built-in Post-game scene uses the most recent confirmed round and series scoreboard, including ties, corrections, side order and the deciding map. Keep player feeds, chat, private drafts and telemetry outside this scene. Older scene lists and stored layouts gain the result template on load. After a scoreboard change, require a fresh take. Check linked and OBS output with synthetic data in a separately authorized rehearsal before release.

The session-only transition selector defaults to Cut. Rehearse the same neutral fade in private preview and apply it only on an explicit scene change. Keep emergency hides and returns to the scoreboard immediate. Respect reduced motion. Never cache prior frames to crossfade them.

The portable stream layout is a single-scene template for one group and roster size. Keep validation separate from permissive device migrations. A small versioned JSON allowlist excludes names, messages, source IDs, media, results and pool contents. Add to preview creates a new scene with separate branding, hidden chat and muted capture audio. Existing device saves stay untouched. Fonts use fixed local stacks with a heavier text option. Rehearse native file handling and hidden-slot audio before release.

## Stream editor decision

The user explicitly delegated approval. After workflow, reuse and independent visual review I selected A, canvas first, from the three 1440 × 900 local tournament-live/A.png, B.png and C.png previews. B dedicates more space to the layer list. C puts the controls below. Preserve the paired desk, Gameplay panel and separate scoreboard. Use PreviewFrame's private grid, move, resize and arrow keys with a layer selector in the inspector. Keep How to use in the sidebar. Stage lobby, gameplay and mappool changes before showing them. Keep tosu opt-in, series scoring manual and chat private by default. Verify the center-origin lead, missing feeds and swaps before release.

The user added per-size presets, team introductions, animated backgrounds and automatic pool layout. Keep A and add a layout group and count selector to its toolbar. The [official team intro](https://github.com/ppy/osu/blob/master/osu.Game.Tournament/Screens/TeamIntro/TeamIntroScreen.cs) pairs flags and rosters. Add a Teams sidebar action alongside Mappool in the existing desk. Rendering uses the same studio in both hosts. The tests exercise group selection, count switching, hiding a slot and restoring artwork. The Windows rehearsal also captured every team size from 1v1 to 5v5. Review identified stale chat consent, off-air status, hidden names and side-swapped player positions. Fixes bind live chat to a numeric room, clear consent before throttling, and index saved player positions by team and slot. Actual scenes and a native capture rehearsal are in the local tournament-live folder.

## Live viewer decision

The user delegated layout approval. Keep the approved paired desk and select **A**, an optional Gameplay panel between the desk and results, with a large private 16:9 preview beside a bounded source list. B reduced the preview to a sidebar thumbnail. C moved it below the results. Independent visual review cleared A after correcting right-edge clipping. The setup toggle keeps the results reachable. Reference renders A/B/C are local in `.toolbox-work/tourney-viewer/`.

Use one selected observer window or named windows on each side, with a manual take to the existing OBS popout. Resolve player slots by team identity across swaps. Workflow and project reviews call for explicit consent, no screen capture, private preview, default mute, source-loss recovery and teardown on exit. Component review favors Panel, Layout, PreviewFrame and shared fields. Verify both hosts with fictional moving windows, different team sizes, loss, pause and resets. Public match APIs do not supply the spectator video.

Offline manual operator for either game client, independent of installations. In both hosts set names and odd best-of, record map totals, replay ties, pause, swap and undo through a clinch. Restore across visits. Save layout and follow shared theme on a clean linked scoreboard. No game writes or remote stream uploads.

Workflow review favors simultaneous series, paired scores and explicit record, private drafts, focus on next input and confirmed reset. Component review maps to AppShell, Layout duo/inspector, Panel, Field, Select, Button, Dialog, Badge and shared tokens. Project review calls for a restricted preview route, late handshake and terminal undo tests. Independent design and delivery reviews complete. User authorized autonomous ranking and choice.

Next, rehearse with permission in a live room and OBS. The [guide](../tournament-client.md) records the official and community client research, source limits, manual verification and measured performance.

## Design decision

User delegated choice explicitly, without waiting for approval. Reviewed fictional 1440 × 900 Explorer Dark renders in ignored .toolbox-work/{A,B,C}.png. Ranked **1 A operator desk**, paired fields beside preview and full-width results, **2 C broadcast monitor**, larger audience view used in the detached window. B ledger separates live controls. Independent visual review found no gate blocker. Label projections as drafts and test cramped names. Backend review recommends fixed scoreboard preview ID and existing restricted IPC. Product review found no shared match operation and recommends manual adjudication, zero scores, tie replay and stable capture title.

## Acceptance

Toolbox exports a local JSON report from recorded map results only. Keep scores ordered by displayed teams, ties in play order and winner names current after corrections. A storage conflict uses the visible copy and warns beside the download. Browser checks cover offline intermission, swapped sides, a tie, a corrected winner, draft exclusion and narrow layout. Verify download handling in packaged WebViews. Warmup logging remains open pending a decision on retention, correction and inclusion in results. Existing scoring counts each recorded non-tie toward the series.

- [Guide](../tournament-client.md) and [both-host tests](../../tests/tournament-client.spec.ts). Browser runs passed offline scoring, side changes, zero and tie handling, pause and reload, correction, clean output and theme updates, Back, corrupted saves, 390 px wrapping and grouped Home cards. Independent model probe covered 384 awarded rounds. All nine launcher assets reviewed.
- Workflow and component reviews prompted stale-save checks, focus recovery, map-aware correction labels and session isolation. Visual review confirmed A in both hosts and prompted a narrow-table scroll hint. Backend review prompted UUID validation, fullscreen and connection expiry. No imported Rust or direct API calls.
- Builds and focused checks belong to this worktree. Cross-platform native capture, full verification and release belong to integration. Generated Toolbox icon and empty updater feed are provisional.

Independent review caught a saved-match switch that could carry old feeds across teams. Keying capture to the match and testing a second desk fixed it. Both hosts passed the 11 tournament checks, including live resolution changes. A Windows WebView2 rehearsal with ten separate synthetic windows verified capture, 5v5 output and loss recovery. The two-frame queue reached roughly 30 fps at 1080p.

## Slint migration

User approved the released Toolbox layout for Toolbox and standalone and waived the A/B/C pause. Preserve newer behavior, accessibility and offline use. The tournament-client workstream owns the module. Parent owns the host, verification and sign-off.

- Reuse Series, rounds, live output and the shared native controls.
- Score an offline series and present an independent board. Check cancellation, restart and failure recovery.
- [Workflow evidence](../slint-workflows.md) and [integration status, revisions and reviews](../slint-port.md). Native parity is pending.

### Compiled evidence

- Run hosts15, ff44def, Toolbox and standalone, WGPU and software. The callback checks passed with temporary data. Valid draft scores 1–0. Saved JSON contains the left total. Undo restores that input and the left point count.
- Next release comparison against v0.10.1, a1b3b61. Open the board, correct an earlier map and verify the recalculated winner on both surfaces and after restarting the desk.
