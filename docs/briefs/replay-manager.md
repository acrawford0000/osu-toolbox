# Replay Manager working brief

**Updated** 2026-12-26 · **Stage** Named recording lists · **Owner** Replay Manager

**Next action** Measure scanning and retained metadata on an authorized large profile before considering a persistent index. Keep the [app guide](../replay-manager.md) and approved images after retiring this brief.

## User goal and scope

Find, organize and favorite local recordings across approved installations, identify exact copies and open a chosen location in Replay Viewer. Both hosts work offline. Stable Replays and lazer exports work before import. Stable Data/r and linked lazer files use Score Explorer history. All writes stay in Toolbox storage.

## Decisions

- **Approved** Dalton chose [B expandable table](../replay-manager-design/B.png) by default with a top switch to [C cover grid](../replay-manager-design/C-grid.png) replacing A. Each host remembers its own preference. The full-width grid uses Score Explorer media cards. Enter opens details and Escape restores the selected card.
- **Reuse** [Storage](../shared-score-storage.md), [Viewer](../replay-viewer.md), [shared UI](../../DESIGN_SYSTEM.md) and the [Collection Manager host pattern](../collection-manager.md). Use bounded native inventory before search suppression, revalidate the exact copy and verify full bytes before grouping.
- **Research** [Unplayable imports](https://github.com/ppy/osu/issues/20932) informed playback validation. [Duplicate review](https://docs.digikam.org/en/left_sidebar/similarity_view.html) informed separate location choices. Favorites are local and reversible. [Hidden selections](https://github.com/immich-app/immich/pull/16880) informed clearing checks after successful adds.
- **Lists design** Under delegated choice, ranked **1. A** (Lists in the rail, batch bar above results) and **2. B** (searchable destination dialog). Use A with B’s picker for long lists and compact actions. Keep the selected count beside the destination. C’s per-list buttons would crowd results. Independent visual review covered all three synthetic Explorer Dark mockups in private evidence `A.png`, `B.png`, `C.png`. The approved Table and Cards layouts remain unchanged.
- **Review decisions** Use content IDs and an independent transactional sidecar across hosts. Clear checks on search or scope changes and after success, count off-page checks and retain unavailable references through rescans. Keep inspection separate.

## Current work

- **Done** Both hosts, command registration, shared favorite sidecar, cancellation, copy selection and Viewer return. Independent product, project, workflow, component, backend, design and visual reviews completed. Review fixes include unchecked map state, delayed focus restoration, stale grants and compact actions.
- **Lists** Both hosts use the same private list store. Search and order apply to full list membership before paging. User edits keep favorites and original files intact. See the [guide](../replay-manager.md#organize-recordings-in-lists) for limits and recovery.
- **Search** Read every accessible export and score-linked file using native continuations. Stage playback grants until completion. Merge exact copies across batches before filtering and paging. Keep the first verified metadata and match filename and location on the same copy.
- **Open** Native smoke checks and release provisioning.

## Acceptance and verification

- [x] Both hosts with synthetic IPC preserve query, selected copy and visible recording when switching views. Reopening restores the preferred layout. Delayed return focuses the action. A revoked selection requires explicit reselection.
- [x] Browser checks cover wrong-revision retry, shared collection picker, playback replacement cancellation, favorites and Undo. Native core checks cover distinct frames, identical copies, moved files, shared storage and stale favorite edits.
- [x] The synthetic scan covered 8,200 recordings, 8,202 copies, unrelated directory entries and over 50,000 scores. One-step batches verified stable and lazer history across sources. Additional cases covered cancellation, stale history, map retries, oversized names, changed siblings and delayed responses after retry.
- **Checked** 33 browser and registration checks including browser Back focus and in-dialog scan recovery across both hosts, Svelte MCP and targeted type checking. Synthetic grid captures at 1440 × 900, 1280 × 900 and 480 × 800 plus narrow dialogs are in the replay-grid evidence folder. Targeted replay checks passed 46 tests with one ignored release benchmark. Clippy passed for the engine and bridge.
- [x] List coverage includes blocked reads and writes, conflicting edits, off-page selection, restart, late scan results, Viewer return, unavailable recovery and removal. Seven inventory tests passed, plus the list doc example, targeted Clippy and native checks of both hosts. Independent review checked both wide layouts. Private captures include the narrow light picker.
- A separate 61,206-row synthetic browser check found the last history entry and the last duplicate by filename in Table and Cards in both hosts.
- **Unverified** Native grid interaction with real installations, simultaneous live windows, large-library performance and the full platform and accessibility matrix. No live game data used.
