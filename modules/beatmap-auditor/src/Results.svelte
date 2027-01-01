<script lang="ts">
  import { songTitle } from '@osu-toolbox/ui';
  import { tick } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import {
    Button,
    Icon,
    LabelValue,
    Layout,
    MediaCard,
    Modal,
    Panel,
    Table,
  } from '@osu-toolbox/ui';
  import { labels, type Finding } from './desktop';
  import Evidence from './Evidence.svelte';
  import FindingBadge from './FindingBadge.svelte';

  let {
    items,
    selected,
    select,
    cards,
    recheck,
    changeCopies,
    busy,
  }: {
    items: Finding[];
    selected: string;
    select: (id: string) => void;
    cards: boolean;
    changeCopies: (id: string, n: number) => Promise<void>;
    recheck: (id: string) => void;
    busy: boolean;
  } = $props();

  const narrow = new MediaQuery('max-width: 879px');
  const compact = new MediaQuery('max-width: 1023px');
  const clock = new Intl.DateTimeFormat(undefined, { hour: '2-digit', minute: '2-digit' });
  let current = $derived(
    items.find((item) => item.id === selected) ?? (cards ? items[0] : undefined),
  );
  let dialog = $state(false);

  function trigger(id: string) {
    return document.getElementById('finding-' + id);
  }

  function difficultyLabel(item: Finding) {
    if (!item.asset) return item.difficulty;
    return (
      item.asset +
      ' · ' +
      (item.copyTotal === 1 ? item.difficulty : item.copyTotal + ' difficulties')
    );
  }

  function inspectionLabel(item: Finding) {
    return `Inspect ${songTitle(item)} · ${item.artist} · ${difficultyLabel(item)} · ${item.source} · ${labels[item.kind]}`;
  }

  async function inspect(id: string) {
    const closing = !cards && id === selected;
    select(closing ? '' : id);
    if (cards && compact.current) {
      dialog = true;
      return;
    }
    await tick();
    const opener = trigger(id);
    if (cards) {
      document.getElementById('back-to-findings')?.focus({ preventScroll: true });
    } else {
      opener?.focus({ preventScroll: true });
      if (!closing) opener?.closest('tr')?.nextElementSibling?.scrollIntoView({ block: 'nearest' });
    }
  }

  function escape(event: KeyboardEvent) {
    if (event.key !== 'Escape' || event.defaultPrevented || !current || dialog) return;
    if (!(event.target instanceof Element && event.target.closest('[data-audit-results]'))) return;
    event.preventDefault();
    if (cards) trigger(current.id)?.focus();
    else inspect(current.id);
  }

  function reveal(node: Element) {
    node.scrollIntoView({ block: 'nearest' });
  }
</script>

<svelte:window onkeydown={escape} />

