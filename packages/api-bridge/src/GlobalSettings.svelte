<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Layout, Note, playback } from '@osu-toolbox/ui';
  import { isTauri } from '@tauri-apps/api/core';
  import Installations from './Installations.svelte';
  import AppUpdates from './AppUpdates.svelte';
  import ApiSettings from './ApiSettings.svelte';
  import PerformanceSettings from './PerformanceSettings.svelte';
  type Report = {
    completed: number;
    skippedFolders?: number;
    elapsedMs: number;
    newScores: number;
    unchanged: number;
    calculated: number;
    errors: string[];
    cancelled: boolean;
  };
  let {
    library,
    installations,
    focusUsername = false,
  }: {
    installations?: Snippet;
    focusUsername?: boolean;
    library?: {
      scan(mode: 'incremental' | 'force'): Promise<Report>;
      importFile?(): Promise<Report | null>;
    };
  } = $props();
  let busy = $state(false);
  let result = $state.raw<Report>();
  let error = $state('');

  async function scan(mode: 'incremental' | 'force' | 'file' = 'incremental') {
    if (!library || busy) return;
    result = undefined;
    error = '';
    busy = playback.scanning = true;
    try {
      const report = await (mode === 'file' ? library.importFile?.() : library.scan(mode));
      if (!report) return;
      result = report;
      error = report.errors.join(' ');
      playback.invalidate();
      window.dispatchEvent(new Event('toolbox-scores-updated'));
    } catch (reason) {
      error =
        typeof reason === 'string' ? reason : 'Could not scan scores. Try again in Score Explorer.';
    } finally {
      busy = playback.scanning = false;
    }
  }
</script>

<Layout kind="duo">
  {#if installations}
    {@render installations()}
  {:else if isTauri()}
    <Layout kind="tight">
      <Installations
        {busy}
        scan={library ? scan : undefined}
        importFile={library?.importFile ? () => scan('file') : undefined}
      />
      {#if busy}
        <Note live>Scanning scores…</Note>
      {:else if result}
        <Note live>
          {result.cancelled ? 'Stopped · ' : ''}{result.elapsedMs.toLocaleString()} ms ·
          {result.completed ?? 0} folders checked · {result.skippedFolders ?? 0} skipped ·
          {result.newScores.toLocaleString()} new scores · {(
            result.unchanged ?? 0
          ).toLocaleString()} unchanged in updated folders ·
          {result.calculated.toLocaleString()} calculations · {result.errors.length} errors
        </Note>
      {/if}
      {#if error}<p role="alert">{error}</p>{/if}
    </Layout>
  {/if}
  <ApiSettings {focusUsername} />
  <AppUpdates settings />
  <PerformanceSettings />
</Layout>
