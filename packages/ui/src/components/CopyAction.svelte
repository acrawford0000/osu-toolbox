<script lang="ts">
  import { Button } from './ui/button';
  import { copyKey, copyOptions, type CopyHead } from '../music';
  import { playback } from './playback.svelte';
  import { songTitle } from '../song-titles.svelte';
  import Icon from './Icon.svelte';
  import Modal from './Modal.svelte';
  import Select from './Select.svelte';
  import Note from './Note.svelte';
  import Field from './Field.svelte';
  import Layout from './Layout.svelte';

  let { hash, label }: { hash?: string; label?: string } = $props();
  const api = $derived(playback.library?.copies);
  const exact = $derived(hash !== undefined);
  const invalid = $derived(exact && !/^[a-f0-9]{32}$/i.test(hash ?? ''));
  let open = $state(false);
  let button = $state<HTMLButtonElement | null>(null);
  let name = $state('');
  const nameError = $derived(
    new TextEncoder().encode(name.trim()).length > 256
      ? 'Shorten the name to 256 UTF-8 bytes or fewer.'
      : '',
  );
  let target = $state('');
  let heads = $state.raw<CopyHead[]>([]);
  let busy = $state(false);
  let failed = $state(false);
  let done = $state(false);
  let status = $state('');
  let revision = $state('');
  let selectedMap = $state.raw<Parameters<typeof songTitle>[0] & { difficulty: string }>();
  const options = $derived([{ value: '', label: 'New Toolbox copy' }, ...copyOptions(heads)]);
  async function load() {
    if (!api) return;
    busy = true;
    failed = false;
    try {
      heads = await api.list();
      if (target && !heads.some((h) => copyKey(h) === target)) target = '';
    } catch {
      failed = true;
      status = 'Could not load copies. Retry to check the latest versions.';
    } finally {
      busy = false;
    }
  }
  async function show() {
    if (!api || busy) return;
    revision = hash?.toLowerCase() ?? '';
    selectedMap = undefined;
    status = name = target = '';
    done = failed = false;
    open = true;
    if (!revision) return;
    const lookup = api.maps([revision], '').catch(() => []);
    await load();
    const map = (await lookup)[0];
    if (map && open && revision === hash?.toLowerCase()) selectedMap = map;
  }
  async function save() {
    if (!api || busy || done) return;
    const head = heads.find((h) => copyKey(h) === target);
    busy = true;
    status = '';
    try {
      const result = head
        ? await api.save(head.id, head.version, head.name, [
            ...(await api.read(head.id, head.version)).hashes,
            revision,
          ])
        : await api.create(name.trim(), revision ? [revision] : []);
      done = true;
      status =
        (revision ? 'Added to ' : 'Created ') +
        result.version.name +
        ' · v' +
        result.version.version +
        '.';
      window.dispatchEvent(new Event('toolbox-copies-changed'));
    } catch (error) {
      if (String(error).includes('Collection changed')) {
        failed = true;
        status = 'This copy changed. Reload copies and select the new version before adding.';
      } else
        status = 'Could not save. Check the name, collection size and local storage, then retry.';
    } finally {
      busy = false;
    }
  }
</script>

{#if api}
  <Button
    bind:ref={button}
    size={exact ? 'sm' : 'default'}
    variant="outline"
    aria-label={exact ? undefined : 'Create empty copy'}
    aria-haspopup="dialog"
    disabled={busy || invalid}
    title={invalid ? 'Exact difficulty unavailable' : exact ? label : 'Create empty copy'}
    onclick={show}
  >
    {#if exact}Add to copy{:else}<Icon name="ListPlus" />{/if}
  </Button>
  {#if open}
    <Modal
      title={revision ? 'Add difficulty to Toolbox copy' : 'Create empty copy'}
      description="Only Toolbox copies change. Game collections stay untouched."
      bind:open
      returnFocus={() => button}
    >
      <Layout kind="inset">
        {#if revision}
          <strong title={selectedMap?.title}>
            {selectedMap ? songTitle(selectedMap) + ' [' + selectedMap.difficulty + ']' : label}
          </strong>
          <Note>Exact revision · {revision}</Note>
        {/if}
        {#if !done}
          {#if revision}
            <Select label="Destination" {options} bind:value={target} disabled={busy || failed} />
          {/if}
          {#if !target}
            <Field
              label="Copy name"
              error={nameError}
              bind:value={name}
              disabled={busy || failed}
            />
          {:else}
            <Note>Adds one entry at the end, even if this difficulty is already in the copy.</Note>
          {/if}
          {#if failed}
            <Button
              onclick={() => {
                status = '';
                void load();
              }}
            >
              Reload copies
            </Button>
          {:else}
            <Button disabled={busy || (!target && (!name.trim() || !!nameError))} onclick={save}>
              {target ? 'Add difficulty' : revision ? 'Create and add' : 'Create copy'}
            </Button>
          {/if}
        {/if}
        <Note live>{busy ? 'Working…' : status}</Note>
      </Layout>
    </Modal>
  {/if}
{/if}
