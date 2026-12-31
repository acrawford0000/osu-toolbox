<script lang="ts">
  import SkinPicker from './SkinPicker.svelte';
  import { Layout, Button, MediaControl, Select, Note, Icon } from '@osu-toolbox/ui';
  import type { Snippet } from 'svelte';
  import type { MixerState, MixerAction } from './mixer';
  let {
    links,
    skinSearch,
    send,
    collapse,
    actions,
  }: {
    links: MixerState;
    skinSearch: { query: string; source: string };
    send: (action: MixerAction) => void;
    collapse?: () => void;
    actions?: Snippet;
  } = $props();
  const choices = $derived(links.choices);
  const busy = $derived(links.busy);
</script>

<Layout kind="compact">
  {#if links.attempts.length}
    <Select
      label="New window replay"
      options={links.attempts}
      bind:value={() => links.target, (v) => send({ type: 'target', value: v })}
    />
  {/if}
  <Layout kind="pair">
    <SkinPicker
      search={skinSearch}
      label="New window skin"
      searchLabel="Search skins"
      options={choices}
      bind:value={() => links.destination, (v) => send({ type: 'destination', value: v })}
    />
    <Layout kind="row">
      <Button disabled={busy || links.full || !links.ready} onclick={() => send({ type: 'open' })}>
        Pop out replay
      </Button>
      {@render actions?.()}{#if collapse}<Button variant="ghost" size="sm" onclick={collapse}>
          <Icon name="ChevronUp" />Collapse
        </Button>{/if}
    </Layout>
  </Layout>
  {#if links.full}<Note live>
      All 10 previews are open. Close one in Skin Studio or Replay Viewer to open another.
    </Note>{/if}
  {#if links.slots.length}
    <Layout kind="row">
      {#if !links.comparing}<MediaControl
          label="Main window hitsounds"
          bind:value={
            () => (links.windowsOnly ? 0 : links.main),
            (v) => send({ type: 'master', gain: Number(v) })
          }
        />{/if}
      <Button size="sm" variant="outline" onclick={() => send({ type: 'main' })}>Main only</Button>
      <Button size="sm" variant="outline" onclick={() => send({ type: 'all' })}>
        All hitsounds
      </Button>
      <Note>One music track · Play and seek in any window</Note>
    </Layout>
  {/if}
  {#each links.slots as win (win.id)}
    <Layout kind="row">
      {#if win.track}
        <strong>{win.track}</strong>
      {:else if links.attempts.length}
        <Select
          label={'Window ' + win.id + ' replay'}
          options={links.attempts}
          bind:value={
            () => links.slots.find((item) => item.id === win.id)?.attempt ?? 'follow',
            (v) => send({ type: 'attempt', id: win.id, value: v })
          }
        />
      {/if}
      <SkinPicker
        search={skinSearch}
        label={'Window ' + win.id + ' skin'}
        searchLabel="Search skins"
        options={choices}
        disabled={busy}
        bind:value={
          () => links.slots.find((item) => item.id === win.id)?.source ?? 'main',
          (v) => send({ type: 'change', id: win.id, value: v })
        }
      />
      <MediaControl
        label={'Window ' + win.id + ' hitsounds'}
        bind:value={
          () => links.slots.find((item) => item.id === win.id)?.gain ?? 0,
          (v) => send({ type: 'volume', id: win.id, gain: Number(v) })
        }
      />
      <Button size="sm" variant="outline" onclick={() => send({ type: 'solo', id: win.id })}>
        Solo {win.id}
      </Button>
      <Button size="sm" variant="ghost" onclick={() => send({ type: 'close', id: win.id })}>
        Close window {win.id}
      </Button>
    </Layout>
  {/each}
</Layout>
