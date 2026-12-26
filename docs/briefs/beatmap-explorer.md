# Beatmap Explorer working brief

**Stage** Integration handoff · **Owner** Shared collections

## Shared Toolbox copies

The approved incremental collection filter uses the [shared picker](../../packages/ui/src/components/CollectionPicker.svelte) and existing version database. Filter by immutable ID and version, preserve all ordered entries when appending and require a deliberate retry on conflict. See the [app guide](../beatmap-explorer.md) and both-host cases in [Playwright](../../tests/beatmap-explorer.spec.ts). Integration should run the native collection_copies and beatmap_atlas tests with the exchange workstream's create-from-hashes API.
