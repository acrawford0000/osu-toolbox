<script module lang="ts">
  /** Native, no-mod attributes of one installed difficulty revision. */
  export type BeatmapDetails = {
    mode: number;
    cs: number;
    ar: number;
    od: number;
    hp: number;
    lengthMs?: number | null;
    bpmMin: number | null;
    bpmMax: number | null;
    stars: number | null;
    ssPp: number | null;
  };
  export type ReadBeatmapDetails = (revision: string) => Promise<BeatmapDetails | null>;
</script>

<script lang="ts">
  import LabelValue from './LabelValue.svelte';
  import Layout from './Layout.svelte';
  import Note from './Note.svelte';

  let {
    revision,
    load,
    compact,
    play,
  }:
    | {
        revision: string;
        load: ReadBeatmapDetails;
        play?: { mods: string; stars: number | null; calculator?: string };
        compact?: never;
      }
    | { revision?: never; load?: never; play?: never; compact: BeatmapDetails | null | undefined } =
    $props();

  const details = $derived(revision && load ? load(revision) : Promise.resolve(null));
  const number = new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 });
  function tempo({ bpmMin, bpmMax }: BeatmapDetails) {
    if (bpmMin === null || bpmMax === null) return '—';
    const low = number.format(bpmMin);
    const high = number.format(bpmMax);
    return low === high ? low : low + '–' + high;
  }
</script>

{#snippet stat(label: string, value: string, title: string, accent = false)}
  {#if compact}
    <LabelValue size="tiny" {title}>
      <LabelValue size="tiny" tone="muted">{label}</LabelValue>
      <strong>{value}</strong>
    </LabelValue>
  {:else}
    <Layout kind="tight">
      <LabelValue size="tiny" tone="muted" {title}>{label}</LabelValue>
      <LabelValue tone={accent ? 'accent' : 'normal'}><strong>{value}</strong></LabelValue>
    </Layout>
  {/if}
{/snippet}

{#snippet base(map: BeatmapDetails)}
  {#if map.mode === 3}
    {@render stat('Keys', number.format(map.cs) + 'K', 'Key count')}
  {:else if map.mode !== 1}
    {#if compact}{@render stat('AR', number.format(map.ar), 'Approach rate')}{/if}
    {@render stat('CS', number.format(map.cs), 'Circle size')}
    {#if !compact}{@render stat('AR', number.format(map.ar), 'Approach rate')}{/if}
  {/if}
  {@render stat('OD', number.format(map.od), 'Overall difficulty')}
  {@render stat('HP', number.format(map.hp), 'HP drain rate')}
{/snippet}

{#if !load}
  <Layout kind="tight">
    <LabelValue size="tiny" tone="muted" title="Native difficulty before mods or conversions">
      Map stats · Base
    </LabelValue>
    {#if compact}
      <Layout kind="row">{@render base(compact)}</Layout>
    {:else}
      <LabelValue size="tiny" tone="muted">
        {compact === null ? 'Unavailable' : 'Reading…'}
      </LabelValue>
    {/if}
  </Layout>
{:else}
  <Layout kind="item">
    <Layout kind="split">
      <strong>Beatmap</strong>
      <LabelValue size="tiny" tone="muted">
        {play ? 'Base difficulty before mods · lazer' : 'No mods · lazer'}
      </LabelValue>
    </Layout>
    {#await details}
      <Note live>Reading difficulty…</Note>
    {:then map}
      {#if map}
        <Layout kind="between">
          {@render base(map)}
          {#if map.lengthMs != null}
            {@const seconds = Math.floor(map.lengthMs / 1000)}
            {@render stat(
              'Length',
              Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2, '0'),
              'First object to final end, before mods',
            )}
          {/if}
          {@render stat('BPM', tempo(map), 'Tempo range in beats per minute')}
          {@render stat('Stars', map.stars?.toFixed(2) ?? '—', 'No-mod star rating', true)}
          {#if !play}
            {@render stat(
              'SS PP',
              map.ssPp?.toFixed(1) ?? '—',
              'Estimated performance for a perfect no-mod play',
              true,
            )}
          {/if}
        </Layout>
        {#if !play && map.ssPp === null}<Note>
            SS estimate unavailable for this difficulty.
          </Note>{/if}
      {:else}
        <Note>This beatmap revision is unavailable. Check your game folders.</Note>
      {/if}
    {:catch}
      <Note live>Couldn’t read this beatmap. Reopen the details to try again.</Note>
    {/await}
    {#if play}
      <Layout kind="split">
        <LabelValue size="small">Mods used · <strong>{play.mods}</strong></LabelValue>
        <LabelValue size="small">
          Play rating{play.calculator ? ' (' + play.calculator + ')' : ''} ·
          <strong>{play.stars?.toFixed(2) ?? '—'} ★</strong>
        </LabelValue>
      </Layout>
    {/if}
  </Layout>
{/if}
