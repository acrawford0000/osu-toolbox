<script lang="ts">
  import {
    Badge,
    Button,
    Icon,
    Layout,
    LibrarySearch,
    songTitle,
    Modal,
    LabelValue,
    Note,
    PageHeader,
    Pager,
    Select,
    StateView,
  } from '@osu-toolbox/ui';
  import type { Session } from './session.svelte';
  import { parsePlayedSearch } from '@osu-toolbox/score-queries';
  import type { Difficulty } from './desktop';
  import { short, sorts, sourceName, type Draft } from './draft.svelte';
  import Track from './Track.svelte';
  import { tick, untrack } from 'svelte';
  let {
    s,
    d,
    preview,
    visible,
  }: { s: Session; d: Draft; preview?: (revision: string) => void; visible: boolean } = $props();
  const previous = untrack(() => s.browser);
  let query = $state(previous.query),
    installation = $state(previous.installation),
    collection = $state(previous.collection),
    sort = $state(previous.sort),
    descending = $state(previous.descending);
  let page = $state(previous.page),
    size = $state(previous.size),
    // Seed the scroller on return so its offset survives the async catalog recheck.
    total = $state(previous.total),
    items = $state.raw<Difficulty[]>(previous.items),
    loading = $state(true);
  let selected = $state(previous.selected),
    error = $state(''),
    retry = $state(0);
  const parsed = $derived(parsePlayedSearch(query));
  let unknown = $state(0);
  let back = previous.focus || previous.y ? { id: previous.focus, y: previous.y } : undefined;
  let searchInput = $state<HTMLInputElement | null>(null);
  $effect(() => {
    const route = location.hash;
    let focus = previous.focus;
    function remember() {
      if (location.hash === route) s.browser.y = window.scrollY;
    }
    function rememberFocus(e: FocusEvent) {
      if (location.hash !== route) return;
      if (e.target === searchInput) focus = 'search';
      else if (e.target instanceof HTMLElement && e.target.id && e.target.id !== 'main')
        focus = e.target.id;
    }
    window.addEventListener('scroll', remember);
    window.addEventListener('focusin', rememberFocus);
    return () => {
      window.removeEventListener('scroll', remember);
      window.removeEventListener('focusin', rememberFocus);
      Object.assign(s.browser, {
        items,
        total,
        query,
        installation,
        collection,
        sort,
        descending,
        page,
        size,
        selected,
        focus,
      });
    };
  });
  $effect(() => {
    const request = {
      search: parsed.query,
      comparisons: parsed.comparisons.length ? parsed.comparisons : undefined,
      installation,
      collection,
      collection_revision: s.lists.find((c) => c.id === collection)?.revision,
      sort,
      descending,
      offset: page * size,
      limit: size,
    };
    void retry;
    loading = true;
    let live = true;
    const timer = setTimeout(() => {
      error = '';
      void s.api
        .search(request)
        .then((result) => {
          if (live) {
            if (page && request.offset >= result.total) {
              live = false;
              page = 0;
              return;
            }
            items = result.items;
            total = result.total;
            unknown = result.unknown ?? 0;
          }
        })
        .catch((e) => {
          if (live) {
            items = [];
            total = 0;
            unknown = 0;
            error = String(e) + ' Refresh all sources if the index is out of date.';
          }
        })
        .finally(() => {
          if (live) loading = false;
        });
    }, 150);
    return () => {
      clearTimeout(timer);
      live = false;
    };
  });
  $effect(() => {
    if (visible && back && (back.id === 'search' || !loading)) {
      const target = back;
      back = undefined;
      void tick().then(() =>
        requestAnimationFrame(() => {
          if (!visible || s.screen !== 'browse') return;
          const element = target.id === 'search' ? searchInput : document.getElementById(target.id);
          if (target.id === 'search' && !target.y) searchInput?.focus();
          else {
            (element ?? searchInput)?.focus({ preventScroll: true });
            window.scrollTo(0, target.y);
          }
        }),
      );
    }
  });
  const target = $derived(s.replacing);
  let candidate = $state.raw<Difficulty>();
  let confirming = $state(false);
  let chooser: HTMLElement;
  function backToCopy() {
    if (s.busy) return;
    s.go('editor');
    if (target) focusEditor();
  }
  function focusEditor() {
    void tick().then(() =>
      (
        document.getElementById('entry-' + (d.current + 1)) ??
        document.getElementById('missing-only')
      )?.focus(),
    );
  }
  async function choose(map: Difficulty) {
    const row = target;
    const position = d.current + 1;
    confirming = false;
    await s.run(row ? 'Checking revisions' : 'Adding difficulty', async () => {
      const maps = await s.metadata(
        row ? [row.hash, map.revision] : [map.revision],
        d.version.source,
      );
      if (row && maps[row.hash]) {
        d.maps = { ...d.maps, ...maps };
        d.clampPage();
        throw Error('The original revision is now installed. Return to the copy to review it.');
      }
      if (!maps[map.revision]) throw Error('Map unavailable. Refresh the library and retry.');
      if (!(await s.protect())) return;
      try {
        d.maps = { ...d.maps, ...maps };
        if (row) d.replace(row, map.revision);
        else d.add(map.revision);
      } finally {
        if (!s.dirty) s.release();
      }
      if (row) s.screen = 'editor';
      s.note = row
        ? 'Replaced entry ' +
          position +
          ' with ' +
          songTitle(map) +
          ' · ' +
          map.difficulty +
          '. Undo to restore the previous revision.'
        : songTitle(map) + ' added to ' + d.version.name + '.';
      if (visible && row) {
        focusEditor();
        window.scrollTo(0, 0);
      }
    });
    if (!row && visible && !s.error) {
      await tick();
      if (document.activeElement === document.body)
        document.getElementById('add-' + map.revision)?.focus({ preventScroll: true });
    }
  }
