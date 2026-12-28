# Beatmap Explorer working brief

**Stage** Integration handoff · **Owner** Shared collections

## Shared Toolbox copies

The approved incremental collection filter uses the [shared picker](../../packages/ui/src/components/CollectionPicker.svelte) and existing version database. Filter by immutable ID and version, preserve all ordered entries when appending and require a deliberate retry on conflict. See the [app guide](../beatmap-explorer.md) and both-host cases in [Playwright](../../tests/beatmap-explorer.spec.ts). Integration should run the native collection_copies and beatmap_atlas tests with the exchange workstream's create-from-hashes API.

## Slint migration

User approved the released Toolbox layout for Toolbox and standalone and waived the A/B/C pause. Preserve newer behavior, accessibility and offline use. The beatmap-explorer workstream owns the module. Parent owns the host, verification and sign-off.

- Reuse Catalog, media and the shared native controls.
- Filter local maps, inspect revisions and restore selection. Check cancellation, restart and failure recovery.
- [Workflow evidence](../slint-workflows.md) and [integration status, revisions and reviews](../slint-port.md). Native parity is pending.

### Compiled evidence

- Run hosts15, ff44def, Toolbox and standalone, WGPU and software. The callback checks passed with temporary data. Reject excess search terms, filter the atlas and publish two collection revisions with the pinned copy preserved.
- Next release comparison against v0.10.1, a1b3b61. Clear the error, select an atlas point and filter by collection. Verify the surviving point keeps its coordinates.
- 005eb54 adds the selected map soundtrack, with the transport connected in 571f965. Verify selection changes while loading and inspect the queue after leaving the app.
