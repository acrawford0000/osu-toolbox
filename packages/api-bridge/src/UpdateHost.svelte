<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import { diagnostics, setShellNotice } from '@osu-toolbox/ui';
  import { isTauri, invoke } from '@tauri-apps/api/core';
  import { setUpdates, UpdateSession } from './updates.svelte';
  import AppUpdates from './AppUpdates.svelte';
  let { children }: { children: Snippet } = $props();
  const updates = setUpdates(new UpdateSession());
  setShellNotice(notice);
  onMount(() => (isTauri() ? updates.start() : undefined));
  onMount(() =>
    isTauri()
      ? diagnostics.attach({
          load: () => invoke('performance_preferences'),
          save: (preferences) => invoke('save_performance_preferences', { preferences }),
          sample: (includeGroup) => invoke('performance_sample', { includeGroup }),
        })
      : undefined,
  );
</script>

<svelte:window onfocus={() => void updates.refresh()} />
{#snippet notice()}
  {#if !updates.settingsOpen && updates.visible}
    <AppUpdates />
  {/if}
{/snippet}
{@render children()}
