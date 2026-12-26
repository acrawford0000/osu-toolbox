# Replay Manager

Open **Replay Manager** in Toolbox or start **osu! Replay Manager** on its own. Both use the same [installation registry, score history and beatmap catalog](shared-score-storage.md). You can work offline. Replay Manager never writes to osu! folders.

## Find a recording

1. Add each installation in **Settings**. Stable exports in `Replays` and lazer exports in `exports` work without a score import. **Refresh exports** checks for new or changed files. Scan scores in Score Explorer for stable `Data/r` and linked lazer recordings. Removing an installation changes access in all hosts.
2. Press **/** and search by beatmap, player, difficulty, filename, date, mod or revision. Narrow by installation and history or exports. **Filters** adds client and mode. Order by newest, oldest, accuracy or combo. Dates are UTC. **Reset filters** clears the search.
3. Inspect a row in the default [Table](replay-manager-design/B.png) or switch to [Cards](replay-manager-design/C-grid.png) at the top. The two presentations share results, filters, page, selection and copy choice. Each host remembers its own view on restart when local storage is available. Cards uses the full results area for a responsive cover grid. Click a cover or focus it and press Enter to inspect the recording. Escape or browser Back closes the dialog and returns focus to the card you opened. The copy choice stays selected when switching views.
4. **Multiple copies** shows recordings with matching file contents. Choose the installation and origin explicitly. Separate attempts and different frame payloads remain separate. **Favorite** saves a local reference shared between hosts. Unfavorite or Undo reverses the change. Reload favorites after a conflicting edit. Disconnected favorites can reappear when the same bytes return, even under a new filename.
5. **Open in Replay Viewer** rechecks the selected copy. Replacing an active replay requires confirmation. [Viewer](replay-viewer.md) validates and decodes the recording. For a missing chart, choose **Locate beatmap** and pick an exact local .osu or .osz in Viewer. An incorrect revision can be retried. Visual playback can continue without audio. An unchecked chart is checked on open.
6. **Back to Replay Manager** returns to the results and rechecks the inventory. In Cards, you can cancel a pending check or retry a failed check directly in the recording dialog. If the selected copy has disappeared, explicitly choose a surviving copy. A missing recording clears the selection. **Back to Toolbox** is available only in the combined app.

## Coverage and safety

The [module](../modules/replay-manager/src/Program.svelte) owns presentation and navigation. [Both](../apps/desktop/replay-manager/src/App.svelte) [hosts](../apps/desktop/toolbox/src/App.svelte) inject the shared [adapter](../packages/score-bridge/src/recordings.ts). The [native commands](../packages/score-bridge/src/managed/recordings.rs) reuse the existing history when ready and the media profile otherwise. No implicit history migration, online fallback or score import occurs. The Manager passes opaque recording and occurrence IDs to Viewer. No WebView-supplied path is opened.

[Inventory](../crates/score-engine/src/replays/inventory.rs) sees locations before Viewer search suppression. It checks replay sections and rereads candidate bytes to verify duplicates. It defers frame decompression to playback. Installation names use client and Settings order. The map label appears only for a verified and uniquely attributable catalog root. The recording source may differ from that root.

Replay Manager [scans](../crates/score-engine/src/replays/inventory/scan.rs) approved export folders and indexed scores in batches until both run out. The number found updates during the check. Search, order and paging apply to the complete set once the check finishes. A filename, installation, client and origin must match the same copy. Large groups page through eight copies at a time.

**Cancel** discards the unfinished scan. **Retry** starts over. If the history or installations change during a check, wait for updates to finish and retry. Partial results can mean an offline installation, stale history, or a file that failed validation. Reconnect storage or refresh score history as appropriate.

The native cursor retains a directory iterator, the current score and remaining locations. It renews read, comparison, map and response budgets per batch. Existing per-file safety checks still apply. Oversized display labels are shortened at a Unicode boundary after 1,024 bytes. The content ID and playback use the original bytes. The first verified occurrence supplies display metadata. The app keeps recording metadata and copy selectors in memory, so memory use and scan time grow with library size. New playback grants replace previous grants only after a successful final check.

[Favorite storage](../crates/score-engine/src/replays/inventory/favorites.rs) uses `replay-favorites-v1.sqlite` under the shared Toolbox catalog home, separate from disposable map data. It holds at most 50,000 content digests and a transaction revision. Adding a favorite checks a current authorized occurrence. The view preference is per origin under `replay-manager.view.v1`. No game collections are edited.

## Verification

- Run `cargo test --locked --offline -p score-engine --lib replays::` on synthetic temporary roots. Check equal headers with different frames, stable and lazer copies, revoked locations, stale map bytes, an exhausted map budget, renamed favorites and conflicting edits.
- [Browser tests](../tests/replay-manager.spec.ts) use synthetic native replies. Use `pnpm test:affected` in integration or run this spec against both preview servers. Defaults are 4420 and 4430. Override with `REPLAY_MANAGER_TOOLBOX_PORT` and `REPLAY_MANAGER_APP_PORT`. Set `REPLAY_MANAGER_CAPTURE` to save Table at 1440 × 900 and 640 × 800, the Cards grid at 1440 × 900, 1280 × 900 and 480 × 800, and the narrow recording dialog.
- Before release, exercise the real native command path, both desktop binaries, picker cancellation, offline drives, two simultaneous hosts, keyboard and zoom across supported WebViews and palettes. Check large-library timing, memory and consent boundaries. The standalone uses generated placeholder icons and has no signed updater feed yet.
