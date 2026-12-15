<script lang="ts">
  import {
    Collection,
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
