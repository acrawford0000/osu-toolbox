<script lang="ts">
  import type { Snippet } from 'svelte';
  import { PageHeader, Button, Layout, Icon } from '@osu-toolbox/ui';
  import type { Viewer } from './model';
  import type { Player } from './player.svelte';
  import type { ReplayFilters } from './library.svelte';
  import ReplaySearch from './ReplaySearch.svelte';
  let {
    viewer,
    p,
    filters,
    back,
    online,
    targetLabel,
    aside,
  }: {
    viewer: Viewer;
    p: Player;
    filters: ReplayFilters;
    back: Snippet;
    online: () => void;
    targetLabel?: string;
    aside?: Snippet;
  } = $props();
</script>

<PageHeader
  title="Search replays"
  description="Watch your recordings or preview any installed beatmap with Auto."
>
  {#snippet actions()}
    <Layout kind="row">
      <Button disabled={p.pending} onclick={() => p.load(() => viewer.open())}>
        <Icon name="FolderOpen" />Open replay
      </Button>
      <Button variant="outline" disabled={p.pending} onclick={online}>
        <Icon name="ExternalLink" />Open score link
      </Button>
      {@render back()}
    </Layout>
  {/snippet}
</PageHeader>
<ReplaySearch {viewer} {p} {filters} allowCompare={!!targetLabel} {targetLabel} {aside} />
