<script lang="ts">
  import { tick } from 'svelte';
  import {
    Badge,
    Button,
    Field,
    Icon,
    LabelValue,
    Layout,
    Modal,
    Note,
    PageHeader,
    Pager,
    Panel,
    SearchField,
    Select,
    SplitCollection,
    StateView,
  } from '@osu-toolbox/ui';
  import Track from './Track.svelte';
  import { sorts, stamp, sourceName, type Row, type Draft } from './draft.svelte';
  import { downloadLabel, retryable } from './download';
  import type { Session } from './session.svelte';
  import Browser from './Browser.svelte';
  import GroupToggle from './GroupToggle.svelte';
  let {
    s,
    d,
    preview,
    visible,
    save,
    history,
    browse,
    busy,
    reload,
    edit,
    undoEdit,
  }: {
    s: Session;
    d: Draft;
    preview?: (revision: string) => void;
    visible: boolean;
    save: () => void;
    history: () => void;
    browse: (row?: Row) => void;
    busy: boolean;
    reload: () => void;
    undoEdit: () => void;
    edit: (action: () => void) => Promise<void>;
  } = $props();
  const browsing = $derived(s.screen === 'browse');
  // The left list stays mounted. Review and search have independent side offsets.
  const searchPositions = {
    get main() {
      return d.positions.main;
    },
    set main(value: number) {
      d.positions.main = value;
    },
    get side() {
      return s.browser.side;
    },
    set side(value: number) {
      s.browser.side = value;
    },
  };
  function review() {
    s.go('editor');
    void tick().then(() => document.getElementById('add-beatmap')?.focus());
  }
  let position = $state(''),
    moving = $state(false),
    details = $state(false),
    discard = $state(false),
    notice = $state('');
  let trigger = $state<HTMLButtonElement | null>(null);
  let recovering = $state(false);
  const pending = $derived(d.unresolved.filter((hash) => !d.downloads[hash]));
  const retry = $derived.by(() => {
    const after = d.unresolved.indexOf(d.retryAfter) + 1;
    return [...d.unresolved.slice(after), ...d.unresolved.slice(0, after)].filter((hash) =>
      retryable(d.downloads[hash]),
    );
  });
  const staged = $derived(
    d.unresolved.filter((hash) => d.downloads[hash]?.phase === 'saved').length,
  );
  function download(hashes: string[]) {
    recovering = false;
    details = false;
    void s.download(d, hashes.slice(0, 32));
  }
  const selected = $derived(d.rows[d.current]);
  const info = $derived(selected && d.maps[selected.hash]);
  const start = $derived(d.page * d.size);
  const onPage = $derived(
    d.view.visible.slice(start, start + d.size).some((x) => x.row.key === d.selected),
  );
  const canMove = $derived(
    !busy &&
      onPage &&
      d.current >= 0 &&
      !d.query &&
      !d.missingOnly &&
      d.sort === 'order' &&
      !d.desc &&
      !d.view.hidden,
  );
  const valid = $derived(
    /^\d+$/.test(position) && Number(position) > 0 && Number(position) <= d.rows.length,
  );
  let limit = $state(20);
  function focus() {
    void tick().then(() => document.getElementById('entry-' + (d.current + 1))?.focus());
  }
  async function move(to: number) {
    if (to === d.current || !onPage) return;
    const selectedKey = d.selected;
    await edit(() => {
      if (d.selected !== selectedKey || !onPage) return;
      d.move(to);
      notice =
        to < 0 ? 'Entry removed. Undo to bring it back.' : 'Moved to position ' + (to + 1) + '.';
      focus();
    });
  }
  function undo() {
    undoEdit();
    notice = 'Last change undone.';
    focus();
  }
</script>

<PageHeader
  title={d.version.name}
  description={'Toolbox copy · From ' + d.version.origin + ' · Game files are read only'}
