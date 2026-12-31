<script lang="ts">
  import {
    Badge,
    Button,
    Dialog,
    Field,
    LibrarySearch,
    FilterPanel,
    PlayedFilters,
    ClientSelect,
    ToggleFilter,
    ComparisonFields,
    CollectionPicker,
    CopyAction,
    SearchField,
    SearchPicker,
    Icon,
    Layout,
    Note,
    PageHeader,
    Panel,
    StateView,
    Table,
  } from '@osu-toolbox/ui';

  import { numericInput, recordingFields, modOptions } from '@osu-toolbox/score-queries';
  let collectionClient = $state('');
  let skinQuery = $state('');
  let skinClient = $state('');
  let comparison = $state('stars>5');
  let recordingQuery = $state('ar>10');

  const buttons = [
    ['default', 'Primary'],
    ['secondary', 'Secondary'],
    ['outline', 'Outline'],
    ['ghost', 'Ghost'],
    ['destructive', 'Delete'],
  ] as const;
  const rows = [
    ['Button', 'Actions', 'Choose a variant for the action’s priority.'],
    ['Badge', 'Status', 'Pair a short label with a semantic color.'],
    ['Field', 'Forms', 'Include a visible label and a specific error.'],
    ['Dialog', 'Feedback', 'Return focus to the trigger after closing.'],
    ['Table', 'Data', 'Keep column headings visible and descriptive.'],
  ] as const;
  let feedback = $state('Select a button to try it.');
  let query = $state('');
  let choice = $state('Button');
  let search: HTMLInputElement | null = $state(null);
  let name = $state('');
  let filtered = $derived(
    rows.filter((row) => row.join(' ').toLowerCase().includes(query.trim().toLowerCase())),
  );
  let invalid = $derived(name.length > 16);
</script>

