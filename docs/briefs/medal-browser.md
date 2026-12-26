# Medal Browser working brief

**Updated** 2026-12-25 · **Stage** Combined integration · **Owner** Medal Browser

**Next action** Verify the combined artwork, award filters and nearby plays in both hosts.

## User goal and scope

Search and inspect medals, track earned and remaining medals for the shared default username, and retain timestamped catalog details and per-player snapshots across restarts or outages. No game access, player lookup on open or separate credentials.

## Decisions

- **Approved by Dalton before scaffolding** B progress List by default and A Gallery with inspector, selectable at the top. Each host remembers the choice. Persist snapshots locally, superseding the early session-only proposal. References in `viewer-review/outputs/medal-browser` are B.png and A.png.
- **Reuse** [App guide](../medal-browser.md), [shared UI](../../DESIGN_SYSTEM.md), native osu-api and shared settings. The anonymous [Osekai catalog](https://github.com/Osekai/legacy-api-docs/wiki/Medals) is explicitly downloaded. Dalton requested official osu! pictures in List, Gallery and details. Missing art loads automatically on open, with saved images available across restarts. Local category icons remain the fallback. No catalog or artwork distribution.
- **Evidence** Compare toolbox-list.png and standalone-list.png with B, and toolbox-gallery.png and standalone-gallery.png with A. Compact versions and unknown-player.png use synthetic IPC fixtures.

## Current work

- **Done** Both hosts, libraries, storage and tests. Project, workflow and component review prompted identity gating, focus and paging fixes. Backend review prompted bounded cache repair, directory checks and case-safe player isolation. Independent visual review found both layouts usable in both hosts.
- **Nearby plays** Dalton approved the incremental Toolbox shortcut in both detail views. [Score Explorer](../score-explorer.md#nearby-plays) reads the shared managed snapshot by local account ID and UTC instant. Keep the optional callback when merging filters and artwork. Verify with `tests/nearby-plays.spec.ts` alongside the original medal fixtures.
- **Pictures** Twelve public samples passed native download, validation, offline reuse and corruption recovery. Both hosts used those cached images in offline browser tests. See `*-official-*.png` in the evidence folder. Pre-artwork catalogs need one explicit Refresh catalog for filenames.
- **Newly earned** Dalton approved the incremental feature. Compare verified snapshots by numeric account ID in memory, including in-session renames. Reuse the shared saved progress and catalog commands. No change to storage or Results. Both views share filtering and date order.
- **Integration** Reserve preview 4429 and development 1429. Combine launcher, browser-builds, shared registration, lockfile and README changes with adjacent work. Keep the existing shared username prerequisite.
- **Open** Live authenticated lookup, installed webviews and signed distribution remain unverified. No release work authorized.

## Acceptance and verification

- [x] Both browser hosts, desktop and compact, List and Gallery, delayed Settings focus, filtered selection, launcher return, new window and reload.
- [x] Offline retry, failed refresh, absent cache, player switch during request, malformed or partial responses and last-good recovery.
- [x] Public native catalog round trip reopened 353 validated records in temporary storage. No player request.
- **Checked** Targeted Playwright tests repeated twice, Rust tests and doctests, Clippy with warnings denied, backend and UI registration, affected-test mapping, Svelte MCP and type checks. See the guide for commands.
- **Unverified** Full combined suite, other platform webviews, live credentials and updater provisioning.
