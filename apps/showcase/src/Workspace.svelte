<script lang="ts">
  import {
    Checkbox,
    Collection,
    BeatmapStats,
    ComparisonPanel,
    ComparisonRow,
    SplitCollection,
    MediaRow,
    MediaCard,
    MediaCover,
    Pager,
    Layout,
    LabelValue,
    Button,
    RangeField,
    RailGroup,
    RailItem,
    Panel,
    Note,
  } from '@osu-toolbox/ui';
  let page = $state(0);
  let selected = $state(1);
  let limit = $state<number | null>(null);
  let detail = $state(true);
  let checked = $state(false);
  let saved = $state(false);
</script>

{#snippet inspector()}
  <Layout kind="inset">
    <strong>Selection {selected}</strong>
    <Note>A separate action can appear here or in a card footer.</Note>
    <Button
      variant="outline"
      onclick={() => {
        detail = false;
      }}
    >
      Close panel
    </Button>
  </Layout>
{/snippet}
<Panel title="Media collections" icon="LayoutGrid">
  <Layout kind="grid">
    <RailGroup label="Navigation example">
      <RailItem
        current={detail}
        icon="Columns3"
        onclick={() => {
          detail = true;
        }}
      >
        With inspector
      </RailItem>
      <RailItem
        current={!detail}
        icon="LayoutGrid"
        onclick={() => {
          detail = false;
        }}
      >
        Cards only
      </RailItem>
    </RailGroup>
    <RangeField
      label="Maximum rating"
      min={1}
      max={5}
      step="1"
      value={limit}
      change={(v) => {
        limit = v;
        page = 0;
        selected = 1;
      }}
    />
  </Layout>
  <Collection label="Selection" detail={detail ? inspector : undefined}>
    {#each [1, 2, 3, 4, 5].filter((i) => i <= (limit ?? 5)).slice(page * 2, page * 2 + 2) as i (i)}
      <MediaCard
        label={'Select item ' + i}
        selected={selected === i}
        onclick={() => {
          selected = i;
          detail = true;
        }}
      >
        <MediaCover
          heading={'Item ' + i}
          byline="Cover fallback"
          rating={String(i)}
          tag="Example"
        />
        {#snippet footer()}<LabelValue tone="muted" size="small">Preview {i}</LabelValue><Button
            variant="media"
            size="auto"
            onclick={() => {
              selected = i;
              detail = true;
            }}
          >
            Inspect
          </Button>{/snippet}
      </MediaCard>
    {/each}
    {#snippet pagination()}<Pager
        {page}
        size={2}
        total={limit ?? 5}
        change={async (p) => {
          page = p;
          selected = p * 2 + 1;
        }}
      />{/snippet}
  </Collection>
</Panel>

<Panel title="Paired results">
  <ComparisonPanel label="Two plays">
    <ComparisonRow
      heading="Afterglow"
      byline="Kinu · Beyond"
      left={{
        name: 'Nori',
        label: 'Player 1',
        lead: '+18.1 pp',
        metrics: [
          { label: 'PP', value: '308.4' },
          { label: 'Accuracy', value: '98.61%' },
        ],
      }}
      right={{
        name: 'Rin',
        label: 'Player 2',
        metrics: [
          { label: 'PP', value: '290.3' },
          { label: 'Accuracy', value: '97.90%' },
        ],
      }}
    />
  </ComparisonPanel>
</Panel>

<Panel title="Suggested and saved">
  <SplitCollection label="Suggestions" sideLabel="Saved items" compact>
    {#snippet heading()}<strong>Suggestions</strong>{/snippet}
    <MediaRow
      heading="Sea of Glass"
      byline="Mori & Lua · Tidal Shift"
      tag="DT"
      compact
      selected={checked}
    >
      {#snippet leading()}<Checkbox label="#1" bind:checked />{/snippet}
      {#snippet actions()}<Button
          size="sm"
          variant="secondary"
          disabled={saved}
          onclick={() => {
            saved = true;
          }}
        >
          {saved ? 'Saved' : 'Save'}
        </Button>{/snippet}
    </MediaRow>
    {#snippet sideHeading()}<strong>Saved items</strong>{/snippet}
    {#snippet side()}
      {#if saved}
        <MediaRow heading="Sea of Glass" byline="Tidal Shift">
          {#snippet actions()}<Button
              size="sm"
              variant="outline"
              onclick={() => {
                saved = false;
              }}
            >
              Remove
            </Button>{/snippet}
        </MediaRow>
      {:else}<Note>Save a suggestion to keep it here.</Note>{/if}
    {/snippet}
  </SplitCollection>
</Panel>
<Panel title="Difficulty details" icon="Layers">
  <BeatmapStats
    revision="example"
    load={async () => ({
      mode: 0,
      cs: 4,
      ar: 9.3,
      hp: 6,
      od: 8,
      bpmMin: 142,
      bpmMax: 180,
      stars: 5.42,
      ssPp: 244.7,
    })}
  />
</Panel>
