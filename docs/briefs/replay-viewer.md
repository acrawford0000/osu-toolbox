# Replay Viewer working brief

**Stage** Verification · **Owner** Main agent

**Next action** Recheck exported mania holds at window boundaries, including replay precision and judgement order.

## User goal and scope

Use Rust for stable and lazer gameplay across standard, taiko, catch and mania. Keep both desktop hosts in sync and support [Score Downloader](score-downloader.md) entry.

## Decisions

- **Reuse** Keep osu-replay decoding and geometry, stable/lazer adapters, score-bridge playback, shared clock and existing viewer controls. Review official upstream rules separately by mode. No C# runtime.
- **Evidence** Review estimates in modules/replay-viewer/src/review.ts are insufficient for parity. Label emulation and distinguish recorded, calculated and unavailable HUD values.

## Current work

- **Replay search performance** — A separate metadata queue batches 16 visible revisions, revalidates 128 recent previews and ignores late replies. The native search index is scoped to one observed history version. Verify cross-host results, removal, refresh and repeated literal queries with the [card benchmark](../card-benchmark.md) and replay search tests.

- **Done** Native Rust scoring curves, map conversion for taiko and mania, sampled PP and optional ranked status. The viewer projects frame input to judgements. Timing, combo, health and failure are not a full port of either client.
- **Evidence** The initial independent score check matched seven of eight private recordings. Additional lazer mania plays included exact matches and remaining score differences. The first stable mania example matched every grade, score and maximum combo. Use synthetic regression tests in the repository. Keep the official game clients external.
- **Open** Verify more mods, spinner and catch timing, simultaneous judgement order, health drain and failure, and profile ten-way comparisons.
- **Related** [Score refresh](../../TODO.md) needs startup and return triggers, shared writer coordination, score-first checks, targeted map updates, deferred revision maintenance, persisted summaries and Force rescan comparison. Check loose replay header reuse separately.

## Acceptance and verification

- [ ] Compare timing, judgements, combo, score, HP and failures for eight client and ruleset combinations including rate changes, seeking and linked windows.
- [ ] Verify HUD, input and playback on desktop in both hosts. Use synthetic fixtures in repo, no live game writes. Record any missing reference evidence.
