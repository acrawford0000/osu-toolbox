# PP Recommender working brief

**Updated** 2026-12-31 · **Stage** Awaiting design choice · **Owner** PP Recommender

**Next action** Dalton chooses [A](../pp-recommender-design/A.png), [B](../pp-recommender-design/B.png) or [C](../pp-recommender-design/C.png). Record the explicit choice and any changes here before scaffolding. This phase ends with the decision request.

## User goal and scope

- [Planned app](../../TODO.md#pp-recommender) · Use public top plays to find a specific difficulty, understand the fit and estimated play PP, optionally restrict to installed copies, then request that difficulty in osu!.
- Unified Tauri Toolbox only, proposed route `#pp-recommender`. Synthetic data only. No game or account changes, shared UI edits, other app changes or release work.

## Decisions

- **Design pending** · A compares six difficulties in a table with a bottom selection bar. B keeps the reason, scenario and actions beside a ranked list. C puts the selection above a cover grid. No approval implied by review.
- **Reuse** · [Score Downloader](../score-downloader.md) for explicit player and mode lookup. [Beatmap Explorer](../beatmap-explorer.md) for exact installed revisions, including unplayed maps. Component review supports AppShell, Field, Select, Checkbox, Note, StateView, Button and LabelValue with Table, SplitCollection / MediaRow or Collection / MediaCard. Use an inline Inspect action instead of MediaRow’s dialog trigger. No new shared controls proposed.
- **Evidence** · [Pool research, source review and checks](../pp-recommender-design/research.md). Product review favors dated aggregates and explicit fit reasons. Backend and project reviews ruled out substituting perfect NM PP for a scenario. Workflow and visual reviews separated installation, scoring and default-client dispatch.

## Current work

- **Done** · Independent reviews, designer specifications and revised renders at 1304 × 950 in Explorer Dark. Same fictional Nori, 100 public bests, six installed results and Sea of Glass [Tidal Shift]. The 312 pp at 98% NM full combo is illustrative.
- **Open** · Source permissions, complete revision joins, supported rulesets and scoring presets, and client behavior remain unverified. The example uses osu!standard and stable scoring. No app code or live service access.

## Acceptance and verification

- [ ] Focus Player, submit with Enter, announce results, inspect without launching. Keep filters separate from scenario reset. Escape returns focus. Preserve selection, position, focus and shared playback through Home without another lookup or launch.
- [ ] Offline startup offers examples or available session data. Show connection setup, missing scan, zero matches, sparse scores and stale refresh distinctly. Cancel or retry without losing good results. Ignore late responses.
- [ ] Verify exact siblings and revisions across stable, lazer and both. Handle unknown tags, impossible plays and missing handlers. Copy the exact difficulty link on failure.
- **Checked** · Source and capability review at `7721e0a`. Three static renders and independent visual recheck. Revised installation label, all-map scenario scope and selected pattern.
- **Unverified** · No runtime or integration checks in this phase. After approval use the [Toolbox verification plan](../new-program.md#4-verify-the-toolbox-workflow), including narrow layouts, themes, keyboard, zoom, native checks and repeat independent visual and project review.
