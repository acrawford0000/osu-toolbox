<script lang="ts">
  import { songTitle } from '@osu-toolbox/ui';
  import { tick } from 'svelte';
  import { Button, Icon, LabelValue, Layout, Modal } from '@osu-toolbox/ui';
  import type { Score } from '@osu-toolbox/score-queries';
  import type { Workspace } from './workspace.svelte';
  import Attempt from './Attempt.svelte';
  let { view, play }: { view: Workspace; play: (score: Score) => Promise<boolean> } = $props();
  let modal = $state<Modal>();
  async function step(delta: number) {
    await view.step(delta);
    await tick();
    modal?.resetScroll(document.activeElement === document.body);
  }
  function showAttempt(score: Score) {
    view.showDetails(score);
    modal?.resetScroll(true);
  }
</script>

<Modal
  title="Play details"
  description={view.details
    ? songTitle(view.details) + ' · ' + view.details.difficulty
    : 'Selected play'}
  bind:this={modal}
  bind:open={
    () => !!view.details,
    (open) => {
      if (!open) view.showDetails();
    }
  }
  returnFocus={() => view.detailTrigger()}
>
  {#snippet actions()}
    {#if view.detailRank >= 0}
      <Layout kind="line">
        <Button
          size="icon-sm"
          variant="ghost"
          aria-label="Previous play"
          disabled={view.detailRank === 0}
          onclick={() => step(-1)}
        >
          <Icon name="ChevronLeft" />
        </Button>
        <LabelValue size="tiny" tone="muted">
          {view.detailRank + 1} / {view.playPage?.total}
        </LabelValue>
        <Button
          size="icon-sm"
          variant="ghost"
          aria-label="Next play"
          disabled={view.detailRank + 1 >= (view.playPage?.total ?? 0)}
          onclick={() => step(1)}
        >
          <Icon name="ChevronRight" />
        </Button>
      </Layout>
    {:else if (view.nearbyPage || view.section === 'scores') && view.selected}
      <Button
        size="sm"
        variant="ghost"
        onclick={() => {
          if (view.selected) view.inspect(view.selected);
          modal?.resetScroll(true);
        }}
      >
        <Icon name="ArrowLeft" />Back to result
      </Button>
    {/if}
  {/snippet}
  {#if view.details}
    {#key view.details.id}
      <Attempt s={view.details} {view} {play} {showAttempt} />
    {/key}
  {/if}
</Modal>
