<script lang="ts">
  import { tick, type Snippet } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import {
    Badge,
    Button,
    Collection,
    Icon,
    type IconName,
    LabelValue,
    Layout,
    MediaCard,
    Table,
  } from '@osu-toolbox/ui';
  import Solution from './Solution.svelte';
  import type { Pictures } from './pictures';
  import type { Medal, Progress, OpenNearby } from './types';

  let {
    rows,
    pictures,
    gallery,
    alwaysShowSolution,
    selected,
    select,
    progress,
    openReference,
    openNearby,
    pagination,
    empty,
  }: {
    rows: Medal[];
    pictures: Pictures;
    gallery: boolean;
    alwaysShowSolution: boolean;
    selected: number | null;
    select: (id: number | null) => void;
    progress: Progress | null;
    openReference: () => void;
    openNearby?: OpenNearby;
    pagination?: Snippet;
    empty: Snippet;
  } = $props();

  let failed = $state<Record<number, string>>({});
  const narrow = new MediaQuery('max-width: 719px');
  const dates = new Intl.DateTimeFormat('en-GB', {
    day: '2-digit',
    month: 'short',
    year: 'numeric',
    timeZone: 'UTC',
  });
  let earned = $derived(new Map(progress?.awards.map((award) => [award.id, award.earned])));
  let current = $derived(rows.find((row) => row.id === selected));

  function symbol(category: string): IconName {
    if (/skill/i.test(category)) return 'Star';
    if (/dedication/i.test(category)) return 'Trophy';
    if (/hush/i.test(category)) return 'Eye';
    if (/pack/i.test(category)) return 'Layers';
    return 'Sparkles';
  }

  async function toggle(id: number) {
    const closing = id === selected;
    select(closing ? null : id);
    await tick();
    const opener = document.getElementById('medal-' + id);
    if (!opener) return;
    if (closing) opener.focus();
    else if (gallery) document.getElementById('medal-close')?.focus();
    else {
      opener.focus({ preventScroll: true });
      opener.closest('tr')?.nextElementSibling?.scrollIntoView({ block: 'nearest' });
    }
  }

  function escape(event: KeyboardEvent) {
    if (event.key !== 'Escape' || event.defaultPrevented || !current) return;
    if (!(event.target instanceof Element && event.target.closest('[data-medal-results]'))) return;
    const opener = event.target.closest('[id^="medal-"][aria-label^="Inspect "]');
    if (opener && opener.id !== 'medal-' + current.id) return;
    event.preventDefault();
    toggle(current.id);
  }
</script>

<svelte:window onkeydown={escape} />