>
  {#snippet actions()}
    <Layout kind="row">
      {#if d.dirty}<Badge>Unsaved</Badge>{/if}
      <Button variant="outline" disabled={!d.dirty || busy} onclick={undo}>
        <Icon name="RotateCcw" />Undo
      </Button>
      <Button variant="outline" disabled={busy} onclick={history}>
        <Icon name="History" />Copy history
      </Button>
    </Layout>
  {/snippet}
</PageHeader>
<Layout kind="pair">
  <SearchField
    quick={!browsing}
    label="Find an entry"
    compact
    placeholder={'Find an entry in ' + d.version.name}
    bind:value={
      () => d.query,
      (q) => {
        d.query = q;
        d.page = 0;
      }
    }
  />
  <Layout kind="row">
    <Select
      compact
      label="Sort collection"
      options={[
        { value: 'grouped', label: 'Group difficulties' },
        { value: 'order', label: 'Collection order' },
        ...sorts,
      ]}
      bind:value={
        () => d.sort,
        (s) => {
          d.sort = s;
          d.page = 0;
        }
      }
    />
    <Button
      variant="outline"
      onclick={() => {
        d.desc = !d.desc;
        d.page = 0;
      }}
    >
      <Icon name={d.desc ? 'ArrowDown' : 'ArrowUp'} />{d.sort === 'grouped'
        ? d.desc
          ? 'Reverse'
          : 'Forward'
        : d.desc
          ? 'Descending'
          : 'Ascending'}
    </Button>
    {#if browsing}
      <Button variant="outline" disabled={busy} onclick={review}>
        <Icon name="ArrowLeft" />Review changes
      </Button>
    {:else}
      <Button
        id="add-beatmap"
        variant="outline"
        disabled={busy || d.rows.length >= 100000}
        onclick={() => browse()}
      >
        <Icon name="ListPlus" />Add beatmap
      </Button>
    {/if}
  </Layout>
</Layout>
<SplitCollection
  positions={browsing ? searchPositions : d.positions}
  inset
  label="Collection entries"
  sideLabel={browsing ? 'Installed beatmaps' : 'Review changes'}
>
  {#snippet heading()}
    <Layout kind="row">
      <LabelValue size="large">Collection preview</LabelValue><Badge variant="secondary">
        {d.rows.length} entries
      </Badge>
      <Button
        id="missing-only"
        size="sm"
        variant={d.missingOnly ? 'secondary' : 'outline'}
        aria-pressed={d.missingOnly}
        disabled={!d.ready || busy}
        onclick={() => {
          d.missingOnly = !d.missingOnly;
          d.page = 0;
        }}
      >
        Missing only · {d.ready ? d.missingCount : '—'}
      </Button>
      {#if d.missingOnly || !d.ready}
        <Button
          variant="outline"
          size="sm"
          disabled={busy || !s.sources.some((source) => source.available)}
          onclick={() => s.refresh(d)}
        >
          Refresh & recheck
        </Button>
      {/if}
      {#if d.missingOnly && d.ready && d.missingCount}
        <Button
          id="download-missing"
          size="sm"
          variant="outline"
          disabled={busy}
          onclick={() => (recovering = true)}
        >
          Download missing maps
        </Button>
      {/if}
      {#if d.view.hidden}<Button
          variant="ghost"
          size="sm"
          onclick={() => (d.collapsed = new Set())}
        >
          Expand all · {d.view.hidden} hidden
        </Button>{/if}
    </Layout>
    {#if d.sort !== 'order' || d.desc}<Note>Numbers show entry positions</Note>{/if}
  {/snippet}
  {#each d.view.visible.slice(start, start + d.size) as { row, pos, map } (row.key)}
    <Track
      api={s.api}
      {preview}
      media={{
        id: 'entry-' + row.key,
        label: 'Entry ' + pos + ' · ' + map?.title + ' · ' + map?.difficulty,
      }}
      {map}
      hash={row.hash}
      {pos}
      ready={d.ready}
      selected={row.key === d.selected}
      select={() => (d.selected = row.key)}
      detail={!row.original || !map?.installations.includes(d.version.source)
        ? sourceName(map, s.sources)
        : ''}
    >
      {#snippet actions()}
        <GroupToggle entries={d} {row} />
        {#if !map && d.ready}
          {@const progress = d.downloads[row.hash]}
          <Badge variant="warning">{progress ? downloadLabel(progress) : 'Missing · Kept'}</Badge>
        {:else if !row.original}<Badge variant="success">Added</Badge>
        {:else if row.moved && row.original !== pos}<Badge>Moved {row.original} → {pos}</Badge>{/if}
        <Button
          size="icon-sm"
          variant="ghost"
          title="Entry details"
          aria-label={'Inspect entry ' + pos}
          onclick={() => {
            d.selected = row.key;
            details = true;
          }}
        >
          <Icon name="Info" />
        </Button>
      {/snippet}
    </Track>
  {:else}<StateView
      title={d.missingOnly && !d.missingCount
        ? 'No missing difficulties'
        : d.query
          ? 'No entries match'
          : 'Empty collection'}
      description={d.missingOnly && !d.missingCount
        ? 'Turn off Missing only to see installed entries.'
        : d.query
          ? 'Clear the search or change the filter.'
          : 'Use Add beatmap to find an installed difficulty.'}
    />{/each}
  {#snippet footer()}
    {#if d.view.visible.length > 20}
      <Pager
        page={d.page}
        size={d.size}
        total={d.view.visible.length}
        change={async (n) => {
          d.page = n;
        }}
        pageSize={{
          choices: [20, 40, 80],
          change: (n) => {
            d.size = n;
            d.page = 0;
          },
        }}
      />
    {/if}
    <Layout kind="review">
      <LabelValue size="small">
        {selected && onPage ? 'Entry ' + (d.current + 1) + ' of ' + d.rows.length : 'No selection'}
      </LabelValue>
      <Layout kind="row">
        {#if d.sort === 'order'}<Button
            size="sm"
            variant="outline"
            disabled={!canMove || d.current === 0}
            onclick={() => move(d.current - 1)}
          >
            <Icon name="ArrowUp" />Up
          </Button>
          <Button
            size="sm"
            variant="outline"
            disabled={!canMove || d.current + 1 === d.rows.length}
            onclick={() => move(d.current + 1)}
          >
            <Icon name="ArrowDown" />Down
          </Button>
          <Button
            size="sm"
            variant="outline"
            bind:ref={trigger}
            disabled={!canMove}
            onclick={() => {
              position = String(d.current + 1);
              moving = true;
            }}
          >
            Move to…
          </Button>
        {:else}<Button
            variant="outline"
            size="sm"
            onclick={() => {
              d.sort = 'order';
              d.desc = false;
              d.collapsed = new Set();
              d.query = '';
              d.missingOnly = false;
              d.page = Math.max(0, Math.floor(d.current / d.size));
              focus();
            }}
          >
            Show collection order
          </Button>{/if}
        {#if selected && onPage && !info && d.ready}
          <Button size="sm" variant="outline" disabled={busy} onclick={() => browse(selected)}>
            Replace…
          </Button>
        {/if}
        <Button
          size="sm"
          variant="outline"
          disabled={!selected || busy || !onPage}
          onclick={() => move(-1)}
        >
          <Icon name="Trash2" />Remove
        </Button>
      </Layout>
    </Layout>
    {#if d.sort === 'order' && !canMove && onPage && !busy}<Note>
        Clear filters, expand all and use ascending collection order to move entries.
      </Note>{/if}
    {#if notice}<Note live>{notice}</Note>{/if}
  {/snippet}
  {#snippet sideHeading()}
    {#if browsing}
      <LabelValue size="large">Installed beatmaps</LabelValue>
      <Button size="sm" variant="outline" disabled={busy} onclick={review}>Back to copy</Button>
    {:else}<LabelValue size="large">Changes</LabelValue><Badge variant="secondary">
        {d.version.count} → {d.rows.length} entries
      </Badge>{/if}{/snippet}
  {#snippet side()}
    {#if browsing}
      <Browser {s} {d} {preview} {visible} />
    {:else}
      <Layout kind="frame">
        <Layout kind="inset">
          {#each d.changes.slice(0, limit) as change (change.key)}
            <Layout kind="item">
              <Layout kind="line">
                <LabelValue
                  tone={change.kind === 'added'
                    ? 'positive'
                    : change.kind === 'removed'
                      ? 'negative'
                      : 'accent'}
                >
                  <Icon
                    name={change.kind === 'added'
                      ? 'Plus'
                      : change.kind === 'removed'
                        ? 'Minus'
                        : change.kind === 'missing'
                          ? 'CircleAlert'
                          : 'ArrowRight'}
                  />
                </LabelValue>
                <LabelValue>{change.label}</LabelValue>
              </Layout>
              <Note>
                {change.detail}{change.kind === 'missing' ? ' · MD5 retained' : ''}
              </Note>
            </Layout>
          {:else}<Note>
              {d.dirty
                ? 'The original positions are unchanged.'
                : 'Add or remove beatmaps to see the changes here.'}
            </Note>{/each}
          {#if limit < d.changes.length}<Button variant="outline" onclick={() => (limit += 20)}>
              Show more changes
            </Button>{/if}
          <Note>Sorting and collapsing never change the saved order.</Note>
        </Layout>
      </Layout>
    {/if}
  {/snippet}
  {#snippet sideFooter()}
    {#if browsing}
      <Note live>{d.rows.length} entries · Repeated difficulties are kept.</Note>
    {:else}
      <Panel title="Back up and save" icon="History" compact>
        <Note>
          Toolbox will back up all {d.version.count} saved entries before replacing this local copy.
        </Note>
        <LabelValue tone="muted" size="small">
          Saved {stamp(d.version.savedAt)} · Version {d.version.version}
        </LabelValue>
        <Button disabled={!d.dirty || busy} onclick={save}>
          <Icon name="Copy" />Save local copy
        </Button>
        <Button
          variant="ghost"
          disabled={busy}
          onclick={() => (d.dirty ? (discard = true) : reload())}
        >
          {d.dirty ? 'Discard and reload…' : 'Reload copy'}
        </Button>
      </Panel>
    {/if}
  {/snippet}
</SplitCollection>
<Modal
  bind:open={moving}
  title="Move entry"
  description="Choose an absolute position"
  returnFocus={() => trigger}
>
  <Layout kind="inset">
    <Field
      label="New position"
      bind:value={position}
      error={valid ? undefined : 'Choose 1 through ' + d.rows.length}
    />
    <Button
      disabled={!valid || busy}
      onclick={() => {
        moving = false;
        move(Number(position) - 1);
      }}
    >
      Move entry
    </Button>
  </Layout>
</Modal>
<Modal
  bind:open={details}
  title={info?.title || 'Entry details'}
  description="Exact beatmap revision"
>
  <Layout kind="inset">
    {#if info}<LabelValue>{info.artist} · {info.difficulty} · {info.mapper}</LabelValue><Note>
        {sourceName(info, s.sources)}
      </Note>{/if}
    <LabelValue>MD5 {selected?.hash}</LabelValue>
    {#if selected && d.ready && !info && d.downloads[selected.hash]}
      {@const result = d.downloads[selected.hash]!}
      <LabelValue>{downloadLabel(result)}</LabelValue>
      {#if result.detail}<Note>{result.detail}</Note>{/if}
      {#if d.missingOnly && (retryable(result) || result.phase === 'saved' || result.phase === 'installed')}
        <Note>Retry uses the shared osu! lookup and enabled mirrors. Save outside the game.</Note>
        <Button disabled={busy} onclick={() => selected && download([selected.hash])}>
          Choose folder & retry this map
        </Button>
      {/if}
    {/if}
  </Layout>
</Modal>
<Modal
  bind:open={recovering}
  title="Download missing maps"
  description="Save .osz packages outside the game"
  returnFocus={() => document.getElementById('download-missing')}
>
  <Layout kind="inset">
    <LabelValue>
      {d.missingCount} missing entries · {d.unresolved.length} distinct revisions
    </LabelValue>
    <Note>
      Includes hidden rows in the whole copy. Each batch checks up to 32 distinct MD5s, groups them
      by mapset and saves up to 1 GiB of .osz files outside the game. Existing files are never
      overwritten.
    </Note>
    <Note>
      Unknown MD5s go to the shared osu! API. Enabled mirrors receive mapset IDs in your Global
      Settings order. A package may include other difficulties.
    </Note>
    {#if staged}<Note>
        {staged} saved revisions still await import or recheck. Inspect an entry to see its filename or
        download it again.
      </Note>{/if}
    <Note>
      Import the packages in osu!, then choose Refresh & recheck. Only installed exact revisions
      leave Missing.
    </Note>
    {#if pending.length}
      <Button disabled={busy} onclick={() => download(pending)}>
        Choose folder & download · {Math.min(32, pending.length)}
      </Button>
    {/if}
    {#if retry.length}
      {#if retry.length > 32}<Note>
          {retry.length} need retry. Each attempt moves to the next batch.
        </Note>{/if}
      <Button variant="outline" disabled={busy} onclick={() => download(retry)}>
        Retry failed or stopped · {Math.min(32, retry.length)}
      </Button>
    {/if}
    <Button variant="ghost" onclick={() => (recovering = false)}>Back to copy</Button>
  </Layout>
</Modal>
<Modal
  bind:open={discard}
  title="Discard unsaved changes?"
  description="Reload the latest saved version."
>
  <Layout kind="inset">
    <Note>The latest saved version will replace this draft.</Note><Button
      variant="destructive"
      onclick={() => {
        discard = false;
        reload();
      }}
    >
      Discard changes
    </Button>
  </Layout>
</Modal>
