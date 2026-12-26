<script lang="ts">
  import { Pager, Button, Icon, LabelValue, Layout, Note } from '@osu-toolbox/ui';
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
      <LabelValue size="large">{item.title}</LabelValue>
      <LabelValue tone="muted" size="small">{item.artist} · {item.difficulty}</LabelValue>
    </Layout>
  {/if}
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
  {#if item.copyTotal > 16}<Pager
      page={item.copyOffset / 16}
      size={16}
      total={item.copyTotal}
      noun="copies"
      change={(n) => changeCopies(item.id, n)}
    />{/if}
  <Layout kind="tight">
    <LabelValue size="tiny" tone="muted">Indexed revision · {item.revision}</LabelValue>
    {#if cards}<strong>What to do next</strong>{/if}
    <Note>{guidance[item.kind]}</Note>
  </Layout>
</Layout>