{#snippet heading(item: Finding, active: boolean)}
  <Layout kind="tight">
    <LabelValue tone={active ? 'accent' : 'normal'} truncate={cards} title={item.title}>
      <strong>{songTitle(item)}</strong>
    </LabelValue>
    <LabelValue
      size="small"
      tone="muted"
      truncate={cards}
      title={item.artist + ' · ' + difficultyLabel(item)}
    >
      {item.artist}{cards || narrow.current ? ' · ' + difficultyLabel(item) : ''}
    </LabelValue>
  </Layout>
{/snippet}

{#snippet cardList()}
  <Layout kind="scroll">
    {#each items as item (item.id)}
      {@const active = current?.id === item.id}
      <div {@attach active && reveal}>
        <MediaCard
          label={inspectionLabel(item)}
          id={'finding-' + item.id}
          selected={active}
          onclick={() => inspect(item.id)}
        >
          <Layout kind="summary">
            <Layout kind="pair">
              {@render heading(item, active)}
              <Layout kind="row">
                <LabelValue>{item.source}</LabelValue>
                <FindingBadge status={item.kind} />
                <Icon name="ChevronRight" size={14} />
              </Layout>
            </Layout>
          </Layout>
        </MediaCard>
      </div>
    {/each}
  </Layout>
{/snippet}

<div data-audit-results>
  {#if cards}
    {#if compact.current}
      {@render cardList()}
      {#if current}
        <Modal
          title="File evidence"
          description={songTitle(current) + ' · ' + difficultyLabel(current)}
          bind:open={dialog}
          returnFocus={() => trigger(current?.id ?? '')}
        >
          <Layout kind="inset">
            <Evidence
              item={current}
              {cards}
              {busy}
              {changeCopies}
              recheck={(id) => {
                dialog = false;
                recheck(id);
              }}
            />
          </Layout>
        </Modal>
      {/if}
    {:else}
      <Layout kind="inspector">
        {@render cardList()}
        {#if current}
          <Panel title="File evidence" icon="FileMusic">
            {#snippet action()}
              <Button
                id="back-to-findings"
                variant="ghost"
                size="sm"
                onclick={() => trigger(current?.id ?? '')?.focus()}
              >
                <Icon name="ArrowLeft" size={14} />Back to findings
              </Button>
            {/snippet}
            <Evidence item={current} {cards} {busy} {changeCopies} {recheck} />
          </Panel>
        {/if}
      </Layout>
    {/if}
  {:else}
    <Layout kind="frame">
      <Table.Root density="compact" aria-label="Beatmap findings">
        <Table.Header>
          <Table.Row>
            <Table.Head scope="col">Beatmap</Table.Head>
            {#if !narrow.current}
              <Table.Head scope="col">Difficulty</Table.Head>
              <Table.Head scope="col">Source</Table.Head>
            {/if}
            <Table.Head scope="col">Finding</Table.Head>
            {#if !narrow.current}
              <Table.Head scope="col">Checked</Table.Head>
              <Table.Head scope="col" aria-label="Details" />
            {/if}
          </Table.Row>
        </Table.Header>
        <Table.Body>
          {#each items as item (item.id)}
            {@const active = item.id === selected}
            <Table.Row
              data-state={active ? 'selected' : undefined}
              onclick={(event) => {
                if (!(event.target as Element).closest('button')) inspect(item.id);
              }}
            >
              <Table.Cell wrap>
                <Button
                  variant="row"
                  size="auto"
                  id={'finding-' + item.id}
                  aria-label={inspectionLabel(item)}
                  aria-expanded={active}
                  onclick={() => inspect(item.id)}
                  {@attach active && reveal}
                >
                  {#if narrow.current}<Icon
                      name={active ? 'ChevronUp' : 'ChevronDown'}
                      size={14}
                    />{/if}
                  {@render heading(item, active)}
                </Button>
              </Table.Cell>
              {#if !narrow.current}
                <Table.Cell wrap>{difficultyLabel(item)}</Table.Cell>
                <Table.Cell>
                  <LabelValue>{item.source}</LabelValue>
                </Table.Cell>
              {/if}
              <Table.Cell>
                <Layout kind="tight">
                  <FindingBadge status={item.kind} />
                  {#if narrow.current}<LabelValue size="tiny">{item.source}</LabelValue>{/if}
                </Layout>
              </Table.Cell>
              {#if !narrow.current}
                {@const observed =
                  item.copies.find((copy) => copy.id === item.id) ?? item.copies[0]}
                <Table.Cell numeric>
                  <LabelValue tone="muted">
                    {#if observed}
                      <time datetime={new Date(observed.checked).toISOString()}>
                        {clock.format(observed.checked)}
                      </time>
                    {:else}
                      Unknown
                    {/if}
                  </LabelValue>
                </Table.Cell>
                <Table.Cell>
                  <Icon name={active ? 'ChevronUp' : 'ChevronDown'} size={14} />
                </Table.Cell>
              {/if}
            </Table.Row>
            {#if active}
              <Table.Row data-state="detail">
                <Table.Cell colspan={narrow.current ? 2 : 6} wrap>
                  <Layout kind="inset">
                    <Evidence {item} {cards} {busy} {changeCopies} {recheck} />
                  </Layout>
                </Table.Cell>
              </Table.Row>
            {/if}
          {/each}
        </Table.Body>
      </Table.Root>
    </Layout>
  {/if}
</div>
