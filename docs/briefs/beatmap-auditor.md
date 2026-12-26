# Beatmap Auditor working brief

**Updated** 2026-12-25 · **Stage** Integration handoff · **Owner** Beatmap Auditor

**Next action** Integration owner merges the isolated work based on cf1b565, reconciles shared registrations with Replay Manager, updates launcher baselines and runs combined verification.

## User goal and scope

Inspect indexed .osu locations in Toolbox or standalone without game writes, score imports or live data. Check before refreshing. An accessible sibling cannot hide a missing occurrence. Missing parents, blocked files and unsupported sources remain inconclusive. See the [app guide](../beatmap-auditor.md) for recovery and limits.

## Decisions

- **Approved by Dalton before scaffolding.** “For both, lets go with B default, switchable to A card view.” B is the expandable List. A uses Cards with a side inspector or compact dialog. Each host remembers its preference. Evidence in `viewer-review/outputs/beatmap-auditor` includes B.png, A.png and design-and-feasibility.md.
- **Reuse.** The [shared catalog](../beatmap-catalog.md) supplies authorized locations. score-engine checks each occurrence using osu-media instead of the alternate-copy reader. The shared refresh remains separate. All report state is session-only.
- **Review.** Product and project reviews prioritized individual evidence and keyboard return. [Storage details](https://github.com/ppy/osu-wiki/blob/master/wiki/Client/Release_stream/Lazer/File_storage/en.md) explain shared objects. Backend review added per-file grant checks, copy paging, overlap warnings and read limits. Component and workflow review led to closing compact evidence on recheck and clearing stale retries. Independent visual review checked both hosts against the selected layouts.

## Current work

- **Done** Registered both hosts, local commands, catalog capability, storage ID, standalone ports, lockfiles and targeted tests. Six rows fit alongside the expanded evidence and pager at 1440 × 900. External captures include toolbox-list.png, standalone-cards.png and each host’s compact header, list and dialog.
- **Deferred** Referenced audio and artwork follow the [backlog](../../TODO.md). No release preparation, live folders or launcher baseline edits.

## Acceptance and verification

- [x] Synthetic stable occurrences exercise absence, changed bytes, matching siblings, scope, blocked access, cancellation, publication, paging and revocation. Separate synthetic lazer object probe covers SHA verification and an unsupported header.
- [x] Five browser cases passed on both production frontends with synthetic IPC. Coverage includes filters, selection across views, keyboard focus after navigation, storage failure, retry, cancellation and compact evidence.
- **Checked** Both Vite builds, Svelte diagnostics, public UI reuse, affected-test mapping, storage identity, audit and shared catalog tests. Toolbox emitted a large chunk warning.
- **Unverified** Tauri compilation and native webviews, combined supported Realm and stable fixture, large-library timing, full verification and launcher baselines. See [host checks](../new-program.md#4-verify-both-entry-points).
