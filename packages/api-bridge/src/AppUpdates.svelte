<script lang="ts">
  import { onMount } from 'svelte';
  import { isTauri } from '@tauri-apps/api/core';
  import { Button, Checkbox, Icon, LabelValue, Layout, Note, Panel, Select } from '@osu-toolbox/ui';
  import { getUpdates, hasUpdates } from './updates.svelte';
  let { settings = false }: { settings?: boolean } = $props();
  const session = hasUpdates() ? getUpdates() : undefined;
  let expanded = $state(false);
  let remember = $state(false);
  let busy = $derived(!!session?.action);
  let modes = $derived([
    ...(session?.installed ? [{ value: 'automatic', label: 'Automatic (recommended)' }] : []),
    { value: 'notify', label: 'Notify only' },
    { value: 'manual', label: 'Manual' },
  ]);
  onMount(() => {
    if (!session || !settings) return;
    session.settingsOpen = true;
    void session.refresh();
    return () => {
      session.settingsOpen = false;
    };
  });
</script>

{#if session && isTauri()}
  {@const u = session}
  <Panel
    title={settings ? 'App updates' : u.notice ? 'Automatic updates' : 'App update'}
    icon="RefreshCw"
    compact={!settings}
  >
    {#snippet action()}
      {#if settings}
        <Button size="sm" variant="ghost" onclick={() => u.openReleases()}>
          GitHub Releases<Icon name="ExternalLink" />
        </Button>
      {:else}
        <Button
          size="sm"
          variant="outline"
          aria-expanded={expanded}
          onclick={() => (expanded = !expanded)}
        >
          Update settings
        </Button>
      {/if}
    {/snippet}
    {#if settings || expanded}
      {#if u.version}
        <LabelValue size="small" tone="muted">
          v{u.version} · {u.installed ? 'Installed' : 'Portable / standalone'}
        </LabelValue>
      {/if}
      {#if u.enabled}
        <Layout kind="field-action">
          <Select
            label="Update mode"
            options={modes}
            disabled={(busy && !u.downloading) || u.cancelling}
            bind:value={() => u.mode, (next) => void u.changeMode(next)}
          />
          {#if !u.release?.ready}
            <Button variant="outline" disabled={busy} onclick={() => u.check()}>
              Check for updates
            </Button>
          {/if}
        </Layout>
        <Note>
          {#if u.mode === 'manual'}
            Check GitHub only when you ask.
          {:else if u.mode === 'notify'}
            Check GitHub on launch and daily while open. You choose when to download.
          {:else}
            Check GitHub on launch and daily. Download signed updates on unmetered connections.
          {/if}
          {#if !u.installed}
            Extract the new portable archive into a fresh folder. Your library stays on this device.
          {/if}
        </Note>
        {#if u.installed}
          <Checkbox
            label="Always update when I close"
            description="Install verified updates without reopening the app."
            disabled={busy}
            bind:checked={() => u.always, (next) => void u.setAlways(next)}
          />
        {/if}
      {/if}
    {/if}
    {#if u.notice}
      <Layout kind="between">
        <Note>
          Toolbox apps can download signed updates on unmetered connections. You choose when to
          install.
        </Note>
        <Button disabled={busy} onclick={() => u.changeMode('automatic')}>Got it</Button>
      </Layout>
    {/if}
    {#if u.headline}
      <Note live>{u.release ? 'v' + u.release.version + ' · ' : ''}{u.headline}</Note>
    {/if}
    {#if u.release}
      {#if u.limited}<Note>
          This connection is metered or its cost is unknown. Download manually to continue.
        </Note>{/if}
      {#if u.release.notes}
        <details><summary>What’s new?</summary><Note>{u.release.notes}</Note></details>
      {/if}
      <Layout kind="row">
        {#if u.release.ready}
          {#if u.scheduled}
            <Button variant="outline" disabled={busy} onclick={() => u.later()}>
              Skip this close
            </Button>
          {:else}
            <Button
              disabled={busy}
              onclick={async () => {
                if (remember && !(await u.save(u.mode, true))) return;
                await u.schedule(true, remember);
                remember = false;
              }}
            >
              Update when I close
            </Button>
            {#if !u.always}<Checkbox
                label="Remember my choice"
                disabled={busy}
                bind:checked={remember}
              />{/if}
          {/if}
          <Button variant="outline" disabled={busy} onclick={() => u.restart()}>
            Restart and update
          </Button>
          {#if settings || expanded}<Button
              variant="ghost"
              disabled={busy}
              onclick={() => u.discard()}
            >
              Discard download
            </Button>{/if}
        {:else if u.downloading}
          <Button variant="outline" disabled={u.cancelling} onclick={() => u.cancel()}>
            Cancel download
          </Button>
        {:else if u.installed}
          <Button disabled={busy} onclick={() => u.download()}>Download update</Button>
        {:else}
          <Button onclick={() => u.openReleases()}>
            Get portable archive<Icon name="ExternalLink" />
          </Button>
        {/if}
        {#if !u.scheduled && !u.dismissed && !u.downloading}
          <Button variant="ghost" disabled={busy} onclick={() => u.later()}>Later</Button>
        {:else if u.dismissed}
          <Note>Remind me next launch</Note>
        {/if}
      </Layout>
    {/if}
    {#if u.error}
      <p role="alert">{u.error}</p>
      {#if !settings}<Button variant="outline" onclick={() => u.openReleases()}>
          Open releases<Icon name="ExternalLink" />
        </Button>{/if}
    {/if}
  </Panel>
{/if}
