<script lang="ts">
  import { tick } from 'svelte';
  import {
    Badge,
    songTitle,
    Button,
    Layout,
    Panel,
    Table,
    Pager,
    Note,
    Select,
    LabelValue,
  } from '@osu-toolbox/ui';
  import { scoreMods } from '@osu-toolbox/score-queries';
  import { revision, type Report, type Skill } from './analysis';
  let {
    report,
    selected = $bindable(),
    page = $bindable(),
    list = $bindable(),
    compare = $bindable(),
    filter = $bindable(),
  }: {
    report: Report;
    selected: string;
    page: number;
    list: number;
    compare: boolean;
    filter: string;
  } = $props();
  const pct = (n: number | null) => (n === null ? '—' : n.toFixed(2) + '%');
  const signed = (n: number | null) => (n === null ? '—' : (n > 0 ? '+' : '') + n.toFixed(2));
  const filtered = $derived(report.skills.filter((s) => !filter || s.finding === filter));
  const skill = $derived(filtered.find((s) => s.key === selected) ?? filtered[0]);
  const start = $derived(Math.min(list, Math.max(0, Math.floor((filtered.length - 1) / 6))));
  const detail = $derived(
    Math.min(page, Math.max(0, Math.floor(((skill?.rows.length ?? 0) - 1) / 5))),
  );
  let toggle = $state<HTMLButtonElement | null>(null);
  async function switchView(next: boolean) {
    compare = next;
    await tick();
    toggle?.focus();
  }
  function choose(key: string) {
    selected = key;
    page = 0;
    if (compare) void switchView(false);
  }
</script>

