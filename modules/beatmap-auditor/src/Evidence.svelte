<script lang="ts">
  import { Pager, Button, Icon, LabelValue, Layout, Note, songTitle } from '@osu-toolbox/ui';
  import type { Finding } from './desktop';
  import FindingBadge from './FindingBadge.svelte';

  let {
    item,
    cards,
    busy,
    recheck,
    changeCopies,
  }: {
    item: Finding;
    cards: boolean;
    busy: boolean;
    changeCopies: (id: string, n: number) => Promise<void>;
    recheck: (id: string) => void;
  } = $props();

  const checked = new Intl.DateTimeFormat(undefined, {
    dateStyle: 'medium',
    timeStyle: 'medium',
  });
  const guidance = {
    audio:
      'Check the affected difficulties in osu! and restore the missing audio from a trusted local copy. Then recheck audio.',
    missing:
      'Check this difficulty in osu! and recheck the affected copy before refreshing the library. A refresh may remove the missing entry from the index.',
    matching:
      'These copies matched the indexed revision. Several entries can share one stored file.',
    unchecked:
      'Check access to this installation in Global Settings and retry when the source is available.',
    changed:
      'Compare the difficulty in osu! with the indexed revision before refreshing the library.',
  };
</script>

<Layout>
  {#if cards}
    <Layout kind="tight">
      <LabelValue size="large" title={item.title}>{songTitle(item)}</LabelValue>
      <LabelValue tone="muted" size="small">
        {item.artist}{item.asset ? '' : ' · ' + item.difficulty}
      </LabelValue>
    </Layout>
  {/if}
  {#if item.asset}
    <Layout kind="between">
      <LabelValue><strong>{item.asset}</strong> · {item.source}</LabelValue>
      <Button variant="outline" size="sm" disabled={busy} onclick={() => recheck(item.id)}>
        <Icon name="RotateCcw" size={14} />Recheck audio
      </Button>
    </Layout>
    <Note>
      {item.copies[0]?.reason}
      {item.copyTotal === 1 ? '1 affected difficulty' : item.copyTotal + ' affected difficulties'}
    </Note>
    <Layout kind={item.copies.length > 4 ? 'scroll' : 'tight'}>
      {#each item.copies as copy (copy.id)}
        {@const name = copy.song && songTitle(copy.song)}
        <LabelValue size="small" title={copy.affected}>
          {copy.song && name && copy.affected?.startsWith(copy.song.title + ' · ')
            ? name + copy.affected.slice(copy.song.title.length)
            : copy.affected}
        </LabelValue>
      {/each}
    </Layout>
  {:else}
    <Layout kind={item.copies.length > 4 ? 'scroll' : cards ? 'stack' : 'grid'}>
      {#each item.copies as copy, index (copy.id)}
        {@const source =
          item.copyTotal > 1 ? `${copy.source} · Copy ${item.copyOffset + index + 1}` : copy.source}
        <Layout kind="tight">
          <Layout kind="split">
            <LabelValue><strong>{source}</strong></LabelValue>
            <FindingBadge status={copy.status} />
          </Layout>
          <LabelValue size="small">{copy.reason}</LabelValue>
          <Layout kind="between">
            <LabelValue tone="muted" size="tiny">
              Checked <time datetime={new Date(copy.checked).toISOString()}>
                {checked.format(copy.checked)}
              </time>
            </LabelValue>
            <Button
              variant="outline"
              size="sm"
              aria-label={'Recheck copy ' + source}
              disabled={busy}
              onclick={() => recheck(copy.id)}
            >
              <Icon name="RotateCcw" size={14} />Recheck copy
            </Button>
          </Layout>
        </Layout>
      {/each}
    </Layout>
  {/if}
  {#if item.copyTotal > 16}<Pager
      page={item.copyOffset / 16}
      size={16}
      total={item.copyTotal}
      noun={item.asset ? 'difficulties' : 'copies'}
      change={(n) => changeCopies(item.id, n)}
    />{/if}
  <Layout kind="tight">
    {#if !item.asset}<LabelValue size="tiny" tone="muted">
        Indexed revision · {item.revision}
      </LabelValue>{/if}
    {#if cards}<strong>What to do next</strong>{/if}
    <Note>
      {item.asset && item.source.startsWith('lazer ')
        ? 'Check the mapset in osu!lazer. After any library changes, refresh the index and check files again. Leave the object store untouched.'
        : item.asset && item.kind === 'unchecked'
          ? 'Check the audio filename and folder access in osu! before retrying.'
          : guidance[item.kind]}
    </Note>
  </Layout>
</Layout>
