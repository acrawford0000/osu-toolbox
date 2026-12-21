<script lang="ts">
  import { tick } from 'svelte';
  import { Button, LabelValue, Layout, Note, Panel, Select } from '@osu-toolbox/ui';
  import { nameConflict, type LibrarySummary, type NameLink } from '@osu-toolbox/score-queries';
  import type { LibrarySession } from './library.svelte';

  let { session, summary }: { session: LibrarySession; summary: LibrarySummary } = $props();
  let disabled = $derived(!!session.busy);
  let from = $state('');
  let to = $state('');
  let links = $derived(summary.nameLinks);
  let available = $derived(summary.players.filter((p) => p.value !== 'name:'));
  let imported = $derived(new Map(summary.importedPlayers.map((p) => [p.value, p])));
  let display = $derived(available.find((p) => p.value === to));
  let previous = $derived(available.find((p) => p.value === from));
  let problem = $derived(
    display && previous
      ? nameConflict(
          from,
          to,
          links.filter((link) => !link.problem),
        )
      : '',
  );
  let options = $derived([
    { value: '', label: 'Choose a player' },
    ...available.map((p) => ({ value: p.value, label: p.label + ' · ' + plays(p.count) })),
  ]);

  function plays(count: number) {
    return count.toLocaleString() + (count === 1 ? ' play' : ' plays');
  }
  function name(key: string) {
    return (
      imported.get(key)?.label ?? (key.startsWith('name:') ? key.slice(5) : 'ID ' + key.slice(3))
    );
  }
  async function update(target: EventTarget | null, next: NameLink[]) {
    const panel = target instanceof HTMLElement ? target.closest('section') : null;
    await session.setNameLinks(next);
    from = '';
    to = '';
    await tick();
    // Saving disables the active button and unlinking removes it.
    if (document.activeElement === document.body)
      panel?.querySelector<HTMLElement>('select, button')?.focus({ preventScroll: true });
  }
</script>

<Panel title="Player names" icon="Users">
  <Note>
    Group all local plays from the selected names, even if a former username now belongs to another
    account. Original names and account IDs stay unchanged. You can unlink at any time.
  </Note>
  {#if available.length > 1}
    <Layout kind="grid">
      <Select label="Display name" {options} {disabled} bind:value={to} />
      <Select label="Previous username" {options} {disabled} bind:value={from} />
    </Layout>
    <Layout kind="between">
      <Note live>
        {#if problem}
          {problem}
        {:else if display && previous}
          {plays(display.count + previous.count)} will appear under
          <strong><bdi>{display.label}</bdi></strong>.
        {:else}
          Choose the name to show and a previous username to link.
        {/if}
      </Note>
      <Button
        disabled={disabled || !display || !previous || !!problem}
        onclick={(event) =>
          update(event.currentTarget, [
            ...links.filter((link) => link.from !== from),
            { from, to },
          ])}
      >
        Link names
      </Button>
    </Layout>
  {:else if !links.length}
    <Note>Import scores under at least two different names to link them.</Note>
  {/if}
  {#each links as link (link.from)}
    <Layout kind="pair">
      <Layout kind="tight">
        <LabelValue>
          <bdi>{name(link.from)}</bdi> → <strong><bdi>{name(link.to)}</bdi></strong>
        </LabelValue>
        {#if link.problem}
          <Note>Link inactive. {link.problem}</Note>
        {:else}
          <Note>{plays(imported.get(link.from)!.count)} linked</Note>
        {/if}
      </Layout>
      <Button
        variant="outline"
        size="sm"
        {disabled}
        aria-label={'Unlink ' + name(link.from) + ' from ' + name(link.to)}
        onclick={(event) =>
          update(
            event.currentTarget,
            links.filter((l) => l !== link),
          )}
      >
        Unlink
      </Button>
    </Layout>
  {/each}
</Panel>