{#snippet badge(s: Skill)}
  <Badge
    variant={s.finding === 'Strength'
      ? 'success'
      : s.finding === 'Practice'
        ? 'warning'
        : 'secondary'}
  >
    {s.finding}
  </Badge>
{/snippet}
{#snippet filterMenu()}
  <Select
    label="Findings"
    compact
    options={['', 'Strength', 'Practice', 'Mixed', 'Limited', 'Untagged'].map((value) => ({
      value,
      label: value || 'All findings',
    }))}
    bind:value={
      () => filter,
      (v) => {
        filter = v;
        list = page = 0;
        selected = '';
      }
    }
  />
{/snippet}
{#snippet pages()}
  {#if filtered.length > 6}<Pager
      page={start}
      size={6}
      total={filtered.length}
      noun="skills"
      change={async (i) => {
        list = i;
        choose(filtered[i * 6]!.key);
      }}
    />{/if}
{/snippet}
{#if compare}
  <Panel title="Compare skills" compact>
    {#snippet action()}<Layout kind="row">
        {@render filterMenu()}<Button
          bind:ref={toggle}
          variant="outline"
          onclick={() => switchView(false)}
        >
          Skill details
        </Button>
      </Layout>{/snippet}
    <Table.Root aria-label="Compare skills">
      <Table.Header>
        <Table.Row>
          {#each ['Skill', 'Finding', 'Plays / maps', 'Median accuracy', 'Misses / 1k', 'Accuracy gap (points)', 'Matched maps'] as heading (heading)}<Table.Head>
              {heading}
            </Table.Head>{/each}
        </Table.Row>
      </Table.Header><Table.Body>
        {#each filtered as s (s.key)}
          <Table.Row>
            <Table.Cell wrap>
              <Button
                variant="link"
                onclick={() => {
                  list = Math.floor(filtered.indexOf(s) / 6);
                  choose(s.key);
                }}
              >
                {s.label}
              </Button>
            </Table.Cell><Table.Cell>{@render badge(s)}</Table.Cell><Table.Cell numeric>
              {s.rows.length} / {s.maps}
            </Table.Cell><Table.Cell numeric>{pct(s.accuracy)}</Table.Cell><Table.Cell numeric>
              {s.missRate?.toFixed(1) ?? '—'}
            </Table.Cell><Table.Cell numeric>{signed(s.delta)}</Table.Cell><Table.Cell numeric>
              {s.matched}
            </Table.Cell>
          </Table.Row>
        {/each}
      </Table.Body>
    </Table.Root>
    {#if !filtered.length}<Note live>No matching skills. Choose All findings.</Note>{/if}
  </Panel>
{:else}
  <Layout kind="mixer">
    <Panel title="Skills" compact>
      {#snippet action()}{@render filterMenu()}{/snippet}
      <Note>Plays / maps · Tags can overlap</Note>
      {#each filtered.slice(start * 6, start * 6 + 6) as s (s.key)}
        <Layout kind="list-row">
          <Button variant="inline" aria-pressed={s === skill} onclick={() => choose(s.key)}>
            {s.label} · {s.rows.length} / {s.maps}
          </Button>{@render badge(s)}
        </Layout>
      {:else}<Note live>No matching skills. Choose All findings.</Note>{/each}
      {@render pages()}
      <Button bind:ref={toggle} variant="outline" onclick={() => switchView(true)}>
        Compare skills
      </Button>
    </Panel>
    {#if skill}
      <Panel title={skill.label} compact>
        {#snippet action()}{@render badge(skill)}{/snippet}
        <Layout kind="between">
          <Layout kind="tight">
            <LabelValue tone="muted" size="small">Median accuracy</LabelValue><LabelValue
              size="large"
            >
              {pct(skill.accuracy)}
            </LabelValue>
          </Layout>
          <Layout kind="tight">
            <LabelValue tone="muted" size="small">Misses / 1k</LabelValue><LabelValue size="large">
              {skill.missRate?.toFixed(1) ?? '—'}
            </LabelValue>
          </Layout>
          <Layout kind="tight">
            <LabelValue tone="muted" size="small">
              vs your similar maps (points)
            </LabelValue><LabelValue size="large">
              {signed(skill.delta)}
            </LabelValue>
          </Layout>
        </Layout>
        <Note live>
          {skill.rows.length}
          {skill.rows.length === 1 ? 'play' : 'plays'} on {skill.maps} exact {skill.maps === 1
            ? 'map'
            : 'maps'} · {skill.key === 'unknown'
            ? 'No revision tags'
            : skill.community + ' community · ' + (skill.maps - skill.community) + ' estimated'} · {skill.matched}
          matched maps · {skill.confidence} confidence
        </Note>
        {#if skill.finding === 'Practice'}<Note>
            Try a lower difficulty with this pattern, then revisit the plays below at the same rate.
          </Note>
        {:else if skill.finding === 'Strength'}<Note>
            Accuracy tends to hold up here. Try a slightly harder map with this pattern.
          </Note>
        {:else if skill.finding === 'Limited'}<Note>
            Need five matched maps. Try All history or analyze missing tags.
          </Note>{/if}
        <Table.Root aria-label="Supporting plays">
          <Table.Header>
            <Table.Row>
              {#each ['Beatmap', 'Played', 'Mods', 'Accuracy', 'Misses', 'PP'] as heading (heading)}<Table.Head>
                  {heading}
                </Table.Head>{/each}
            </Table.Row>
          </Table.Header>
          <Table.Body>
            {#each skill.rows.slice(detail * 5, detail * 5 + 5) as row (row.id)}
              <Table.Row>
                <Table.Cell wrap>
                  {songTitle(row) || 'Unknown map'} [{row.difficulty || 'Unknown'}]<Note>
                    {row.stars?.toFixed(2) ?? '—'}★ · {report.labels.get(revision(row))?.source ??
                      'untagged'}
                  </Note>
                </Table.Cell>
                <Table.Cell>
                  {row.date.slice(0, 10)}<Note>{row.sources?.join(' + ') || row.source}</Note>
                </Table.Cell>
                <Table.Cell wrap>{scoreMods(row)}</Table.Cell><Table.Cell numeric>
                  {pct(row.accuracy)}
                </Table.Cell><Table.Cell numeric>{row.misses}</Table.Cell><Table.Cell numeric>
                  {row.pp?.toFixed(1) ?? '—'}
                </Table.Cell>
              </Table.Row>
            {/each}
          </Table.Body>
        </Table.Root>
        {#if skill.rows.length > 5}<Pager
            page={detail}
            size={5}
            total={skill.rows.length}
            noun="plays"
            change={async (i) => {
              page = i;
            }}
          />{/if}
      </Panel>
    {/if}
  </Layout>
{/if}
<Note>
  Accuracy gaps compare your maps in the same 0.5★ band with matching mods and scoring style. Each
  revision gets one vote. Medians use available results. A finding needs five maps, six maps per
  band, a 0.5 point gap and 65% agreement. Estimates and map choice can skew results. Completion is
  unknown.
</Note>