</script>

{#if visible}
  {#if target}
    <PageHeader
      title="Replace missing difficulty"
      description={'Entry ' + (d.current + 1) + ' · ' + short(target.hash) + ' · ' + d.version.name}
    >
      {#snippet actions()}<Button variant="outline" disabled={!!s.busy} onclick={backToCopy}>
          <Icon name="ArrowLeft" />Back to copy
        </Button>{/snippet}
    </PageHeader>
  {/if}
  <LibrarySearch
    compact
    label="Search beatmaps"
    bind:ref={searchInput}
    placeholder="Artist, title, mapper or stars&gt;5"
    quick
    collections={s.lists}
    bind:value={
      () => query,
      (q) => {
        query = q;
        page = 0;
      }
    }
    bind:collection={
      () => collection,
      (c) => {
        collection = c;
        page = 0;
      }
    }
  >
    {#snippet additional(collectionPicker)}
      <Layout kind="small-grid">
        <Select
          label="Installation"
          options={[
            { value: '', label: 'All installations' },
            ...s.sources.map((x, i) => ({ value: x.id, label: x.kind + ' ' + (i + 1) })),
          ]}
          bind:value={
            () => installation,
            (x) => {
              installation = x;
              page = 0;
            }
          }
        />
        {@render collectionPicker()}
        <Select
          label="Sort beatmaps"
          options={sorts}
          bind:value={
            () => sort,
            (x) => {
              sort = x;
              page = 0;
            }
          }
        />
        <Button
          variant="outline"
          onclick={() => {
            descending = !descending;
            page = 0;
          }}
        >
          <Icon name={descending ? 'ArrowDown' : 'ArrowUp'} />{descending
            ? 'Descending'
            : 'Ascending'}
        </Button>
      </Layout>
    {/snippet}
  </LibrarySearch>
  {#if parsed.comparisons.length}
    <Note live>
      Base difficulty · Native mode, no mods
      {#if unknown && !loading}
        · {unknown.toLocaleString()} skipped for missing base values. In Beatmap Explorer, choose Filters
        → Index base difficulty.
      {/if}
    </Note>
  {/if}
  {#if error}<Note live>{error}</Note><Button variant="outline" onclick={() => retry++}>
      Retry
    </Button>{/if}
  <Layout kind="between">
    <Note live>{loading ? 'Searching…' : total + ' difficulties'}</Note><Badge variant="secondary">
      Auto preview · Replay Viewer
    </Badge>
  </Layout>
  {#each items as map, i (map.revision)}
    {@const displayTitle = songTitle(map)}
    {@const label = items.some(
      (item) => item.revision !== map.revision && songTitle(item) === displayTitle,
    )
      ? displayTitle + ' · ' + map.difficulty + ' · ' + map.mapper + ' · ' + (page * size + i + 1)
      : displayTitle}
    <Track
      api={s.api}
      {preview}
      media={{ id: 'result-' + map.revision, label, result: true }}
      activate={() => (selected = map.revision)}
      disabled={loading}
      {map}
      hash={map.revision}
      pos={page * size + i + 1}
      selected={selected === map.revision}
      detail={map.mapper + ' · ' + sourceName(map, s.sources)}
    >
      {#snippet actions()}
        <Button
          size="sm"
          id={'add-' + map.revision}
          aria-label={(target ? 'Choose ' : 'Add ') + label}
          disabled={!!s.busy || loading || (!target && d.rows.length >= 100000)}
          onclick={(event) => {
            selected = map.revision;
            if (!target) return choose(map);
            chooser = event.currentTarget;
            candidate = map;
            confirming = true;
          }}
        >
          {#if target}Choose{:else}<Icon name="Plus" />Add{/if}
        </Button>
      {/snippet}
    </Track>
  {:else}
    {#if !loading && !error}<StateView
        title="No matching beatmaps"
        description={parsed.comparisons.length
          ? 'Widen the base comparisons or clear the search.'
          : 'Clear search or refresh all sources in Game collections.'}
      />{/if}
  {/each}
  <Pager
    {page}
    {size}
    {total}
    noun="difficulties"
    change={async (n) => {
      page = n;
      if (target) window.scrollTo(0, 0);
      else searchInput?.focus();
    }}
    pageSize={{
      choices: [20, 40, 80],
      label: 'Beatmaps per page',
      change: (v) => {
        size = v;
        page = 0;
      },
    }}
  />
{/if}

{#if visible && target && candidate}
  <Modal
    bind:open={confirming}
    title={'Replace entry ' + (d.current + 1) + '?'}
    description="Only this occurrence in the draft will change."
    returnFocus={() => chooser}
  >
    <Layout kind="inset">
      <LabelValue>Missing difficulty · MD5 {target.hash}</LabelValue>
      {@const name = songTitle(candidate)}
      <LabelValue>
        {candidate.artist} · {name}{name !== candidate.title &&
        !name.endsWith(' (' + candidate.title + ')')
          ? ' (' + candidate.title + ')'
          : ''} · {candidate.difficulty}
      </LabelValue>
      <Note>
        {candidate.mapper} · {sourceName(candidate, s.sources)} · MD5 {candidate.revision}
      </Note>
      <Note>Only this entry in {d.version.name} will change. You can undo before saving.</Note>
      <Layout kind="row">
        <Button variant="outline" onclick={() => (confirming = false)}>Cancel</Button>
        <Button disabled={!!s.busy} onclick={() => candidate && choose(candidate)}>
          Replace entry
        </Button>
      </Layout>
    </Layout>
  </Modal>
{/if}
