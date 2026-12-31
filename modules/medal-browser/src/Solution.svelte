<script lang="ts">
  import { Button, Icon, LabelValue, Layout } from '@osu-toolbox/ui';
  let { text, always }: { text?: string; always: boolean } = $props();
  let revealed = $state(false);
</script>

{#if text}
  {#if !always}
    <Button
      variant="outline"
      size="sm"
      aria-expanded={revealed}
      onclick={() => (revealed = !revealed)}
    >
      <Icon name={revealed ? 'ChevronUp' : 'ChevronDown'} size={14} />
      {revealed ? 'Hide solution' : 'Show solution'}
    </Button>
  {/if}
  {#if always || revealed}
    <Layout kind="tight">
      <LabelValue size="tiny" tone="muted">Community solution · Osekai Inex</LabelValue>
      {#each text.split('\n') as line, index (index)}
        <LabelValue>{line}</LabelValue>
      {/each}
    </Layout>
  {/if}
{:else}
  <LabelValue size="small" tone="muted">No solution in this catalog.</LabelValue>
{/if}
