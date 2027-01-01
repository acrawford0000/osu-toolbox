<script lang="ts">
  import { Button, Field, Layout, LabelValue, Note, Panel, Pager, Select } from '@osu-toolbox/ui';
  import type { Report } from './desktop';
  import { label, levelLabel } from './report';
  import {
    inventory,
    matchFiles,
    mediaFacts,
    pageSize,
    resourceFilters,
    spectrumFacts,
  } from './resources';
  let {
    report,
    filters = $bindable(),
    open,
  }: {
    report: Report;
    filters: ReturnType<typeof resourceFilters>;
    open: (index: number) => void;
  } = $props();
  let search = $state<HTMLInputElement | null>(null);
  const files = $derived(inventory(report));
  const matches = $derived(matchFiles(files, filters));
  const current = $derived(
    Math.min(filters.page, Math.max(0, Math.ceil(matches.length / pageSize) - 1)),
  );
  const bytes = $derived(matches.reduce((sum, row) => sum + row.file.size, 0));
  function set(key: 'query' | 'kind' | 'status' | 'source', value: string) {
    filters[key] = value;
    filters.page = 0;
    filters.selected = -1;
  }
  function clear() {
    filters = resourceFilters();
    search?.focus();
  }
</script>

<Panel title={'Resources · ' + files.length} icon="FolderOpen">
  {#if !files.length}
    <Note>No file inventory was reported for this check.</Note>
  {:else}
    <Layout kind="row">
      <Field
        type="search"
        label="Search filenames or media details"
        bind:ref={search}
        bind:value={() => filters.query, (value) => set('query', value)}
      />
      <Select
        label="File type"
        options={[
          { label: 'All files', value: '' },
          ...['Audio', 'Image', 'Video', 'Other'].map((value) => ({ label: value, value })),
        ]}
        bind:value={() => filters.kind, (value) => set('kind', value)}
      />
      <Select
        label="File evidence"
        options={[
          { label: 'All evidence', value: '' },
          { label: 'Media details', value: 'inspected' },
          { label: 'Metadata only', value: 'metadata' },
          { label: 'With visible findings', value: 'findings' },
        ]}
        bind:value={() => filters.status, (value) => set('status', value)}
      />
      {#if report.references_complete !== undefined}
        <Select
          label="Referenced by"
          options={[
            { label: 'All files', value: '' },
            { label: 'Shared storyboard', value: 'shared' },
            ...report.maps.map((map, index) => ({
              label: map.name + ' · ' + map.file,
              value: String(index),
            })),
          ]}
          bind:value={() => filters.source, (value) => set('source', value)}
        />
      {/if}
      <Button size="sm" variant="outline" onclick={clear}>Clear file filters</Button>
    </Layout>
    <Note live>
      {matches.length} of {files.length} files · {bytes.toLocaleString()} bytes. Types use detected media
      or the filename extension.
      {#if report.references_complete === false}
        Some references could not be resolved. Only confirmed references are shown.
      {:else if report.references_complete === undefined}
        References are unavailable for this report.
      {/if}
    </Note>
    {#each matches.slice(current * pageSize, (current + 1) * pageSize) as row (row.index)}
      {@const file = row.file}
      {@const selected = filters.selected === row.index}
      <Layout kind="review">
        <Button
          variant="row"
          size="auto"
          aria-expanded={selected}
          aria-label={'Inspect ' + file.name}
          onclick={() => {
            filters.selected = selected ? -1 : row.index;
            filters.issuePage = 0;
          }}
        >
          <LabelValue>{file.name}</LabelValue>
        </Button>
        <Note>
          {row.kind} · {file.size.toLocaleString()} bytes · {file.detail ??
            (file.available ? 'Read' : 'Metadata only')} · {row.issues.length} visible {row.issues
            .length === 1
            ? 'finding'
            : 'findings'}
        </Note>
      </Layout>
      {#if selected}
        {@const page = Math.min(
          filters.issuePage,
          Math.max(0, Math.ceil(row.issues.length / 10) - 1),
        )}
        <Layout kind="inset">
          {#each mediaFacts(file) as [key, value] (key)}
            <Layout kind="between"><Note>{key}</Note><LabelValue>{value}</LabelValue></Layout>
          {:else}
            <Note>
              {file.available
                ? 'No media measurements were reported for this file.'
                : 'Metadata only. The report has no file contents to inspect.'}
            </Note>
          {/each}
          {#if file.spectrum}
            {#each spectrumFacts(file.spectrum) as [key, value] (key)}
              <Layout kind="between"><Note>{key}</Note><LabelValue>{value}</LabelValue></Layout>
            {/each}
            {#if file.spectrum.status === 'measured'}
              <Note>Band shares use non-DC power in the opening excerpt only.</Note>
            {/if}
          {/if}
          {#if report.references_complete !== undefined}
            {#if file.references?.shared}
              <Note>Referenced by the shared storyboard.</Note>
            {/if}
            {#each file.references?.maps ?? [] as index (index)}
              {@const map = report.maps[index]}
              {#if map}<LabelValue>Referenced by {map.name} · {map.file}</LabelValue>{/if}
            {:else}
              <Note>
                {report.references_complete
                  ? 'No direct difficulty references reported.'
                  : 'No confirmed difficulty references.'}
              </Note>
            {/each}
          {/if}
          {#each row.issues.slice(page * 10, page * 10 + 10) as id (id)}
            {@const issue = report.issues[id]!}
            <Button variant="row" size="auto" onclick={() => open(id)}>
              <LabelValue>
                {levelLabel(issue.level)} · {label(issue.check)} · {issue.message}
              </LabelValue>
            </Button>
          {:else}<Note>No visible findings linked to this file.</Note>{/each}
          {#if row.issues.length > 10}
            <Pager
              {page}
              size={10}
              total={row.issues.length}
              noun="findings"
              change={async (index) => {
                filters.issuePage = index;
              }}
            />
          {/if}
        </Layout>
      {/if}
    {:else}<Note>No files match these filters.</Note>{/each}
    {#if matches.length > pageSize}
      <Pager
        page={current}
        total={matches.length}
        size={pageSize}
        noun="files"
        change={async (index) => {
          filters.page = index;
          filters.selected = -1;
        }}
      />
    {/if}
  {/if}
</Panel>
