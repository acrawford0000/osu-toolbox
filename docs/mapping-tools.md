# Mapping tools

## Using the app

Open **Mapping tools** from Create in the Tauri Toolbox (`#mapping-tools`). **Try example** opens Glass Harbor [Hard] with a +12 ms preview. **Open .osu** imports a detached UTF-8 file as a new Toolbox copy. Use saved osu!standard v14 difficulties containing only hit circles. No game installation, account or network is required. This version edits the local copy only. It does not export or modify files in either game, follow media references or attach to the editor.

1. Enter a signed whole number of milliseconds. Positive values move circles later. Negative values move them earlier. Choose **Preview changes**.
2. Compare the two timing lanes. Select a marker, use the keyboard-accessible circle list or step through the inspector. The plot and list show up to six circles at a time, in original file order. The shift applies to **all** circles. Timing points, bookmarks, events and sample fields stay unchanged.
3. **Apply all … to copy** creates a new version. The previous version stays available. **Discard preview** makes no change. Preview again after changing the offset.
4. **Undo last shift** recovers the version before the last applied shift. To revisit a different result, open **Backups & restore**, inspect a version and confirm Restore. Restoring creates a new version and keeps the pre-restore copy.

## Search and navigation

Find Mapping tools by name on Home. Tab moves between controls. Enter activates buttons. Escape closes confirmation dialogs. Home and return keep the draft, inspected circle and shared player. Use **Open copy** to switch files. After a restart, reopen saved versions from the initial copy list. An uncommitted preview lasts for the current Toolbox session.

## Recovery

- A mixed difficulty, unsupported mode or version, noninteger time, invalid input or time outside 0–21,600,000 ms blocks the whole edit. Retry with a supported file or a smaller offset. Cancellation of validation or preview leaves the current copy untouched.
- Saves verify the head and recompute the preview. Reload a stale copy before retrying. Check free space if storage fails. Corrupt backups cannot be restored. Failed writes do not replace the head.
- The private store allows 256 copies, 100 versions or 64 MiB per copy and 256 MiB of file contents in total. Old versions are never pruned automatically. **Remove copy** permanently removes all its saved versions after confirmation. The original file remains unchanged.
- Files are bounded to 8 MiB, 160,000 lines, 64 KiB per line and 40,000 circles. Input must decode as UTF-8. The native bridge receives only the selected base name and file text. Approved stable and lazer installations are outside this operation.

## Ownership and checks

Dalton selected [A, Timing comparison](briefs/mapping-tools-a.png). The [module](../modules/mapping-tools/src) composes AppShell, PreviewFrame, Field, Table, Pager, Panel and Dialog. The [desktop bridge](../packages/score-bridge/src/managed/mapping.rs) dispatches one bounded main-window operation at a time. [Portable transformation](../crates/osu-replay/src/mapping.rs) validates the original and proposed objects with the playback parser. [Version storage](../crates/score-engine/src/mapping.rs) uses the shared Toolbox data directory, a separate `mapping-copies-v1.sqlite`, verified version bytes and one transaction per operation. No score profile is opened by the mapping command.

See the [pinned reference, license review, comparison procedure and scope](mapping-tools-comparison.md). No upstream code or assets are bundled. The supported operation is the whole-difficulty hit circle time offset in Property Transformer.

- Run `cargo test --locked -p osu-replay --test mapping` and `cargo test --locked -p score-engine --test mapping_tools` for field preservation, independent expected times, stale changes, damaged history and rollback.
- Run `pnpm test:affected` with [the route spec](../tests/mapping-tools.spec.ts) affected. The browser uses synthetic IPC replies. For a native check use a clean, isolated Toolbox profile. Try the example, inspect circle 3 (00:42:500 → 00:42:512), visit Home and return, apply v3, undo to v4, restart and restore v3 as v5. Check the original bytes separately.
- Windows WebView2 passed the example, a malformed-then-valid import with a UTF-8 BOM and a negative offset. Two native preview, apply and undo cycles at each of 100, 1,000 and 40,000 synthetic circles returned the expected timestamps. Chromium checks covered wide and narrow windows, cancellation, recovery and keyboard focus at 150% zoom with Nord. Independent reviewers checked the rendered layout against A and repeated the workflow.
- On Windows the workspace checks passed in stages after fixing Rust module ordering and moving the Home card to the end of Create. All 525 browser tests passed against the existing baselines. Rust reported 1,020 passed and 36 ignored. Both engine integration tests passed.
- Linux and macOS webviews, cross-window races at OS level and release-scale performance remain unverified.
