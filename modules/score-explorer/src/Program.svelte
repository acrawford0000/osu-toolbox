<script lang="ts">
  import { tick } from 'svelte';
  import { Button, Dialog, Icon, Layout, PageHeader, StateView, ToolCard } from '@osu-toolbox/ui';
  import type { Score } from './model';
  import { sample } from './sample';
  import Results from './Results.svelte';

  let {
    library,
    title = 'Score library',
    visible = true,
  }: {
    library?: { open: () => Promise<Score[] | null>; cancel: () => Promise<void> };
    title?: string;
    visible?: boolean;
  } = $props();

  let data = $state.raw<{ scores: Score[]; sample: boolean } | null>(null);
  let pending = $state(false);
  let cancelled = $state(false);
  let error = $state('');
  async function focusMain() {
    await tick();
    if (visible) document.getElementById('main')?.focus();
  }
  function replace(scores: Score[], isSample: boolean) {
    data = { scores, sample: isSample };
    error = '';
    void focusMain();
  }
  async function choose() {
    if (!library || pending) return;
    pending = true;
    cancelled = false;
    error = '';
    try {
      const scores = await library.open();
      if (!cancelled && scores) replace(scores, false);
    } catch (reason) {
      if (!cancelled)
        error =
          typeof reason === 'string'
            ? reason
            : 'Choose a closed Score Explorer library and try again.';
    } finally {
      pending = false;
      await focusMain();
    }
  }
  async function stop() {
    cancelled = true;
    try {
      await library?.cancel();
    } catch {
      error = 'The reader could not be stopped. Its result will be discarded.';
    }
  }
  function close() {
    data = null;
    error = '';
    void focusMain();
  }
</script>

{#snippet picker()}
  {#if library}
    <Button disabled={pending} onclick={choose}>
      <Icon name="FolderOpen" />{data ? 'Change library' : 'Open library'}
    </Button>
  {/if}
{/snippet}

<Layout>
  <PageHeader
    {title}
    description={data
      ? data.sample
        ? 'Sample library · Fictional plays'
        : 'Saved library · Read-only'
      : 'Browse local plays from osu!stable and osu!lazer.'}
  >
    {#snippet actions()}
      <Layout kind="row">
        {#if data}
          <Button variant="outline" disabled={pending} onclick={close}>Close library</Button>
          {@render picker()}
        {:else if library && visible}
          <Dialog
            trigger="Find my library"
            title="Where to look"
            icon="Info"
            description="First close the original Score Explorer so it can finish saving."
          >
            <p>
              On Windows, paste %LOCALAPPDATA%&#92;dev.score-explorer.desktop into the file picker
              and choose library.sqlite.
            </p>
            <p>
              On other systems, look in Score Explorer’s local application data folder. Open the
              original file in place. An incomplete copy can be missing recent plays.
            </p>
            <p>
              This reader supports up to 100,000 stored records in a closed database of up to 512
              MiB. Direct game imports are still in development.
            </p>
          </Dialog>
        {/if}
      </Layout>
    {/snippet}
  </PageHeader>
  {#if error}
    <StateView kind="error" title="Couldn’t open the library" description={error}>
      {#snippet action()}<Button variant="outline" onclick={choose} disabled={pending}>
          Try again
        </Button>{/snippet}
    </StateView>
  {/if}
  {#if pending}
    <StateView
      kind="loading"
      title={cancelled ? 'Stopping…' : 'Opening library…'}
      description="The original library stays unchanged."
    >
      {#snippet action()}<Button variant="outline" onclick={stop} disabled={cancelled}>
          Cancel
        </Button>{/snippet}
    </StateView>
  {/if}
  {#if data}
    {#key data}
      {#if data.scores.length}
        <Results scores={data.scores} {visible} />
      {:else}
        <StateView
          title="No saved scores"
          description="Choose another library or save plays in the original Score Explorer first."
        />
      {/if}
    {/key}
  {:else if !pending}
    <ToolCard
      icon="ChartNoAxesCombined"
      title={library ? 'Open your saved scores' : 'Explore a sample library'}
      description={library
        ? 'Close the original Score Explorer, then select its library.sqlite file. Your scores stay on this device.'
        : 'Try the controls with fictional scores. Open a saved library from the desktop app.'}
    >
      {#snippet actions()}
        {@render picker()}
        <Button variant={library ? 'outline' : 'default'} onclick={() => replace(sample(), true)}>
          Try sample<Icon name="ArrowRight" />
        </Button>
      {/snippet}
    </ToolCard>
  {/if}
</Layout>
