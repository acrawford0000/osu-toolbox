# Playstyle Analyzer working brief

**Stage** Integration handoff · **Owner** Playstyle Analyzer

## Outcome

Both hosts inspect saved stable and lazer scores offline. Choose one player, ruleset and sample, inspect strengths or practice areas, check the supporting plays and optionally measure standard replay aim for confirmed tablet periods. No game, hardware or driver writes. Empty history points to Score Explorer. Cancel, refresh or retry locally.

## Decisions

Dalton explicitly delegated selection of two layouts before implementation. Independent visual review of the three synthetic 1440 × 900 renders in ignored .toolbox-work ranked **B.png** first (persistent skill list and supporting play inspector), **C.png** second (numeric comparison table), A.png third (paired panels risk conflating sparse and weak). Build B with labeled counts, aligned evidence columns and C's comparison as an alternate view. No separate design system.
Workflow and component reviews identified AppShell, rail, SearchPicker, Select, Metrics, Panel, Layout, Table, Pager and screenHistory. Project review requires registered standalone storage, exact mode/hash joins, independent coverage and conservative association. Product review highlighted [best play bias](https://github.com/ppy/osu-web/blob/master/app/Models/Traits/UserScoreable.php#L26-L51), [independent input settings](https://github.com/ppy/osu-wiki/blob/master/wiki/Guides/Tablet_conversion/en.md) and [unknown assignments](https://github.com/Mindus1/osu-tablet-optimizer/pull/13). Capabilities include saved history, gameplay tags and verified local playback.

## Acceptance

[Guide and limits](../playstyle-analyzer.md) · [Synthetic suite](../../tests/playstyle-analyzer.spec.ts) · [Selected layout](../../apps/desktop/toolbox/public/previews/playstyle-analyzer-dark.webp)

- Implemented both hosts, local score worker and replay adapter, plus dated tablet history. Review fixes include opposing direction agreement, native cancellation isolated from playback, excluding legacy lazer imports from device attribution, per-player drafts, failed-save recovery and keyboard focus restoration.
- Both production web builds and native checks passed. Targeted Rust tests passed for tablet projection, shared storage, suite and tag adoption. Both-host synthetic browser tests cover keyboard navigation, launcher return, cancellation, correction, ranking and sparse results. Svelte diagnostics, UI and backend checks passed. Reviewed all nine home previews. The visual reviewer confirmed B in both hosts and C as an alternate.
- Integration owns cross-app snapshots, full verification and release. Native WebView end-to-end operation, performance on large collections and the value of hardware trials remain unverified. Keep updater signing and distribution disabled until registered.

## Slint migration

User approved the released Toolbox layout for Toolbox and standalone and waived the A/B/C pause. Preserve newer behavior, accessibility and offline use. The playstyle-analyzer workstream owns the module. Parent owns the host, verification and sign-off.

- Reuse History, replay analysis and the shared native controls.
- Compare periods and review source plays. Check cancellation, restart and failure recovery.
- [Workflow evidence](../slint-workflows.md) and [integration status, revisions and reviews](../slint-port.md). Native parity is pending.

### Compiled evidence

- Run hosts15, ff44def, Toolbox and standalone, WGPU and software. The callback checks passed with temporary data. Demo shows 72 plays and Precision has details.
- Next release comparison against v0.10.1, a1b3b61. Compare All history with Local best using retries and two revisions. Check one best play per revision and inspect its evidence.
