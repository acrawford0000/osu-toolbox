<script lang="ts">
  import { onMount } from 'svelte';
  import { copyOptions, copyPin, type CopyHead } from '../music';
  import { playback } from './playback.svelte';
  import Layout from './Layout.svelte';
  import Select from './Select.svelte';
  import Note from './Note.svelte';
  import { Button } from './ui/button';
  import CopyAction from './CopyAction.svelte';

  let {
    options,
    value = $bindable(''),
    disabled,
    ref = $bindable(null),
    enabled = true,
    onpick,
  }: {
    options: { value: string; label: string }[];
    value?: string;
    disabled?: boolean;
    ref?: HTMLSelectElement | null;
    enabled?: boolean;
    onpick?: (key: string, label: string) => void;
  } = $props();
  const api = $derived(enabled ? playback.library?.copies : undefined);
  let heads = $state.raw<CopyHead[]>([]);
  let failed = $state(false);
  let job = 0;
  async function refresh() {
    if (!api) return;
    const current = ++job;
    try {
      const list = await api.list();
      if (current === job) {
        heads = list;
        failed = false;
      }
    } catch {
      if (current === job) failed = true;
    }
  }
  onMount(() => {
    void refresh();
    window.addEventListener('focus', refresh);
    window.addEventListener('toolbox-copies-changed', refresh);
    return () => {
      job++;
      window.removeEventListener('focus', refresh);
      window.removeEventListener('toolbox-copies-changed', refresh);
    };
  });
  const pin = $derived(copyPin(value));
  const latest = $derived(heads.find((h) => h.id === pin?.id));
  const copies = $derived(copyOptions(heads));
  const old = $derived(pin && !copies.some((c) => c.value === value));
  const groups = $derived([
    { label: 'Game collections', options: options.filter((o) => !copyPin(o.value)) },
    {
      label: 'Toolbox copies',
      options: old
        ? [{ value, label: 'Pinned · v' + pin?.version + ' · ' + pin?.id.slice(0, 6) }, ...copies]
        : copies,
    },
  ]);
  function choose(key: string) {
    const copy = copies.find((c) => c.value === key);
    if (copy && onpick) onpick(key, copy.label);
    else if (!copyPin(key) || copy) value = key;
  }
</script>

{#if api}
  <div class="grid min-w-0 gap-2">
    <Layout kind="field-action">
      <Select bind:ref label="Collection" {groups} {disabled} bind:value={() => value, choose} />
      <CopyAction />
    </Layout>
    {#if failed}
      <Note live>Toolbox copies unavailable.</Note>
      <Button size="sm" variant="outline" onclick={refresh}>Retry copies</Button>
    {:else if old && latest}
      <Note live>Filtering v{pin?.version}. Select {latest.name} v{latest.version} to update.</Note>
    {/if}
  </div>
{:else}
  <Select bind:ref label="Collection" {options} {disabled} bind:value />
{/if}
