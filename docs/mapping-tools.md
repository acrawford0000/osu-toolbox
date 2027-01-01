# Mapping tools

## Using the app

Open **Mapping tools** from Create in the Tauri Toolbox (`#mapping-tools`). **Try example** opens Glass Harbor [Hard] with a +12 ms preview. **Open .osu** imports a detached UTF-8 file as a new Toolbox copy. Choose a saved difficulty in osu!standard, osu!taiko, osu!catch or osu!mania. The reader accepts formats v1–14 and lazer v128, including mixed circles, sliders, spinners and holds. No game installation, account or network is required. This version edits the local copy only. It does not export or modify files in either game, follow media references or attach to the editor.

1. Enter a signed whole number of milliseconds. Positive values move circles later. Negative values move them earlier. Choose **Preview changes**.
2. Compare the two timing lanes. Select a marker, use the keyboard-accessible hit object list or step through the inspector. The plot and list show up to six objects at a time, in original file order. The shift applies to **all** hit objects. The inspector shows start and end times for sliders, spinners and holds. Fractional v128 times keep their original decimal digits in the file. The clock displays up to six fractional millisecond digits. Timing points, bookmarks, events and sample fields stay unchanged.
3. **Apply all … to copy** creates a new version. The previous version stays available. **Discard preview** makes no change. Preview again after changing the offset.
4. **Undo last shift** recovers the version before the last applied shift. To revisit a different result, open **Backups & restore** and inspect a version. Compare **Current** with **Backup** in source order before confirming Restore. The totals count changed objects, changed starts and changed ends. A circle has only a start. The comparison uses saved timings even when there is a pending preview. Discard that preview before restoring. Restoring creates a new version and keeps the pre-restore copy.

## Search and navigation

When the opened chart's metadata matches the saved copy label, Transform and Backups follow [Japanese song titles](toolbox.md#japanese-song-titles). The saved copy list, filenames and chart bytes keep the original spelling.

Find Mapping tools by name on Home. Tab moves between controls. Enter activates buttons. Escape closes confirmation dialogs. Home and return keep the draft, inspected object and shared player. Use **Open copy** to switch files. After a restart, reopen saved versions from the initial copy list. An uncommitted preview lasts for the current Toolbox session.

## Recovery

- A malformed object, unsupported format, fractional time outside v128 or time outside 0–21,600,000 ms blocks the whole edit. An offset that changes a slider’s duration across a tempo or speed change is also blocked. Retry with a supported file or a smaller offset. Cancellation of validation or preview leaves the current copy untouched.
- Saves verify the head and recompute the preview. Reload a stale copy before retrying. Check free space if storage fails. Corrupt backups cannot be restored. Failed writes do not replace the head.
- The private store allows 256 copies, 100 versions or 64 MiB per copy and 256 MiB of file contents in total. Old versions are never pruned automatically. **Remove copy** permanently removes all its saved versions after confirmation. The original file remains unchanged.
- Files are bounded to 8 MiB, 160,000 lines, 64 KiB per line and 40,000 hit objects. Playback limits also apply to slider geometry and repeats. Input must decode as UTF-8. The native bridge receives only the selected base name and file text. Approved stable and lazer installations are outside this operation.

## Ownership and checks

Dalton selected [A, Timing comparison](briefs/mapping-tools-a.png). The [module](../modules/mapping-tools/src) composes AppShell, PreviewFrame, Field, Table, Pager, Panel and Dialog. The [desktop bridge](../packages/score-bridge/src/managed/mapping.rs) dispatches one bounded main-window operation at a time. [Portable transformation](../crates/osu-replay/src/mapping.rs) validates the original and proposed objects with the playback parser. [Version storage](../crates/score-engine/src/mapping.rs) uses the shared Toolbox data directory, a separate `mapping-copies-v1.sqlite`, verified version bytes and one transaction per operation. No score profile is opened by the mapping command.

See the [pinned reference, license review, comparison procedure and scope](mapping-tools-comparison.md). No upstream code or assets are bundled. The supported operation is the whole-difficulty hit object time offset in Property Transformer.

- Run `cargo test --locked -p osu-replay --test mapping` and `cargo test --locked -p score-engine --test mapping_tools` for field preservation, independent expected times, stale changes, damaged history and rollback.
- Run `pnpm test:affected` with [the route spec](../tests/mapping-tools.spec.ts) affected. The browser uses synthetic IPC replies. For a native check use a clean, isolated Toolbox profile. Try the example, inspect circle 3 (00:42:500 → 00:42:512), visit Home and return, apply v3, undo to v4, restart and restore v3 as v5. Check the original bytes separately.
- Windows WebView2 passed the example, a malformed-then-valid import with a UTF-8 BOM and a negative offset. Two native preview, apply and undo cycles at each of 100, 1,000 and 40,000 synthetic circles returned the expected timestamps. Chromium checks covered wide and narrow windows, cancellation, recovery and keyboard focus at 150% zoom with Nord. Independent reviewers checked the rendered layout against A and repeated the workflow.
- **Open .osu regression** — The old import required a v14 header, mode 0 and circles only. A synthetic v128 regression covers 270 circles and 171 sliders through validation, opening, preview, apply and restore. The Windows WebView2 check also verified a v128 export and five additional saved files per mode, including formats v3, v6 and v12–14. All 21 original file hashes stayed unchanged. No user files are bundled.
- Linux and macOS webviews, cross-window races at OS level and release-scale performance remain unverified.