<PageHeader title="Components" description="Shared controls for Toolbox and standalone programs.">
  {#snippet actions()}
    <Dialog
      trigger="Preview dialog"
      icon="Eye"
      title="Reset examples?"
      description="Clear the sample fields and restore the button preview."
      confirm="Reset examples"
      onconfirm={() => {
        name = '';
        query = '';
        feedback = 'Examples reset.';
      }}
    />
  {/snippet}
</PageHeader>

<Layout kind="grid">
  <Panel title="Buttons" icon="MousePointer2">
    <Layout kind="row">
      {#each buttons as [variant, label] (variant)}
        <Button {variant} onclick={() => (feedback = label + ' selected.')}>
          {#if variant === 'destructive'}<Icon name="Trash2" />{/if}{label}
        </Button>
      {/each}
    </Layout>
    <Layout kind="row">
      <Button size="sm" variant="secondary" onclick={() => (feedback = 'Small selected.')}>
        Small
      </Button>
      <Button variant="secondary" onclick={() => (feedback = 'Default selected.')}>Default</Button>
      <Button size="lg" variant="secondary" onclick={() => (feedback = 'Large selected.')}>
        Large
      </Button>
      <Button disabled>Disabled</Button>
    </Layout>
    <Note live>{feedback}</Note>
  </Panel>
  <Panel title="Badges" icon="CircleDashed">
    <Layout kind="row">
      <Badge>Featured</Badge>
      <Badge variant="secondary">Draft</Badge>
      <Badge variant="outline">Optional</Badge>
    </Layout>
    <Layout kind="row">
      <Badge variant="success"><Icon name="CircleCheck" size={14} />Ready</Badge>
      <Badge variant="info"><Icon name="Info" size={14} />Details</Badge><Badge variant="warning">
        <Icon name="CircleAlert" size={14} />Pending
      </Badge><Badge variant="destructive"><Icon name="CircleAlert" size={14} />Failed</Badge>
    </Layout>
    <Note>Use both text and color to describe a status.</Note>
  </Panel>
</Layout>

<Panel title="Text fields" icon="TextCursorInput">
  <Layout kind="grid">
    <Field
      label="Display name"
      placeholder="Up to 16 characters"
      bind:value={name}
      error={invalid ? 'Use 16 characters or fewer.' : undefined}
    />
    <Field label="Package" value="@osu-toolbox/ui" disabled />
  </Layout>
</Panel>
<Panel title="Component index" icon="Table2">
  <SearchField
    label="Filter components"
    bind:ref={search}
    placeholder="Search by name, role or guidance"
    bind:value={query}
  />
  {#if filtered.length}
    <Table.Root aria-label="Shared controls">
      <Table.Header>
        <Table.Row>
          <Table.Head scope="col">Component</Table.Head><Table.Head scope="col">
            Role
          </Table.Head><Table.Head scope="col">Usage</Table.Head>
        </Table.Row>
      </Table.Header>
      <Table.Body>
        {#each filtered as [component, role, guidance] (component)}
          <Table.Row>
            <Table.Cell>{component}</Table.Cell><Table.Cell>
              <Badge variant="secondary">{role}</Badge>
            </Table.Cell><Table.Cell>{guidance}</Table.Cell>
          </Table.Row>
        {/each}
      </Table.Body>
    </Table.Root>
  {:else}
    <StateView title="No matching controls" description="Try a different name or role.">
      {#snippet action()}<Button
          variant="outline"
          onclick={() => {
            query = '';
            search?.focus();
          }}
        >
          Clear filter
        </Button>{/snippet}
    </StateView>
  {/if}
</Panel>

<Panel title="Played difficulty" icon="SlidersHorizontal">
  <FilterPanel>
    {#snippet toolbar(toggle)}
      <Layout kind="field-action">
        <SearchField label="Search recordings" bind:value={recordingQuery} />
        {@render toggle()}
      </Layout>
    {/snippet}
    {#snippet children()}
      <PlayedFilters
        mods={modOptions()}
        fields={recordingFields}
        model={numericInput}
        bind:query={recordingQuery}
      />
    {/snippet}
  </FilterPanel>
  <Dialog
    title="Individual controls"
    trigger="Try individual controls"
    description="Test mod selection and difficulty comparisons separately."
  >
    <ToggleFilter {...modOptions()} />
    <ComparisonFields fields={recordingFields} model={numericInput} bind:query={comparison} />
  </Dialog>
</Panel>

<Panel title="Library search" icon="Search">
  <SearchPicker
    label="Component"
    searchLabel="Search components"
    placeholder="Component or role…"
    options={rows.map(([label, detail]) => ({ label, value: label, detail }))}
    bind:value={choice}
  />
  <SearchPicker
    label="Skin"
    searchLabel="Search skins"
    placeholder="Skin name or author…"
    scope={skinClient}
    bind:query={skinQuery}
    options={[
      { label: 'Cloud · osu!stable', value: 'one', scope: 'stable' },
      { label: 'Cloud · osu!lazer', value: 'two', scope: 'lazer' },
    ]}
  >
    {#snippet filters(resetPage)}
      <ClientSelect
        bind:value={
          () => skinClient,
          (value) => {
            skinClient = value;
            resetPage();
          }
        }
      />
    {/snippet}
  </SearchPicker>
  <CollectionPicker options={[{ label: 'All collections', value: '' }]} />
  <CopyAction label="Afterglow [Hard]" hash={'a'.repeat(32)} />
  <LibrarySearch
    label="Search beatmaps"
    bind:client={collectionClient}
    placeholder="Title, artist or difficulty"
    collections={[
      { id: 'one', name: 'Practice', source: 'stable', client: 'stable', revision: 'a', count: 12 },
      { id: 'two', name: 'Practice', source: 'lazer', client: 'lazer', revision: 'b', count: 8 },
    ]}
  />
  <Note>
    Use a collection ID to filter results, even when two clients have the same collection name.
  </Note>
</Panel>
