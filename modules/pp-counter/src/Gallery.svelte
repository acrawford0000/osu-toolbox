<script lang="ts">
  import { MediaQuery } from 'svelte/reactivity';
  const compactView = new MediaQuery('(max-width: 60rem)');
  import { tick } from 'svelte';
  import {
    Badge,
    Button,
    Collection,
    Dialog,
    Icon,
    LabelValue,
    Layout,
    MediaCard,
    Note,
    SearchField,
    Select,
    StateView,
    matchWords,
  } from '@osu-toolbox/ui';
  import type { Counter } from './counters';
  import Sample from './Sample.svelte';

  let {
    counters,
    query = $bindable(''),
    status = $bindable(''),
    layout = $bindable(''),
    selected = $bindable('orbit'),
    active,
    installed,
    busy,
    native,
    install,
    show,
    publish,
    editCounter,
  }: {
    counters: readonly Counter[];
    query?: string;
    status?: string;
    layout?: string;
    selected?: string;
    active: string | null;
    installed: string[];
    busy: boolean;
    native: boolean;
    install: (id: string, add: boolean) => void;
    show: (id: string) => void;
    publish: (id: string) => void;
    editCounter?: (id: string, favorite: boolean) => void;
  } = $props();

  const statuses = [
    { value: '', label: 'All statuses' },
    { value: 'installed', label: 'Installed' },
    { value: 'missing', label: 'Not installed' },
    { value: 'visible', label: 'Visible' },
  ];
  const layouts = [
    { value: '', label: 'All layouts' },
    { value: 'full', label: 'Full stats' },
    { value: 'pp', label: 'PP only' },
  ];
  let search = $state<HTMLInputElement | null>(null);

  function stats(counter: Counter) {
    return counter.id === 'mono' ? 'pp' : 'full';
  }

  let results = $derived.by(() => {
    const matches = matchWords(query);
    return counters.filter((counter) => {
      if (status === 'visible' && counter.id !== active) return false;
      if (status === 'installed' && !installed.includes(counter.id)) return false;
      if (status === 'missing' && installed.includes(counter.id)) return false;
      if (layout && stats(counter) !== layout) return false;
      const details = stats(counter) === 'pp' ? 'PP only' : 'Full stats accuracy combo';
      return matches(`${counter.name} ${counter.description} ${details} tosu v2`);
    });
  });
  let current = $derived(results.find((counter) => counter.id === selected) ?? results[0]);
  let shown = $derived(counters.find((counter) => counter.id === active));

  function reset() {
    query = '';
    status = '';
    layout = '';
    search?.focus();
  }

  async function inspect(id: string) {
    selected = id;
    await tick();
    if (compactView.current) {
      document.getElementById('overlay-inspector')?.focus();
    }
  }
</script>

