<script lang="ts">
  let sourceEditor = $state<HTMLTextAreaElement>();
  let text = $state('[General]');
  let fraction = $state(0.5);
  import {
    Scoreboard,
    ContextAction,
    PreviewFrame,
    TextEditor,
    FileButton,
    AssetTile,
    EventTimeline,
  } from '@osu-toolbox/ui';
  let selectedEvent = $state(1);
  import {
    Button,
    Modal,
    AudioPlayer,
    Checkbox,
    ConnectionGraph,
    Field,
    AtlasWorkspace,
    PointAtlas,
    type AtlasData,
    HistoryChart,
    Identity,
    Layout,
    PageHeader,
    Panel,
    Select,
  } from '@osu-toolbox/ui';
  let open = $state(false);
  let player = $state('North');
  const groups = [
    { id: 'north', label: 'North', value: 25, detail: 'North observations' },
    { id: 'south', label: 'South', value: 17, detail: 'South observations' },
    { id: 'east', label: 'East', value: 12, detail: 'East observations' },
    { id: 'west', label: 'West', value: 9, detail: 'West observations' },
  ];
  let center = $state.raw(groups[0]!);
  const points: AtlasData = {
    width: 420,
    height: 260,
    x: Float32Array.of(114, 250, 310, 187),
    y: Float32Array.of(100, 146, 106, 174),
    group: Uint16Array.of(0, 1, 1, 0),
    tone: Uint8Array.of(1, 4, 4, 1),
    regions: [
      { mode: 'Sample', label: 'West', count: 2, x: 140, y: 120, width: 140, height: 138 },
      { mode: 'Sample', label: 'East', count: 2, x: 280, y: 120, width: 150, height: 135 },
    ],
    districts: [
      { path: 'M55 110L164 57L210 120L211 200L120 214Z', tone: 1, region: 0 },
      { path: 'M210 120L164 57L280 36L360 128L271 199L211 200Z', tone: 4, region: 1 },
    ],
    landmarks: groups.map((g, index) => ({ index, label: g.label })),
  };
  const matches = Uint32Array.of(0, 1, 2, 3);
  let observation = $state(0);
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

{#snippet events()}
  <EventTimeline
    duration={180000}
    current={selectedEvent}
    select={(id) => (selectedEvent = id)}
    items={[
      { id: 0, time: 48749, label: 'Intro', urgent: false },
      { id: 1, time: 84375, label: 'Timing', urgent: true },
      { id: 2, time: 126012, label: 'Outro', urgent: false },
    ]}
  />
{/snippet}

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
<Layout kind="frame">
  <Panel joined compact title="History filters">
    <Checkbox
      label="Include recent observations"
      description="Example checkbox with a supporting description."
    />
  </Panel>
  <Panel joined compact title="Selected player">
    <Layout kind="stackable-field-action">
      <Field label="Player name" bind:value={player} />
      <Button variant="outline" onclick={() => (player = 'North')}>Reset player</Button>
    </Layout>
    <Identity name={player} description="Image fallback" />
  </Panel>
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
  <Layout kind="inset">
    <Identity name={groups[observation]!.label} description="Example observation" />
  </Layout>
</Modal>
{@render events()}
<ConnectionGraph
  label="Related observations"
  {center}
  neighbors={groups.filter((g) => g !== center)}
  select={(id) => (center = groups.find((g) => g.id === id)!)}
/>
<AtlasWorkspace>
  <PointAtlas
    label="Observations"
    data={points}
    {matches}
    selected={observation}
    caption={groups[observation]!.label}
    onselect={(index) => (observation = index)}
    onopen={() => (open = true)}
  />
  <Button variant="outline" onclick={() => (open = true)}>Open {groups[observation]!.label}</Button>
</AtlasWorkspace>

<Layout kind="grid">
  <Layout>
    <ContextAction label="Edit label" action={() => (text = 'New label')}>
      <Button variant="outline">Right-click to edit</Button>
    </ContextAction>
    <AssetTile
      label="Sample"
      detail="HUD"
      kind="hud"
      onclick={() => {
        text = 'HUD';
        sourceEditor?.focus();
      }}
    />
    <PreviewFrame
      label="Split preview"
      bind:split={fraction}
      points={[{ id: 'sample', name: 'Sample', x: 0.3, y: 0.5, selected: false, movable: false }]}
      actions={() => (open = true)}
    />
  </Layout>
  <Layout kind="stack">
    <FileButton
      label="Open local text"
      accept=".txt,.ini"
      select={async (file) => {
        text = await file.slice(0, 65536).text();
      }}
    />
    <TextEditor label="Source text" bind:value={text} bind:ref={sourceEditor} />
  </Layout>
</Layout>

<Scoreboard
  board={{
    teams: [
      { id: 0, name: 'North', points: 1, total: '520,400' },
      { id: 1, name: 'South', points: 0, total: '418,900' },
    ],
    phase: 'Live',
    next: 'Map 2',
    best: '3',
    target: 2,
    detail: 'Map 1 · North won',
    layout: 'Horizontal',
  }}
/>
