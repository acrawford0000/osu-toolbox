<script lang="ts">
  import { tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { Button, Checkbox, Icon, Layout, Modal, Note } from '@osu-toolbox/ui';

  type Choice = { id: string; enabled: boolean };
  type Settings = { providers: Choice[]; fallback: boolean };
  type Snapshot = {
    settings: Settings;
    catalog: { id: string; label: string; limit: string | null; testable: boolean }[];
  };

  let trigger = $state<HTMLButtonElement | null>(null);
  let saveButton = $state<HTMLButtonElement | null>(null);
  let open = $state(false);
  let saving = $state(false);
  let snapshot = $state.raw<Snapshot>();
  let draft = $state<Settings>();
  let error = $state('');
  let moved = $state('');
  let checking = $state('');
  let result = $state<{ id: string; message: string }>();
  let generation = 0;
  const up: Record<string, HTMLButtonElement | null> = {};
  const down: Record<string, HTMLButtonElement | null> = {};
  const labels = $derived(new Map(snapshot?.catalog.map((item) => [item.id, item])));
  const first = $derived(draft?.providers.find((item) => item.enabled));
  const changed = $derived(JSON.stringify(draft) !== JSON.stringify(snapshot?.settings));

  async function load() {
    const request = ++generation;
    snapshot = draft = undefined;
    moved = error = '';
    checking = '';
    result = undefined;
    open = true;
    try {
      const result = await invoke<Snapshot>('beatmap_mirrors', { change: null });
      if (generation !== request) return;
      snapshot = result;
      draft = structuredClone(result.settings);
    } catch (reason) {
      if (generation === request)
        error = typeof reason === 'string' ? reason : 'Could not load beatmap mirrors. Try again.';
    }
  }

  async function testConnection(item: Choice, name: string) {
    if (checking || saving || !item.enabled || !labels.get(item.id)?.testable) return;
    const request = generation;
    checking = item.id;
    result = undefined;
    let message: string;
    try {
      await invoke('test_beatmap_mirror', { probe: { id: item.id } });
      message = `${name} is reachable. No beatmap was requested.`;
    } catch (reason) {
      message = typeof reason === 'string' ? reason : 'Connection test failed. Try again later.';
    }
    if (generation === request) {
      checking = '';
      result = { id: item.id, message };
    }
  }

  function close() {
    if (saving) return;
    generation++;
    open = false;
  }

  async function save() {
    if (!draft || !snapshot || !changed || saving) return;
    saving = true;
    error = '';
    try {
      await invoke('beatmap_mirrors', {
        change: { previous: snapshot.settings, next: $state.snapshot(draft) },
      });
      open = false;
    } catch (reason) {
      error = typeof reason === 'string' ? reason : 'Could not save beatmap mirrors. Try again.';
      await tick();
      saveButton?.scrollIntoView({ block: 'center' });
    } finally {
      saving = false;
    }
  }

  async function move(index: number, delta: -1 | 1) {
    const items = draft?.providers;
    const next = index + delta;
    if (saving || !items?.[index] || !items[next]) return;
    const item = items[index];
    items[index] = items[next];
    items[next] = item;
    moved = `${labels.get(item.id)?.label} moved to position ${next + 1}.`;
    await tick();
    const focusUp = next > 0 && (delta === -1 || next === items.length - 1);
    (focusUp ? up : down)[item.id]?.focus();
  }
</script>

<Button variant="outline" bind:ref={trigger} onclick={load}>Beatmap mirrors</Button>
<Modal
  title="Beatmap mirrors"
  description="Choose which providers can download missing beatmapsets and in what order."
  bind:open={
    () => open,
    (value) => {
      if (!value) close();
    }
  }
  returnFocus={() => trigger}
>
  <Layout kind="inset">
    {#if draft}
      <Note>
        These mirrors download missing beatmapsets for stable and lazer. Search and ID lookup stay
        separate. Mirrors never receive your osu! credentials.
      </Note>
      <Checkbox
        label="Try other enabled mirrors in order"
        bind:checked={
          () => draft!.fallback,
          (checked) => {
            moved = '';
            draft!.fallback = checked;
          }
        }
        disabled={saving}
      />
      <Note live>
        {moved}
        {#if first}
          {draft.fallback ? 'First choice' : 'Only source'} · {labels.get(first.id)?.label}
        {/if}
      </Note>
      <Layout kind="compact">
        {#each draft.providers as item, index (item.id)}
          {@const info = labels.get(item.id)}
          {@const name = info?.label ?? item.id}
          <Layout kind="field-action">
            <Checkbox
              label={name}
              description={info?.limit ?? undefined}
              bind:checked={
                () => item.enabled,
                (checked) => {
                  moved = '';
                  item.enabled = checked;
                  if (result?.id === item.id) result = undefined;
                }
              }
              disabled={saving}
            />
            <Layout kind="line">
              <Button
                variant="outline"
                size="icon-sm"
                aria-label={`Move ${name} up`}
                disabled={saving || index === 0}
                bind:ref={() => up[item.id] ?? null, (ref) => (up[item.id] = ref)}
                onclick={() => move(index, -1)}
              >
                <Icon name="ArrowUp" />
              </Button>
              <Button
                variant="outline"
                size="icon-sm"
                aria-label={`Move ${name} down`}
                disabled={saving || index === draft.providers.length - 1}
                bind:ref={() => down[item.id] ?? null, (ref) => (down[item.id] = ref)}
                onclick={() => move(index, 1)}
              >
                <Icon name="ArrowDown" />
              </Button>
            </Layout>
          </Layout>
          {#if info?.testable}
            <Layout kind="row">
              <Button
                size="sm"
                variant="outline"
                aria-label={`Test connection to ${name}`}
                disabled={saving || !item.enabled}
                aria-disabled={!!checking}
                onclick={() => testConnection(item, name)}
              >
                Test connection
              </Button>
              <Note live>
                {#if checking === item.id}
                  Checking {name}…
                {:else if result?.id === item.id && item.enabled}
                  {result.message}
                {:else}
                  Contacts {name} only.
                {/if}
              </Note>
            </Layout>
          {/if}
        {/each}
      </Layout>
      <Note live>
        {#if first}
          Applies to new and resumed downloads. A provider may redirect to another host or fetch a
          file from another service.
        {:else}
          All mirrors are off. Enable a mirror to download missing beatmapsets.
        {/if}
      </Note>
    {:else if !error}
      <Note live>Loading beatmap mirrors…</Note>
    {/if}
    {#if error}<p role="alert">{error}</p>{/if}
    <Layout kind="actions">
      <Button variant="outline" disabled={saving} onclick={close}>Cancel</Button>
      {#if draft}
        <Button bind:ref={saveButton} disabled={!changed} aria-disabled={saving} onclick={save}>
          {saving ? 'Saving…' : 'Save mirrors'}
        </Button>
      {:else if error}
        <Button onclick={load}>Retry</Button>
      {/if}
    </Layout>
  </Layout>
</Modal>
