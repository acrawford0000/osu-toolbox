<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import { setShellNotice } from '@osu-toolbox/ui';
  import { isTauri } from '@tauri-apps/api/core';
  import { setUpdates, UpdateSession } from './updates.svelte';
  import AppUpdates from './AppUpdates.svelte';
  let { children }: { children: Snippet } = $props();
  const updates = setUpdates(new UpdateSession());
  setShellNotice(notice);
  onMount(() => (isTauri() ? updates.start() : undefined));
</script>

<svelte:window onfocus={() => void updates.refresh()} />
{#snippet notice()}
  {#if !updates.settingsOpen && updates.visible}
    <AppUpdates />
  {/if}
{/snippet}
{@render children()}