{#snippet inspector()}
  {#if current}
    {@const counter = current}
    {@const added = installed.includes(counter.id)}
    {@const onScreen = counter.id === active}
    <Layout kind="inset">
      <Layout kind="between">
        <h2 id="overlay-inspector" tabindex="-1">
          <LabelValue size="large">{counter.name}</LabelValue>
        </h2>
        {#if onScreen}
          <Badge variant="success">Visible</Badge>
        {:else}
          <Badge variant="secondary">{added ? 'Installed' : 'Not installed'}</Badge>
        {/if}
      </Layout>
      <Layout kind="tight">
        <Sample {counter} />
        <LabelValue size="tiny" tone="muted">Sample preview</LabelValue>
      </Layout>
      <Note>{counter.description}</Note>
      <Layout kind="split">
        <LabelValue tone="muted" size="small">Creator</LabelValue>
        <LabelValue size="small">osu! Toolbox contributors</LabelValue>
      </Layout>
      <Layout kind="split">
        <LabelValue tone="muted" size="small">Compatibility</LabelValue>
        <Layout kind="line">
          <Icon name="Check" size={14} /><LabelValue size="small" tone="positive">
            tosu v2
          </LabelValue>
        </Layout>
      </Layout>
      <Layout kind="split">
        <LabelValue tone="muted" size="small">Overlay size</LabelValue>
        <LabelValue size="small">{counter.width} × {counter.height} px</LabelValue>
      </Layout>
      <Layout kind="line">
        <Dialog
          title="{counter.name} credits and license"
          description={counter.id.startsWith('custom-')
            ? 'Local color design using the Toolbox renderer and tosu v2. Check its creator’s terms.'
            : 'Toolbox design using the tosu v2 feed. Distributed under the project’s terms.'}
          trigger="Credits and license"
          variant="link"
          icon="Info"
        />
      </Layout>
      {#if !added}
        <Button disabled={busy} onclick={() => install(counter.id, true)}>
          <Icon name="Download" /> Install {counter.name}
        </Button>
      {:else}
        {#if !onScreen}
          {#if shown}
            <Dialog
              variant="default"
              icon="Monitor"
              disabled={busy}
              trigger="Show {counter.name}"
              title="Replace {shown.name} with {counter.name}?"
              description="{shown.name} will close and stay installed. {counter.name} will take its place on the desktop."
              confirm="Replace {shown.name}"
              onconfirm={() => show(counter.id)}
            />
          {:else}
            <Button disabled={busy} onclick={() => show(counter.id)}>
              <Icon name="Monitor" /> Show {counter.name}
            </Button>
          {/if}
        {/if}
        {#if native || !onScreen}
          <Layout kind="between">
            {#if native}
              <Button
                variant="outline"
                title="Create a new folder for {counter.name} in tosu"
                disabled={busy}
                onclick={() => publish(counter.id)}
              >
                <Icon name="Copy" /> Copy to tosu
              </Button>
            {/if}
            {#if !onScreen}
              <Button variant="ghost" disabled={busy} onclick={() => install(counter.id, false)}>
                Remove
              </Button>
            {/if}
          </Layout>
        {/if}
      {/if}
      {#if editCounter}
        <Layout kind="stack">
          <LabelValue tone="muted" size="small">osu!lazer · Reusable HUD group</LabelValue>
          <Button
            variant="outline"
            disabled={busy}
            onclick={() => editCounter?.(counter.id, false)}
          >
            Add to Skin Studio
          </Button>
          <Button variant="ghost" disabled={busy} onclick={() => editCounter?.(counter.id, true)}>
            <Icon name="Star" />Save to Studio Favorites
          </Button>
        </Layout>
      {/if}
      {#if onScreen}
        <Note>Close {counter.name} before removing it from Toolbox.</Note>
      {:else if shown}
        <Note>{shown.name} stays visible until you confirm a switch.</Note>
      {/if}
    </Layout>
  {/if}
{/snippet}

<Layout kind="atlas-controls">
  <SearchField
    label="Search overlays"
    placeholder="Search {counters.length} overlays"
    compact
    quick
    bind:value={query}
    bind:ref={search}
  />
  <Select label="Status" options={statuses} compact bind:value={status} />
  <Select label="Layout" options={layouts} compact bind:value={layout} />
  <Button variant="outline" disabled={!query && !status && !layout} onclick={reset}>
    <Icon name="FilterX" /> Reset filters
  </Button>
</Layout>

{#if current}
  {#if compactView.current}
    <Button
      variant="link"
      onclick={() => document.getElementById('pp-card-' + current?.id)?.focus()}
    >
      Jump to overlays
    </Button>
  {/if}
  <Collection label="Overlay details" detail={inspector}>
    {#each results as counter (counter.id)}
      {@const chosen = counter.id === current.id}
      {@const live = counter.id === active}
      {@const added = installed.includes(counter.id)}
      <MediaCard
        id={'pp-card-' + counter.id}
        label="Preview {counter.name}, {live ? 'visible' : added ? 'installed' : 'not installed'}"
        selected={chosen}
        onclick={() => inspect(counter.id)}
      >
        <Sample {counter} compact />
        <Layout kind="summary">
          <Layout kind="between">
            <Layout kind="tight">
              <LabelValue><strong>{counter.name}</strong></LabelValue>
              <LabelValue size="tiny" tone="muted">
                tosu · {stats(counter) === 'pp' ? 'PP only' : 'Full stats'}
              </LabelValue>
            </Layout>
            {#if live}
              <Badge variant="success">Visible</Badge>
            {:else if chosen}
              <Badge><Icon name="Check" size={14} /> Selected</Badge>
            {:else if added}
              <Badge variant="secondary">Installed</Badge>
            {:else}
              <Badge variant="secondary">Not installed</Badge>
            {/if}
          </Layout>
        </Layout>
      </MediaCard>
    {/each}
  </Collection>
{:else}
  <StateView title="No matching overlays" description="Try another name or reset the filters." />
{/if}
