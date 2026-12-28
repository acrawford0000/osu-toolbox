# Beatmap Auditor working brief

**Updated** 2026-12-26 · **Stage** Integration handoff · **Owner** Beatmap Auditor

**Next action** Integration owner merges the audio extension and runs combined verification. No registration or storage changes are needed.

## User goal and scope

Inspect indexed .osu locations in Toolbox or standalone without game writes, score imports or live data. Check before refreshing. An accessible sibling cannot hide a missing occurrence. Missing parents, blocked files and unsupported sources remain inconclusive. See the [app guide](../beatmap-auditor.md) for recovery and limits.

## Decisions

- **Approved by Dalton before scaffolding.** “For both, lets go with B default, switchable to A card view.” B is the expandable List. A uses Cards with a side inspector or compact dialog. Each host remembers its preference. Evidence in `viewer-review/outputs/beatmap-auditor` includes B.png, A.png and design-and-feasibility.md.
- **Reuse.** The [shared catalog](../beatmap-catalog.md) supplies authorized locations. score-engine checks each occurrence using osu-media instead of the alternate-copy reader. The shared refresh remains separate. All report state is session-only.
- **Review.** Product and project reviews prioritized individual evidence and keyboard return. [Storage details](https://github.com/ppy/osu-wiki/blob/master/wiki/Client/Release_stream/Lazer/File_storage/en.md) explain shared objects. Backend review added per-file grant checks, copy paging, overlap warnings and read limits. Component and workflow review led to closing compact evidence on recheck and clearing stale retries. Independent visual review checked both hosts against the selected layouts.

## Current work

- **Done** Registered both hosts, local commands, catalog capability, storage ID, standalone ports, lockfiles and targeted tests. Six rows fit alongside the expanded evidence and pager at 1440 × 900. External captures include toolbox-list.png, standalone-cards.png and each host’s compact header, list and dialog.
- **Audio** Extended the existing check, filters and shared evidence in the approved List and Cards. No navigation or layout redesign. Use the indexed stable path or lazer object only after verifying the map. Group by installation and asset, deduplicate verified difficulty copies, and recheck the whole asset with a stable selection ID. Unresolved or unsafe audio stays unchecked. Presence only, with optional artwork outside this check.
- **Review** Independent project, backend and workflow reviews covered search beyond the first page, mixed-case nested paths, retry identity and recovery in both hosts. Synthetic List, Cards and compact evidence captures stay outside version control.

## Acceptance and verification

- [x] Synthetic stable occurrences exercise absence, changed bytes, matching siblings, scope, blocked access, cancellation, publication, paging and revocation. Stable fixtures include missing shared audio, duplicate difficulties, separate folders, unsafe references and blocked access. Separate synthetic lazer object probes cover SHA verification, absent audio leaves, missing shards and an unsupported header.
- [x] Nine browser cases passed across both production frontends with synthetic IPC. Coverage includes 17 affected difficulties, grouped recheck, filters, selection across views, keyboard focus after navigation, storage failure, retry, cancellation and compact evidence.
- **Checked** Both Vite builds, Svelte diagnostics, public UI reuse, affected-test mapping, storage identity, audit and shared catalog tests. Toolbox emitted a large chunk warning.
- **Unverified** Tauri compilation and native webviews, combined supported Realm and stable fixture, large-library timing, full verification and launcher baselines. See [host checks](../new-program.md#4-verify-both-entry-points).

## Slint migration

User approved the released Toolbox layout for Toolbox and standalone and waived the A/B/C pause. Preserve newer behavior, accessibility and offline use. The beatmap-auditor workstream owns the module. Parent owns the host, verification and sign-off.

- Reuse Profile audit, folder grants and the shared native controls.
- Scan approved copies, cancel and recheck missing files. Check cancellation, restart and failure recovery.
- [Workflow evidence](../slint-workflows.md) and [integration status, revisions and reviews](../slint-port.md). Native parity is pending.

### Compiled evidence

- Run hosts15, ff44def, Toolbox and standalone, WGPU and software. The callback checks passed with temporary data. Reject excess search terms, scan two approved temporary maps, verify missing audio and recheck after repair.
- Next release comparison against v0.10.1, a1b3b61. Check two copies with missing audio, cancel a recheck and verify the last complete evidence survives.
- List and Cards preferences landed in 6d9941a. Verify independent host preferences.
