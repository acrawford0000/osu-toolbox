<script module lang="ts">
  // One default player per window. Recheck the saved value before resuming an edit.
  let unfinished: { saved: string; draft: string; conflict: boolean } | undefined;
</script>

<script lang="ts">
  let { focusUsername = false }: { focusUsername?: boolean } = $props();
  import { invoke } from '@tauri-apps/api/core';
  import { Button, Field, LabelValue, Layout, Note, Panel } from '@osu-toolbox/ui';
  import { onMount, tick } from 'svelte';

  let saved = $state<string>();
  let draft = $state('');
  let input = $state<HTMLInputElement | null>(null);
  let saving = $state(false);
  let conflict = $state(false);
  let error = $state('');
  let notice = $state('');
  let failed = $state(false);
  let revision = 0;

  function edit(value: string) {
    draft = value;
    error = notice = '';
    if (draft === saved) conflict = false;
  }

  function receive(name: string) {
    if (name === saved) return;
    notice = '';
    conflict = saved !== undefined && draft !== saved && draft !== name;
    saved = name;
    if (!conflict) edit(name);
  }

  async function refresh() {
    if (saving) return;
    const request = ++revision;
    try {
      const name = await invoke<string>('default_username');
      if (request !== revision) return;
      const retry = (failed || focusUsername) && saved === undefined;
      failed = false;
      if (saved === undefined && unfinished) {
        ({ saved, draft, conflict } = unfinished);
        unfinished = undefined;
      }
      receive(name);
      if (retry) {
        await tick();
        if (document.activeElement === document.body || document.activeElement?.id === 'main')
          input?.focus();
      }
    } catch {
      if (request === revision) failed = true;
    }
  }

  onMount(() => {
    void refresh();
    return () => {
      ++revision;
      if (saved !== undefined)
        unfinished = draft === saved ? undefined : { saved, draft, conflict };
    };
  });

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (saving || failed || saved === undefined) return;
    const username = draft.trim();
    if (draft && (!username || username.length > 64 || /[^a-zA-Z0-9 _[\]-]/.test(draft))) {
      error =
        'Use 1–64 letters (A–Z), numbers, spaces, brackets, underscores or hyphens. Leave blank to clear.';
      await tick();
      input?.focus();
      return;
    }
    ++revision;
    saving = true;
    notice = '';
    try {
      const other = await invoke<string | null>('save_default_username', {
        expected: saved,
        username,
      });
      if (other !== null) {
        receive(other);
      } else {
        saved = username;
        edit(username);
        notice = username ? 'Username saved.' : 'Default username cleared.';
      }
    } catch {
      notice = 'Could not save the username. Try saving again.';
    } finally {
      saving = false;
      await tick();
      input?.focus();
    }
  }
</script>

<svelte:window onfocus={refresh} />

<Panel compact joined title="Default player" icon="UserRound">
  <Note>
    Optional and shared across apps on this device. Saving won’t look up or link an account.
  </Note>
  <form onsubmit={submit}>
    <Layout kind="stackable-field-action">
      <Field
        label="Default osu! username"
        bind:value={() => draft, edit}
        bind:ref={input}
        clearable
        {error}
        disabled={saving || saved === undefined}
      />
      <Button type="submit" disabled={saving || failed || saved === undefined || draft === saved}>
        {saving
          ? 'Saving…'
          : conflict
            ? draft
              ? 'Replace saved name'
              : 'Clear saved name'
            : !draft && saved
              ? 'Clear username'
              : 'Save username'}
      </Button>
    </Layout>
  </form>
  {#if failed}
    <Layout kind="row">
      <Note live>Could not read the default username.</Note>
      <Button variant="outline" onclick={refresh}>Retry loading username</Button>
    </Layout>
  {:else if saved === undefined}
    <Note live>Loading username…</Note>
  {:else if conflict}
    <Layout kind="row">
      <Note live>
        {#if saved}Another app saved <LabelValue>“{saved}”</LabelValue>.{:else}Another app cleared
          the name.{/if} Your edit is unsaved.
      </Note>
      <Button
        variant="outline"
        onclick={() => {
          edit(saved ?? '');
          input?.focus();
        }}
      >
        Discard edit
      </Button>
    </Layout>
  {/if}
  {#if notice}<Note live>{notice}</Note>{/if}
</Panel>
