<script lang="ts">
  import {
    Badge,
    Button,
    Icon,
    Layout,
    LibrarySearch,
    Modal,
    LabelValue,
    Note,
    PageHeader,
    Pager,
    Select,
    StateView,
    playback,
  } from '@osu-toolbox/ui';
  import type { Session } from './session.svelte';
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
    total = $state(0),
    items = $state.raw<Difficulty[]>([]),
    loading = $state(false);
  let selected = $state(previous.selected),
    error = $state(''),
    retry = $state(0);
  let back = previous.focus || previous.y ? { id: previous.focus, y: previous.y } : undefined;
  let searchInput = $state<HTMLInputElement | null>(null);
  $effect(() => {
    let focus = '';
    function remember() {
      s.browser.y = window.scrollY;
    }
    function rememberFocus(e: FocusEvent) {
      if (e.target instanceof HTMLElement)
        focus = e.target === searchInput ? 'search' : e.target.id;
    }
    window.addEventListener('scroll', remember);
    window.addEventListener('focusin', rememberFocus);
    return () => {
      window.removeEventListener('scroll', remember);
      window.removeEventListener('focusin', rememberFocus);
      s.browser = {
        query,
        installation,
        collection,
        sort,
        descending,
        page,
        size,
        selected,
        y: s.browser.y,
        focus,
      };
    };
  });
  $effect(() => {
    const request = {
      search: query,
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
            items = result.items;
            total = result.total;
          }
        })
        .catch((e) => {
          if (live) {
            items = [];
            total = 0;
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
    if (visible && items.length && back) {
      const target = back;
      back = undefined;
      void tick().then(() =>
        requestAnimationFrame(() => {
          if (!visible || s.screen !== 'browse') return;
          (target.id === 'search' ? searchInput : document.getElementById(target.id))?.focus({
            preventScroll: true,
          });
          window.scrollTo(0, target.y);
        }),
      );
    }
  });
  function watch(map: Difficulty) {
    selected = map.revision;
    s.browser = {
      query,
      installation,
      collection,
      sort,
      descending,
      page,
      size,
      selected,
      y: window.scrollY,
      focus: 'preview-' + selected,
    };
    preview?.(selected);
  }
  async function play(map: Difficulty) {
    selected = map.revision;
    error = '';
    try {
      if (playback.track?.id === map.revision) await playback.toggle();
      else if (
        !(await playback.playSong({ id: map.revision, title: map.title, artist: map.artist }))
      )
        error = 'Audio unavailable. Refresh game folders and try again.';
    } catch (e) {
      error = String(e);
    }
  }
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
      s.screen = 'editor';
      s.note = row
        ? 'Replaced entry ' +
          position +
          ' with ' +
          map.title +
          ' · ' +
          map.difficulty +
          '. Undo to restore the previous revision.'
        : map.title + ' added to ' + d.version.name + '.';
      if (visible && row) focusEditor();
      if (visible) window.scrollTo(0, 0);
    });
  }
</script>

{#if visible}
  <PageHeader
    title={target ? 'Replace missing difficulty' : 'Add beatmap'}
    description={target
      ? 'Entry ' + (d.current + 1) + ' · ' + short(target.hash) + ' · ' + d.version.name
      : 'Choose a difficulty for ' + d.version.name + '. Repeated entries are kept.'}
  >
    {#snippet actions()}<Button variant="outline" disabled={!!s.busy} onclick={backToCopy}>
        <Icon name="ArrowLeft" />Back to copy
      </Button>{/snippet}
  </PageHeader>
  <LibrarySearch
    label="Search beatmaps"
    bind:ref={searchInput}
    placeholder="Artist, title, mapper or difficulty"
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
    {#snippet controls()}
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
    {/snippet}
  </LibrarySearch>
  {#if error}<Note live>{error}</Note><Button variant="outline" onclick={() => retry++}>
      Retry
    </Button>{/if}
  <Layout kind="between">
    <Note live>{loading ? 'Searching…' : total + ' difficulties'}</Note><Badge variant="secondary">
      Auto preview · Replay Viewer
    </Badge>
  </Layout>
  {#each items as map, i (map.revision)}
    {@const label = items.some((item) => item.revision !== map.revision && item.title === map.title)
      ? map.title + ' · ' + map.difficulty + ' · ' + map.mapper + ' · ' + (page * size + i + 1)
      : map.title}
    {@const playing = playback.playing && playback.track?.id === map.revision}
    <Track
      api={s.api}
      {map}
      hash={map.revision}
      pos={page * size + i + 1}
      selected={selected === map.revision}
      detail={map.mapper + ' · ' + sourceName(map, s.sources)}
    >
      {#snippet actions()}
        <Button
          variant="outline"
          size="sm"
          aria-label={(playing ? 'Pause ' : 'Play ') + label}
          disabled={!map.hasAudio || loading}
          onclick={() => play(map)}
        >
          <Icon name={playing ? 'Pause' : 'Play'} />{playing ? 'Pause' : 'Play'}
        </Button>
        <Button
          variant="outline"
          size="sm"
          disabled={!preview || loading}
          id={'preview-' + map.revision}
          aria-label={'Preview ' + label}
          onclick={() => watch(map)}
        >
          <Icon name="Eye" />Preview
        </Button>
        <Button
          size="sm"
          aria-label={(target ? 'Choose ' : 'Add ') + label}
          disabled={!!s.busy || loading}
          onclick={(event) => {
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
        description="Clear search or refresh all sources in Game collections."
      />{/if}
  {/each}
  <Pager
    {page}
    {size}
    {total}
    noun="difficulties"
    change={async (n) => {
      page = n;
      window.scrollTo(0, 0);
    }}
    pageSize={{
      choices: [20, 40, 80],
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
      <LabelValue>{candidate.artist} · {candidate.title} · {candidate.difficulty}</LabelValue>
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
