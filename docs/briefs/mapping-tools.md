# Mapping tools working brief

**Updated** 2026-12-31 · **Stage** Awaiting design choice · **Owner** Mapping tools

**Next action** Dalton chooses A, B or C. Record explicit approval, changes and the selected image under `docs/` before scaffolding.

## User goal and scope

- [Planned app](../../TODO.md#mapping-tools) for offline beatmap editing in unified Tauri Toolbox, proposed route `#mapping-tools`. Preview a change, back up the Toolbox working copy, apply and undo. Synthetic inputs only. No game writes, editor hooks, accounts, shared UI edits, other apps or separate host.
- **Proposed comparison** — Open a detached osu!standard v14 example, shift all six circles in Glass Harbor [Hard] by +12 ms with Property Transformer and review by object number. Working copy v2 follows a −4 ms edit. Preserve the original, timing points, bookmarks and sibling difficulties. Installed stable and lazer are independent of this task.

## Decisions

- **Pending** — The design handoff contains `Mapping-tools-A.png` (paired timing plot and inspector), `Mapping-tools-B.png` (full-width object table) and `Mapping-tools-C.png` (guided review and copy history). Same Explorer Dark window and data. No option approved.
- **Product and project reviews** — [Inventory, licensing, Rust reuse and comparison plan](../mapping-tools-comparison.md). Separate draft discard, undo of the last apply and restore as a new revision. Bind approval to the exact draft and copy version. Verify and preserve the previous head on failure.
- **Workflow and components** — Follow [Mapset Verifier](../mapset-verifier.md) for offline entry and [Collection Manager](../collection-manager.md) for recovery. Use AppShell, RailGroup, RailItem, PageHeader, FileButton, Select, signed Field, Layout review/inspector/mixer, Table with numeric cells, Pager, Note live, StateView and Dialog. A would draw time data in PreviewFrame alongside the keyboard list. EventTimeline uses warning markers.
- **Backend review** — Reuse `osu_media::parse`, `osu_replay::beatmap_with_cancel` and `verifier_core::timestamp`. Track original source spans before time sorting. Keep version transactions in score-engine and native dispatch in score-bridge. No dependency or upstream code adopted.

## Current work

- **Done** — Pinned v2.0.9, inventoried 19 tools, collected independent reviews and rendered three designs. Visual review found three distinct options. The revised Undo label in C passed reinspection.
- **Open** — User choice. Limit this phase to planning. No module or product changes.

## Acceptance and verification

- [ ] Try example → Preview → Home and back → Apply to copy → Undo → restart and restore. Preserve playback, focus path, inspected row, inputs and scroll. Compare original and applied bytes with the [synthetic plan](../mapping-tools-comparison.md#synthetic-comparison-plan).
- [ ] Reject stale or partial changes. Cancel and retry malformed input, failed backup and interrupted save without losing the last good copy. Test keyboard, narrow and wide views, zoom, themes and reduced motion in Toolbox.
- **Checked** — Source and capability discovery at 7721e0a, static 1360 × 840 views with separate concept captions, independent visual review. Project and visual reviewers must reassess the integrated path after approval.
- **Unverified** — Runtime behavior, parity, performance, native recovery and host checks await implementation.
