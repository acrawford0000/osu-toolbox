<script lang="ts">
  import {
    Button,
    Modal,
    AudioPlayer,
    Checkbox,
    HistoryChart,
    Identity,
    Layout,
    PageHeader,
    Select,
  } from '@osu-toolbox/ui';
  let open = $state(false);
  const dates = [0, 1, 2, 3, 4, 5, 6, 7, 8].map((day) => Date.UTC(2026, 0, day + 1));
  let selected = $state('count');
  let lines = $state.raw(
    ['North', 'South'].map((label, i) => ({
      label,
      detail: 'Example',
      key: i,
      visible: true,
      points: dates.map((timestamp, n) => ({
        timestamp: timestamp + i * 8 * 3600000,
        value: Math.round(n * 1.5 + i * 5 + Math.sin(n + i) * 3),
      })),
    })),
  );
  function toggle(key: number) {
    lines = lines.map((l) => (l.key === key ? { ...l, visible: !l.visible } : l));
  }
</script>

<PageHeader title="History" description="Compare independent observations at a shared cursor." />
<HistoryChart
  {lines}
  onToggle={toggle}
  decimals={0}
  suffix=""
  inverted={selected === 'rank'}
  metric={selected === 'rank' ? 'Rank' : 'Count'}
  title="Recorded values"
  description="Drag to compare dates"
>
  {#snippet toolbar()}<Select
      compact
      label="Metric"
      bind:value={selected}
      groups={[
        { label: 'Activity', options: [{ value: 'count', label: 'Count' }] },
        { label: 'Position', options: [{ value: 'rank', label: 'Rank' }] },
      ]}
    />{/snippet}
</HistoryChart>
<Checkbox
  label="Include recent observations"
  description="Example checkbox with a supporting description."
/>
<Layout kind="grid">
  <Layout kind="frame"><Identity name="North" description="Image fallback" /></Layout>
</Layout>

<Layout kind="grid">
  <AudioPlayer />
  <Button variant="outline" onclick={() => (open = true)}>Show recorded values</Button>
</Layout>
<Modal
  bind:open
  title="Recorded values"
  description="A detail view can open without changing the results layout."
>
  <Identity name="North" description="Example observation" />
</Modal>
