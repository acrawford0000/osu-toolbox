<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import MediaCover from './MediaCover.svelte';
  import { Button } from './ui/button';
  import { Badge } from './ui/badge';
  import * as Table from './ui/table';

  type Side = {
    name: string;
    label?: string;
    lead?: string;
    metrics?: ReadonlyArray<{ label: string; value: string; detail?: string }>;
    empty?: string;
    actionPrefix?: string;
    onclick?: () => void;
  };

  let {
    label,
    heading,
    byline,
    src,
    meta,
    tag,
    tagTitle,
    left,
    right,
    list = false,
  }: {
    label?: string;
    heading: string;
    byline: string;
    src?: string;
    meta?: Snippet;
    tag?: string;
    tagTitle?: string;
    left: Side;
    right: Side;
    list?: boolean;
  } = $props();
</script>

{#snippet subject()}
  <div class="grid min-w-0 grid-cols-1 gap-1">
    <strong
      class={[
        'truncate leading-tight font-semibold tracking-tight',
        list ? 'text-sm' : 'text-[17px]',
      ]}
      title={heading}
    >
      {heading}
    </strong>
    <span class="truncate text-xs text-muted-foreground" title={byline}>{byline}</span>
    {#if meta || tag}
      <div class="flex min-w-0 items-center gap-1.5">
        {#if meta}<div class="flex shrink-0 items-center gap-1">{@render meta()}</div>{/if}
        {#if tag}
          <Badge
            variant="secondary"
            title={tagTitle ?? tag}
            class="min-w-0 shrink rounded-md px-1.5 py-0 text-[11px] leading-4.5"
          >
            <span class="truncate">{tag}</span>
          </Badge>
        {/if}
      </div>
    {/if}
  </div>
{/snippet}

{#snippet badge(lead: string)}
  <Badge
    variant="success"
    class="rounded-md px-1.5 py-0 text-xs leading-4.5 font-semibold tabular-nums"
  >
    {lead}
  </Badge>
{/snippet}

{#snippet values(side: Side, first: boolean)}
  <span
    class={list
      ? 'sr-only'
      : 'flex min-w-0 items-center gap-x-1.5 text-sm leading-5 @max-[15rem]/side:flex-wrap'}
  >
    <span class={first ? 'text-primary' : 'text-muted-foreground'}>
      <Icon name="UserRound" size={14} />
    </span>
    <strong class="min-w-0 truncate font-semibold" title={side.name}>{side.name}</strong>
    {#if !list && side.lead}{@render badge(side.lead)}{/if}
    {#if side.label}
      <span
        class="ml-auto shrink-0 text-[11px] font-normal text-muted-foreground tabular-nums @max-[15rem]/side:basis-full @max-[15rem]/side:text-right"
      >
        {side.label}
      </span>
    {/if}
  </span>
  {#if side.metrics?.length}
    <span
      class={[
        'grid min-w-0 grid-cols-2 gap-x-1.5 gap-y-2 tabular-nums',
        side.metrics.length === 4 &&
          (list
            ? '@[20rem]/side:grid-cols-[1.6fr_1fr_0.8fr_1.25fr]'
            : '@[20rem]/side:grid-cols-[1fr_1.1fr_0.8fr_1.35fr]'),
      ]}
    >
      {#each side.metrics as metric, i (metric.label)}
        <span
          class={[
            'flex min-w-0 flex-col gap-0.5',
            list && i === 0 && '@max-[20rem]/side:min-h-14.5',
            i % 2 === 1 && 'items-end text-right',
            i > 0 && '@[20rem]/side:items-end @[20rem]/side:text-right',
          ]}
        >
          <span
            class="max-w-full truncate text-[11px] leading-4 font-normal text-muted-foreground"
            title={list && i === 0 ? side.name : undefined}
          >
            {list && i === 0 ? side.name + ' · ' + metric.label : metric.label}
          </span>
          <span
            class={[
              'leading-5 font-semibold tracking-tight wrap-anywhere',
              list ? 'text-[13px]' : i === 0 ? 'text-[17px]' : 'text-[15px]',
            ]}
          >
            {metric.value}{#if metric.detail}<span
                class={['pl-1 font-medium text-muted-foreground', list ? 'text-xs' : 'text-sm']}
              >
                {metric.detail}
              </span>{/if}
            {#if list && i === 0 && side.lead}{@render badge(side.lead)}{/if}
          </span>
        </span>
      {/each}
    </span>
  {:else}
    <span class="text-sm font-normal text-muted-foreground">{side.empty ?? 'No data'}</span>
  {/if}
{/snippet}

{#snippet panel(side: Side, first: boolean)}
  <div class={['@container/side relative min-w-0', list && 'min-w-36 @[54rem]/panel:min-w-80']}>
    {#if side.onclick}
      <Button
        variant="ghost"
        aria-haspopup="dialog"
        onclick={side.onclick}
        class={[
          'grid size-full min-w-0 grid-cols-1 content-center items-stretch justify-start whitespace-normal text-left hover:border-primary/70 hover:bg-accent focus-visible:-outline-offset-2',
          list ? 'px-0.5 py-1 @[20rem]/side:px-2' : 'rounded-lg border-border bg-field px-3 py-2.5',
        ]}
      >
        {#if side.actionPrefix}<span class="sr-only">{side.actionPrefix}</span>{/if}
        <span class="grid min-w-0 grid-cols-1 gap-1.5">
          {@render values(side, first)}
        </span>
      </Button>
    {:else}
      <div
        class={[
          'grid h-full grid-cols-1 content-center gap-1.5',
          list ? 'px-2 py-1' : 'rounded-lg border bg-field/50 px-3 py-2.5',
          !side.metrics?.length && 'border-dashed',
        ]}
      >
        {@render values(side, first)}
      </div>
    {/if}
  </div>
{/snippet}

{#if list}
  <Table.Row>
    <Table.Cell class="w-1/4 min-w-26 max-w-28 @[54rem]/panel:max-w-72">
      {@render subject()}
    </Table.Cell>
    <Table.Cell>{@render panel(left, true)}</Table.Cell>
    <Table.Cell>{@render panel(right, false)}</Table.Cell>
  </Table.Row>
{:else}
  <article
    aria-label={label ?? heading}
    class="@container/row min-w-0 rounded-xl border bg-card p-2.5 text-card-foreground"
  >
    <div
      class="grid min-w-0 grid-cols-1 gap-2.5 @[25rem]/row:grid-cols-2 @[55rem]/row:grid-cols-[minmax(15rem,22%)_repeat(2,minmax(0,1fr))]"
    >
      <div class="flex min-w-0 items-center gap-3 @[25rem]/row:col-span-2 @[55rem]/row:col-span-1">
        <div
          class="h-14 w-16 shrink-0 overflow-hidden rounded-lg @[55rem]/row:h-19.5 @[55rem]/row:w-23"
        >
          <MediaCover size="tile" {src} {heading} {byline} />
        </div>
        {@render subject()}
      </div>
      {@render panel(left, true)}
      {@render panel(right, false)}
    </div>
  </article>
{/if}