{#snippet art(medal: Medal, width: number)}
  {@const image = pictures[medal.id]}
  {#if image && image.name === medal.picture && failed[medal.id] !== image.src}
    <img
      src={image.src}
      alt=""
      {width}
      draggable={false}
      decoding="async"
      onerror={() => (failed[medal.id] = image.src)}
    />
  {:else}
    <LabelValue tone="accent">
      <Icon name={symbol(medal.category)} size={width < 32 ? 20 : 32} />
    </LabelValue>
  {/if}
{/snippet}

{#snippet status(id: number)}
  {#if earned.has(id)}
    <Badge variant="success"><Icon name="CircleCheck" size={14} />Earned</Badge>
  {:else if progress}
    <Badge variant="outline"><Icon name="CircleDashed" size={14} />Remaining</Badge>
  {:else}
    <Badge variant="outline"><Icon name="CircleQuestionMark" size={14} />Unknown</Badge>
  {/if}
{/snippet}

{#snippet earnedOn(id: number)}
  {@const value = earned.get(id)}
  {#if value && Number.isFinite(Date.parse(value))}
    <time datetime={value} title={value}>{dates.format(new Date(value))}</time>
  {:else}
    <LabelValue tone="muted">{earned.has(id) ? 'Unavailable' : '—'}</LabelValue>
  {/if}
{/snippet}

{#snippet facts(medal: Medal)}
  <Layout kind="tight">
    <Layout kind="split">
      <LabelValue tone="muted">Category</LabelValue><LabelValue>{medal.category}</LabelValue>
    </Layout>
    <Layout kind="split">
      <LabelValue tone="muted">Mode</LabelValue><LabelValue>{medal.mode}</LabelValue>
    </Layout>
    {#if earned.has(medal.id)}
      <Layout kind="split">
        <LabelValue tone="muted">Earned on (UTC)</LabelValue>{@render earnedOn(medal.id)}
      </Layout>
    {/if}
  </Layout>
{/snippet}

{#snippet requirement(medal: Medal)}
  <Layout kind="tight">
    <strong>Medal hint</strong>
    <LabelValue>{medal.description || 'No public hint available.'}</LabelValue>
    {#key medal.id + ':' + alwaysShowSolution}
      <Solution text={medal.solution} always={alwaysShowSolution} />
    {/key}
  </Layout>
{/snippet}

{#snippet reference(medal: Medal)}
  <Layout kind="tight">
    {#if openNearby && progress && earned.has(medal.id)}
      {@const date = earned.get(medal.id)}
      {#if date && /(?:Z|[+-]\d\d:\d\d)$/i.test(date) && Number.isFinite(Date.parse(date)) && Number.isSafeInteger(progress.id) && progress.id > 1}
        {@const award = {
          medal: medal.name,
          username: progress.username,
          playerId: progress.id,
          earned: date,
        }}
        <Button onclick={() => openNearby?.(award)}>
          View nearby plays <Icon name="ArrowRight" />
        </Button>
      {:else}
        <LabelValue tone="muted">Refresh progress to check the account and award time.</LabelValue>
      {/if}
    {/if}
    <Button variant="outline" onclick={() => openReference()} aria-describedby="medal-spoilers">
      Open Osekai Inex <Icon name="ExternalLink" size={14} />
    </Button>
    <span id="medal-spoilers">
      <LabelValue tone="muted" size="tiny">External site · May reveal solutions</LabelValue>
    </span>
  </Layout>
{/snippet}

{#snippet inspector()}
  {#if current}
    <Layout kind="inset">
      <Layout kind="between">
        <LabelValue size="small" tone="muted">Medal details</LabelValue>
        <Button
          id="medal-close"
          variant="ghost"
          size="icon-sm"
          aria-label="Close medal details"
          onclick={() => toggle(current.id)}
        >
          <Icon name="X" />
        </Button>
      </Layout>
      <Layout kind="center">
        {@render art(current, 110)}
      </Layout>
      <Layout kind="center"><LabelValue size="headline">{current.name}</LabelValue></Layout>
      <Layout kind="center">{@render status(current.id)}</Layout>
      {@render facts(current)}
      {@render requirement(current)}
      {@render reference(current)}
    </Layout>
  {:else}
    <Layout kind="inset">
      <LabelValue size="small" tone="muted">Medal details</LabelValue>
      <LabelValue>Select a medal to see its hint and solution.</LabelValue>
    </Layout>
  {/if}
{/snippet}

<div data-medal-results>
  {#if gallery}
    <Collection
      label="Medal details"
      detail={inspector}
      pagination={rows.length ? pagination : empty}
    >
      {#each rows as medal (medal.id)}
        <MediaCard
          id={'medal-' + medal.id}
          label={'Inspect ' + medal.name}
          selected={medal.id === selected}
          onclick={() => toggle(medal.id)}
        >
          <Layout kind="inset">
            <Layout kind="center">
              {@render art(medal, 68)}
            </Layout>
            <Layout kind="center"><LabelValue size="large">{medal.name}</LabelValue></Layout>
            <Layout kind="center">
              <LabelValue size="small" tone="muted">{medal.category}</LabelValue>
              {@render status(medal.id)}
            </Layout>
          </Layout>
        </MediaCard>
      {/each}
    </Collection>
  {:else if !rows.length}
    {@render empty()}
  {:else}
    <Layout>
      <Layout kind="frame">
        <Table.Root density="compact" aria-label="Medals">
          <Table.Header>
            <Table.Row>
              <Table.Head scope="col">Medal</Table.Head>
              {#if !narrow.current}
                <Table.Head scope="col">Category</Table.Head>
                <Table.Head scope="col">Mode</Table.Head>
              {/if}
              <Table.Head scope="col">Status</Table.Head>
              {#if !narrow.current}
                <Table.Head scope="col">Earned on (UTC)</Table.Head>
              {/if}
            </Table.Row>
          </Table.Header>
          <Table.Body>
            {#each rows as medal (medal.id)}
              {@const active = medal.id === selected}
              <Table.Row
                data-state={active ? 'selected' : undefined}
                onclick={(event) => {
                  if (!(event.target as Element).closest('button')) toggle(medal.id);
                }}
              >
                <Table.Cell wrap>
                  <Button
                    variant="row"
                    size="auto"
                    id={'medal-' + medal.id}
                    aria-label={'Inspect ' + medal.name}
                    aria-expanded={active}
                    onclick={() => toggle(medal.id)}
                  >
                    <Icon name={active ? 'ChevronUp' : 'ChevronDown'} size={14} />
                    {@render art(medal, 28)}
                    <strong>{medal.name}</strong>
                  </Button>
                </Table.Cell>
                {#if !narrow.current}
                  <Table.Cell wrap>{medal.category}</Table.Cell>
                  <Table.Cell>{medal.mode}</Table.Cell>
                {/if}
                <Table.Cell>{@render status(medal.id)}</Table.Cell>
                {#if !narrow.current}
                  <Table.Cell numeric>{@render earnedOn(medal.id)}</Table.Cell>
                {/if}
              </Table.Row>
              {#if active}
                <Table.Row data-state="detail">
                  <Table.Cell colspan={narrow.current ? 2 : 5} wrap>
                    <Layout kind="pair">
                      <Layout kind="inset">
                        {#if narrow.current}{@render facts(medal)}{/if}
                        <Layout kind="line">
                          {@render art(medal, 68)}{@render requirement(medal)}
                        </Layout>
                      </Layout>
                      {@render reference(medal)}
                    </Layout>
                  </Table.Cell>
                </Table.Row>
              {/if}
            {/each}
          </Table.Body>
        </Table.Root>
      </Layout>
      {@render pagination?.()}
    </Layout>
  {/if}
</div>
