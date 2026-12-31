<script lang="ts">
  import { Button, Icon, LabelValue, Layout, Note } from '@osu-toolbox/ui';
  import type { Direction, Leg, Summary } from './desktop';
  import { sourceSize } from './source-size';

  let {
    report,
    direction,
    busy,
    check,
  }: {
    report: Summary;
    direction: Direction;
    busy: boolean;
    check: (target: 'check' | 'retry') => void;
  } = $props();

  let included = $derived(
    (direction === 'toStable' ? 0 : report.toLazer.sets) +
      (direction === 'toLazer' ? 0 : report.toStable.sets),
  );
  let failures = $derived(report.toStable.failed + report.toLazer.failed);
</script>

{#snippet proposal(label: string, leg: Leg)}
  <Layout kind="row">
    <strong>{label}</strong>
    <LabelValue tone="muted" size="small">
      {leg.sets}
      {leg.sets === 1 ? 'set' : 'sets'}
      {#if leg.sets}
        {#if leg.files !== null && leg.bytes !== null}
          · {leg.files}
          {leg.files === 1 ? 'file' : 'files'} · {sourceSize(leg.bytes)}
        {:else if leg.failed}
          · {leg.failed} failed · Totals unknown
        {:else}
          · Files and size unknown
        {/if}
      {/if}
    </LabelValue>
  </Layout>
{/snippet}

<Layout kind="tight">
  <Layout kind="between">
    <Layout kind="row">
      <strong>Proposed additions</strong>
      <LabelValue tone="muted" size="small">
        {included}
        {included === 1 ? 'set' : 'sets'} included · {report.held} held for review
      </LabelValue>
    </Layout>
    <Layout kind="row">
      <LabelValue tone="muted" size="small">
        Indexed source estimate · Disk space unknown
      </LabelValue>
      {#if report.toStable.sets || report.toLazer.sets}
        <Button variant="outline" size="sm" disabled={busy} onclick={() => check('check')}>
          <Icon name="RotateCcw" size={14} />{report.checked ? 'Recheck files' : 'Check files'}
        </Button>
      {/if}
    </Layout>
  </Layout>
  <Layout kind="frame">
    <Layout kind="heading">
      <Layout kind={direction === 'both' ? 'duo' : 'tight'}>
        {#if direction !== 'toStable'}{@render proposal('stable → lazer', report.toLazer)}{/if}
        {#if direction !== 'toLazer'}{@render proposal('lazer → stable', report.toStable)}{/if}
      </Layout>
    </Layout>
  </Layout>
  {#if failures}
    <Layout kind="between">
      <Note live>
        Source files could not be verified for {failures}
        {failures === 1 ? 'set' : 'sets'} across both directions. Retry checks only failed sets.
      </Note>
      <Button size="sm" variant="outline" disabled={busy} onclick={() => check('retry')}>
        <Icon name="RotateCcw" size={14} />Retry failed
      </Button>
    </Layout>
  {/if}
</Layout>
