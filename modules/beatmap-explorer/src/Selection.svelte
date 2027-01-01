<script lang="ts">
  import { songTitle } from '@osu-toolbox/ui';
  import {
    BeatmapStats,
    Button,
    CopyAction,
    Icon,
    LabelValue,
    Layout,
    MediaCover,
    MediaRow,
    Modal,
    Note,
    Pager,
    Select,
    playback,
  } from '@osu-toolbox/ui';
  import { tagLabel } from '@osu-toolbox/score-queries';
  import type { Catalog } from './catalog.svelte';

  let {
    map,
    inspecting = $bindable(false),
    inspect,
    returnFocus,
  }: {
    map: Catalog;
    inspecting: boolean;
    inspect: () => void;
    returnFocus: () => HTMLElement | null;
  } = $props();
  const current = $derived(map.strip?.item);
  const displayedIndex = $derived(map.strip?.index ?? -1);
  const tags = $derived(map.tags(displayedIndex));
  const origin = $derived(
    tags.length
      ? map.snapshot?.estimated(displayedIndex)
        ? 'Estimated'
        : 'Community'
      : 'Gameplay',
  );
  const count = $derived(map.strip?.total ?? 1);
  const heading = $derived(count === 1 ? '1 difficulty' : count.toLocaleString() + ' difficulties');
  const playing = $derived(playback.playing && current && playback.track?.id === current.revision);
  const contexts = $derived(
    (map.setPage === 0 ? map.set?.items[0] : undefined)?.installations.map((value) => ({
      value,
      label: map.sourceName(value),
    })) ?? [],
  );
  let cover = $state<string>();
  $effect(() => {
    const row = current;
    cover = undefined;
    if (!row?.hasBackground) return;
    let cancelled = false;
    let url: string | undefined;
    const timer = setTimeout(
      () =>
        void map
          .cover(row.revision)
          .then((bytes) => {
            if (cancelled || !bytes.byteLength) return;
            url = URL.createObjectURL(
              new Blob([bytes], {
                type: new Uint8Array(bytes)[0] === 255 ? 'image/jpeg' : 'image/png',
              }),
            );
            cover = url;
          })
          .catch(() => {}),
      100,
    );
    return () => {
      clearTimeout(timer);
      cancelled = true;
      if (url) URL.revokeObjectURL(url);
    };
  });
</script>

{#snippet metric(label: string, value: string)}
  <Layout kind="tight">
    <LabelValue size="tiny" tone="muted" truncate title={label}>{label}</LabelValue>
    <LabelValue truncate title={value}><strong>{value}</strong></LabelValue>
  </Layout>
{/snippet}
{#snippet audio()}
  <Button onclick={() => map.play()} disabled={!map.current?.hasAudio}>
    <Icon name="Music" />{!current?.hasAudio ? 'No audio' : playing ? 'Pause audio' : 'Play audio'}
  </Button>
{/snippet}
{#if current}
  <MediaRow
    spacedMetrics="aligned"
    compact
    heading={songTitle(current)}
    tag={current.difficulty}
    byline={current.artist + ' · Mapped by ' + current.mapper}
    status={inspecting ? '' : map.audioError}
    src={cover}
    open={map.current
      ? { label: 'Inspect ' + songTitle(current) + ' · ' + current.difficulty, onclick: inspect }
      : undefined}
  >
    {#snippet metrics()}
      {@render metric('Mode', map.mode(displayedIndex))}
      {@render metric(origin + ' tag', tags[0] ? tagLabel(tags[0]) : 'Untagged')}
      {@render metric('Installed in', map.installs(current))}
    {/snippet}
    {#snippet actions()}
      <Button variant="outline" aria-haspopup="dialog" disabled={!map.current} onclick={inspect}>
        <Icon name="Layers" />{heading}
      </Button>
      {@render audio()}
    {/snippet}
  </MediaRow>
  <Modal
    title="Difficulty inspector"
    description="Choose another installed difficulty from this mapset."
    bind:open={inspecting}
    {returnFocus}
  >
    <Layout kind="inset">
      <MediaCover
        size="banner"
        src={cover}
        heading={songTitle(current)}
        byline={current.artist + ' · Mapped by ' + current.mapper}
        detail={current.difficulty}
        tag={map.mode(map.selected)}
      />
      {#if inspecting}
        <CopyAction
          hash={current.revision}
          label={songTitle(current) + ' [' + current.difficulty + ']'}
        />
        <BeatmapStats revision={current.revision} load={map.details} />
      {/if}
      <Layout kind="between">
        <Layout kind="tight">
          <strong>
            {tags.length ? origin + ' · ' + tags.map(tagLabel).join(', ') : 'Untagged'}
          </strong>
          <LabelValue tone="muted" size="small">
            {map.installs(current)} · Revision {current.revision.slice(0, 8)}
          </LabelValue>
        </Layout>
        {@render audio()}
      </Layout>
      {#if map.audioError}<Note live>{map.audioError}</Note>{/if}
      {#if map.set}
        <Layout kind="between">
          <strong>{heading}</strong>
          {#if contexts.length > 1}
            <Select
              label="Mapset installation"
              options={contexts}
              bind:value={() => map.context, (value) => map.inspect(value, 0)}
            />
          {:else if map.set.installation}
            <LabelValue tone="muted" size="small">
              {map.sourceName(map.set.installation)}
            </LabelValue>
          {/if}
        </Layout>
        {#if !map.set.installation}<Note>
            The local mapset is unknown. Refresh the library to check for other difficulties.
          </Note>{/if}
        <Layout kind="tight">
          {#each map.set.items as item, j (item.revision)}
            {@const index = map.related?.[j] ?? -1}
            {@const hidden = !map.matches.includes(index)}
            <Button
              variant="row"
              size="auto"
              aria-pressed={item.revision === current.revision}
              onclick={() => {
                if (hidden) {
                  map.reveal(item);
                  inspecting = false;
                } else map.choose(item);
              }}
            >
              <Icon name={item.revision === current.revision ? 'Check' : 'Disc3'} />
              <Layout kind="tight">
                <strong>
                  {item.difficulty}
                  {#if map.set.items.some((s) => s.difficulty === item.difficulty && s.revision !== item.revision)}·
                    {item.revision.slice(0, 8)}{/if}
                </strong>
                <LabelValue size="small" tone="muted">
                  {map.mode(index)} · {map.tags(index).map(tagLabel).join(', ') || 'Untagged'} · {map.installs(
                    item,
                  )}
                </LabelValue>
                {#if hidden}<LabelValue size="small" tone="accent">
                    Outside current filters · Clear filters and select
                  </LabelValue>{/if}
              </Layout>
            </Button>
          {/each}
        </Layout>
        {#if count > 100}<Pager
            page={map.setPage}
            size={100}
            total={count}
            noun="difficulties"
            change={(p) => map.inspect(map.context, p)}
          />{/if}
      {/if}
    </Layout>
  </Modal>
{/if}
