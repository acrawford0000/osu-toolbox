<script lang="ts">
  import { Button, Layout, Field, Select, Note } from '@osu-toolbox/ui';
  import { groups, choices, type Studio, type MapCard } from './studio';
  import { difficulty, slots } from './pool';
  let {
    studio,
    compact = false,
    onadd,
  }: { studio: Pick<Studio, 'pool'>; compact?: boolean; onadd: (id: string) => void } = $props();
  let group = $state('NM');
  let title = $state('');
  let stats = $state('');
  let input = $state('');
  const linked = $derived(difficulty(input));
  const allowed = $derived(
    (input.trim() ? !!linked : !compact && !!title.trim()) && studio.pool.length < 32,
  );
  function add() {
    if (!allowed) return;
    const id = crypto.randomUUID();
    const entry: MapCard = {
      id,
      group,
      ...linked,
      title: title.trim().slice(0, 128) || 'Beatmap #' + linked?.beatmapId,
      stats: stats.slice(0, 120),
      state: 'Available',
    };
    entry.slot = slots([...studio.pool, entry]).at(-1)?.slot;
    studio.pool = [...studio.pool, entry].sort(
      (a, b) => groups.indexOf(a.group) - groups.indexOf(b.group),
    );
    input = title = stats = '';
    onadd(id);
  }
</script>

<Layout kind="duo">
  <Select label="Group" options={choices(groups)} bind:value={group} />
  <Field
    label="Beatmap ID or link"
    bind:value={input}
    error={input.trim() && !linked ? 'Choose one difficulty ID or link.' : undefined}
  />
</Layout>
{#if !compact}
  <Field label="Map and difficulty" bind:value={title} />
  <Field label="Mapper or details" bind:value={stats} />
{/if}
<Layout kind="row">
  <Button variant="secondary" onclick={add} disabled={!allowed}>
    Add map · {studio.pool.length}/32
  </Button>
  <Note>{compact ? 'No installation required.' : 'Enter a difficulty ID or a manual title.'}</Note>
</Layout>
