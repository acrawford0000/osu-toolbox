# Beatmap Auditor working brief

**Updated** 2026-12-25 · **Stage** Awaiting design choice · **Owner** Beatmap Auditor

**Next action** Dalton chooses A, B or C. [Record explicit approval](../new-program.md#before-scaffolding-or-implementation), changes and the selected reference under docs before scaffolding.

## User goal and scope

- Inspect previously indexed .osu files offline in Toolbox or standalone. Find a missing occurrence even when another copy works. Compare matching revisions without implying redundant storage. No repairs, game writes, live data, accounts or score imports.
- Start with approved stable and lazer sources. Offer Global Settings for absent grants and explicit Refresh library for an uninitialized index. Check files against the committed inventory first. Recheck one copy or retry unchecked items. Never scan on entry.

## Decisions

- **Design pending.** External evidence in `viewer-review/outputs/beatmap-auditor` includes A.png (persistent inspector), B.png (expanding table), C.png (installation comparison) and design-and-feasibility.md. All directions use the same fictional partial check.
- **Reuse.** [Catalog](../beatmap-catalog.md), shared registry, score-engine and score-bridge. The merged revision lookup can mask a missing copy. Extend the native owner with bounded, grant-checked per-location evidence and typed osu-media failure reasons. Use stable folder occurrences and verified lazer object references. Keep paths native and reports session-only.
- **Review.** Product and project reviews prioritize coverage and sibling-copy evidence. [Storage details](https://github.com/ppy/osu-wiki/blob/master/wiki/Client/Release_stream/Lazer/File_storage/en.md) explain shared objects. Backend review requires a confirmed absent leaf under a live root. Workflow and component reviews pair AppShell, SearchField, Select, Pager and Note with SplitCollection, Table or ComparisonPanel. Preserve playback and return focus.

## Current work

- **Done** Independent research, source review and three desktop proposals at d1de80d. See the external report for evidence and deferred ideas.
- **Open** Choice and scope of later media checks. Product code and scaffolding remain blocked on approval.

## Acceptance and verification

- [ ] Index one synthetic revision at two stable locations and in lazer → remove one stable file, check before refresh, see one absence and readable siblings. Different edits stay separate. Make no storage savings claims.
- [ ] Offline, blocked, malformed, changed or unsupported → separate from missing. Cancel, busy or error → keep prior authorized results. Republish → expire actions without claiming repair. Revoke → remove affected evidence.
- [ ] Both hosts offline → search, filter, inspect and recheck by keyboard. Verify compact layout, zoom, focus return, theme, cancellation, no leaked paths and unchanged game fixtures.
- **Checked** Source and fixture inspection plus independent visual review of all three revised 1440 × 900 renders. No live access or builds.
- **Unverified** Runtime, scale and host parity. After choice, follow [host checks](../new-program.md#4-verify-both-entry-points) and compare both renders with the approved image.
