<script lang="ts">
  import { Button, Icon, Note, Layout, LabelValue as Text } from '@osu-toolbox/ui';
  import type { Snippet } from 'svelte';
  import { nearby, stamp } from './review';
  import type { EventData } from './panels.svelte';
  let {
    data,
    selected,
    time,
    seek,
    select,
    loop,
    children,
  }: {
    data: EventData;
    selected: number;
    time: number;
    seek: (n: number) => void;
    select: (n: number) => void;
    loop: (n: number) => void;
    children: Snippet;
  } = $props();
  let filter = $state<'all' | 'misses' | 'breaks' | 'hits'>('all');

  const issues = $derived(data.markers.map((event, index) => ({ ...event, index })));
  const hits = $derived(
    data.hits
      .filter((event) => !event.miss && event.error !== null)
      .map((event, index) => ({
        time: event.time,
        kind: 'hit' as const,
        name: event.label,
        detail: Math.round(event.error!) + ' ms',
        index,
      })),
  );
  const findings = $derived<Array<(typeof issues)[number] | (typeof hits)[number]>>(
    filter === 'all'
      ? issues
      : filter === 'hits'
        ? hits
        : issues.filter((event) =>
            filter === 'misses' ? event.kind === 'miss' : event.kind === 'break',
          ),
  );
  const active = $derived(
    (filter === 'hits' ? undefined : findings.find((event) => event.index === selected)) ??
      findings[Math.min(nearby(findings, time - 0.001), findings.length - 1)],
  );
  function jump(row: (typeof findings)[number]) {
    if (row.kind === 'hit') seek(row.time);
    else select(row.index);
  }
  const filters = [
    { id: 'all', label: 'All' },
    { id: 'misses', label: 'Misses' },
    { id: 'breaks', label: 'Breaks' },
    { id: 'hits', label: 'Hits' },
  ] as const;
  let first = $derived(Math.max(0, Math.min(findings.length - 8, nearby(findings, time) - 3)));
</script>

{#if data.auto}
  <Note>
    Auto preview · Select a map object to seek to it. Generated inputs are excluded from score
    history.
  </Note>
  {@render children()}
  <strong>Map objects</strong>
  {@const objects = data.objects}
  {@const start = Math.max(0, Math.min(objects.length - 8, nearby(objects, time) - 3))}
  {#each objects.slice(start, start + 8) as object, i (start + i)}
    <Button variant="row" onclick={() => seek(object.time)}>
      {stamp(object.time)} · {object.kind}
    </Button>
  {/each}
{:else}
  {#if active}
    <Layout kind="tight">
      <Layout kind="between">
        <Text size="headline" tone={active.kind === 'miss' ? 'negative' : undefined}>
          {active.name}{active.kind === 'miss' ? ' of ' + data.estimated : ''}
        </Text><strong>{stamp(active.time)}</strong>
      </Layout>
      <Note>
        Estimated · {Math.round(Math.abs(active.time - time)) +
          (active.time >= time ? ' ms ahead' : ' ms ago')}{active.detail
          ? ' · ' + active.detail
          : ''}
      </Note>
      <Layout kind="row">
        <Button size="sm" variant="secondary" onclick={() => active && jump(active)}>
          <Icon name="Crosshair" />Jump to event
        </Button>
        <Button size="sm" variant="ghost" onclick={() => active && loop(active.time)}>
          <Icon name="Repeat2" />Loop section
        </Button>
      </Layout>
    </Layout>
  {:else}
    <Note>
      {data.available
        ? 'No estimated ' +
          (filter === 'all' ? 'misses or breaks' : filter) +
          ' on supported objects.'
        : 'Event estimates unavailable for this map or mod combination.'} Recorded misses · {data.misses}
    </Note>
  {/if}
  {@render children()}
  <Layout kind="between">
    <strong>Events</strong><Layout kind="group">
      {#each filters as option (option.id)}
        <Button
          size="sm"
          variant={filter === option.id ? 'secondary' : 'ghost'}
          aria-pressed={filter === option.id}
          onclick={() => (filter = option.id)}
        >
          {option.label}
        </Button>
      {/each}
    </Layout>
  </Layout>
  <div>
    {#each findings.slice(first, first + 8) as row (row.kind + row.index)}
      <Button variant="row" aria-pressed={row === active} onclick={() => jump(row)}>
        <Icon name={row.kind === 'miss' ? 'X' : row.kind === 'break' ? 'TriangleAlert' : 'Check'} />
        {row.name}{row.kind === 'hit' ? ' · ' + row.detail : ''} · {stamp(row.time)}
      </Button>
    {/each}
  </div>
  <Note>
    Estimates use recorded inputs and map objects. Slider and hold breaks are separate from misses.
    Recorded misses · {data.misses}{data.available && data.estimated !== data.misses
      ? ' · Estimated misses located · ' + data.estimated
      : ''}{data.ur != null ? ' · Full replay UR ' + data.ur.toFixed(1) : ''}
  </Note>
{/if}
