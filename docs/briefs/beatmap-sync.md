# Beatmap Sync working brief

**Updated** 2026-12-31 · **Stage** Awaiting design choice · **Owner** Beatmap Sync

**Next action** Dalton chooses A, B or C. Record approval, agreed changes and the selected image under docs before scaffolding or implementation.

## User goal and scope

- [Planned app](../../TODO.md#beatmap-sync) for unified Tauri Toolbox, proposed route `#beatmap-sync`. Compare one named stable installation with one named lazer installation offline. Start with a read-only plan. No login, automatic scan, score import or game writes.
- Offer Global Settings for missing clients and explicit Refresh library for indexing. Preselect only a unique eligible installation per client. Compare libraries checks the pair. Check files estimates proposed additions on request. Both shows two independent directions. Changing direction updates proposed additions. Search and finding filters only narrow the report.
- Preserve pair, direction, query, filter, page, inspected difficulty, scroll, focus and shared playback across Home. Revalidate grants and snapshot on return. Reject stale responses. Changing the pair invalidates the plan.

## Decisions

- **Design** Pending. See this chat’s `outputs/Beatmap-Sync-{A,B,C}.png`. A expands a table row, B keeps a list beside an inspector, C steps through sets with paired client panels. All use the same fictional set, Low Tide. Hold the set when one difficulty conflicts, even if another is missing.
- **Reuse** Follow [Beatmap Auditor](../beatmap-auditor.md) for inspection and independent refresh. Use the [shared catalog](../beatmap-catalog.md) for exact revisions and [Collection Manager](../collection-manager.md) separately for optional collections.
- **Controls** Use AppShell, PageHeader, three labeled Selects, Button, Dialog, Note live, StateView, SearchField quick, finding Select and Pager with page size. Use Table for A, MediaRow and Panel for B, Layout mixer and duo for C. No shared changes needed.
- **Backend** Extend [catalog](../../crates/score-engine/src/catalog/query.rs) after approval for a bounded comparison pinned to grants and generation. Compare exact .osu revisions per installation. Verify extra locations using [Auditor](../../crates/score-engine/src/catalog/audit/report.rs). Never infer age or identity from titles. Only show file estimates after explicit [asset checks](../../crates/score-engine/src/mapsets.rs). Count shared members once per set. Unreadable sizes stay unknown. Source bytes do not predict installed disk use.
- **Evidence** [osu-sync comparison](../osu-sync-comparison.md) measures isolated operations. Before enabling writes validate each import path, explicit consent, backups, cancellation, cleanup and recovery. Reuse [write_osz](../../BACKEND.md#building-osz-archives) and measure end-to-end time and peak memory on equivalent synthetic workloads.

## Current work

- **Done** Project and workflow reviews require installation coverage, mixed sets, per-direction totals and explicit unknowns.
- **Research** [osu-sync 0.2.2 source](https://github.com/Finesssee/osu-sync/blob/98282627d8495d4703c6fefcf26b9b34dd732cf6/crates/osu-sync-core/src/sync/engine.rs#L409-L433) may skip an existing set ID. Inspect siblings individually. [v0.2.1 selection fixes](https://github.com/Finesssee/osu-sync/releases/tag/v0.2.1) motivate keying inspection by identity across filters. [CollectionManager 1.0.270](https://github.com/Piotrekol/CollectionManager/releases/tag/1.0.270) informs offline and cancellation cases. Later ideas include reversible exclusions and changes since last comparison.
- **Reviews** Backend and component constraints reflected above. Designer supplied all three layouts. Independent visual review found three distinct workflows and reconciled the counts. Restored the shared player, clarified included sets, added the direction hint to C and surfaced plan details in B.
- **Open questions** Which review layout should be built?

## Acceptance and verification

- [ ] Compare a mixed set in both directions and each alone. One exact match, one absent difficulty and one shared positive difficulty ID with differing revisions remain distinct. Show duplicate locations separately. Exclude conflicts, duplicates and uncertain sets from additions.
- [ ] Missing coverage never implies absence or agreement. Distinguish no index, complete empty, filtered empty and partial. Cancel keeps the last valid same-pair report. Retry failed checks without replacing valid results. Announce progress and errors.
- [ ] Check `/` for search, Enter or Space to inspect, Escape to return, and Home round trip. Clear search retains the finding filter. Clear filters keeps pair and direction. Check narrow, zoom and themes.
- **Checked** Source and requirements at `7721e0a`. All three static renders passed dimensions, overflow and fixture checks at 1440 × 900 in Explorer Dark. 48 sets = 32 matches + 16 differences. Of these, 4 held and 12 included (8 to lazer, 4 to stable).
- **Unverified** No module or runtime yet. Progress, retries, keyboard, display scaling and transfer performance remain untested. Test the integrated route after selection.
