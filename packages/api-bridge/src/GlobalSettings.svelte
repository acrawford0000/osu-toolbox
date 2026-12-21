<script lang="ts">
  import { Layout } from '@osu-toolbox/ui';
  import { isTauri } from '@tauri-apps/api/core';
  import Installations from './Installations.svelte';
  import AppUpdates from './AppUpdates.svelte';
  import ApiSettings from './ApiSettings.svelte';
  import PerformanceSettings from './PerformanceSettings.svelte';
</script>

{#if isTauri()}
  <Layout kind="grid">
    <Installations />
    <AppUpdates settings />
  </Layout>
{/if}
<ApiSettings />
<PerformanceSettings />
