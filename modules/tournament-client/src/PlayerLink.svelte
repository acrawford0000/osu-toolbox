<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import { Button, Field, LabelValue, Layout, Note } from '@osu-toolbox/ui';
  import { createPeer, InvalidCode } from './peer';

  let {
    role,
    label,
    onchange,
  }: {
    role: 'operator' | 'player';
    label: string;
    onchange: (channel: RTCDataChannel | null) => void;
  } = $props();

  const operator = $derived(role === 'operator');
  const supported =
    typeof RTCPeerConnection !== 'undefined' &&
    typeof crypto.randomUUID === 'function' &&
    typeof CompressionStream !== 'undefined' &&
    typeof DecompressionStream !== 'undefined';
  let peer: ReturnType<typeof createPeer> | undefined;
  let step = $state<'ready' | 'creating' | 'exchange' | 'connecting' | 'connected'>('ready');
  let input = $state('');
  let output = $state('');
  let manual = $state(false);
  let feedback = $state('');
  let error = $state('');
  let field = $state<HTMLInputElement | null>(null);
  let fallback = $state<HTMLInputElement | null>(null);
  let primary = $state<HTMLButtonElement | null>(null);
  let stop = $state<HTMLButtonElement | null>(null);

  function reset(message = '') {
    peer?.close();
    peer = undefined;
    input = output = error = '';
    manual = false;
    feedback = message;
    const connected = step === 'connected';
    step = 'ready';
    if (connected) onchange(null);
  }
  onDestroy(() => reset());

  function cancel(message = '') {
    reset(message);
    tick().then(() => (operator ? primary : field)?.focus());
  }

  function opened(channel: RTCDataChannel) {
    step = 'connected';
    input = output = feedback = error = '';
    manual = false;
    onchange(channel);
  }

  async function submit() {
    let current = peer;
    error = feedback = '';
    try {
      if (current) {
        step = 'connecting';
        await tick();
        if (peer !== current) return;
        stop?.focus();
        await current.connect(input);
        if (peer === current) input = output = '';
        return;
      }
      step = 'creating';
      current = createPeer(opened, reset);
      peer = current;
      const code = await (operator ? current.invite() : current.reply(input));
      if (peer !== current) return;
      input = '';
      output = code;
      step = 'exchange';
      await tick();
      primary?.focus();
    } catch (reason) {
      if (peer !== current) return;
      if (reason instanceof InvalidCode) {
        if (operator) step = 'exchange';
        else reset();
        error = operator
          ? 'Paste the full player reply for this invite.'
          : 'Paste the full operator invite.';
        await tick();
        field?.focus();
        field?.select();
      } else {
        cancel('Could not pair. Check the LAN or VPN and try a new invite.');
      }
    }
  }

  async function copy() {
    const code = output;
    try {
      await navigator.clipboard.writeText(code);
      if (output !== code) return;
      feedback = operator ? 'Invite copied.' : 'Reply copied.';
      if (operator) {
        error = '';
        field?.focus();
      }
    } catch {
      if (output !== code) return;
      feedback = 'Clipboard unavailable. Copy the selected code manually.';
      manual = true;
      await tick();
      if (fallback) {
        fallback.readOnly = true;
        fallback.autocomplete = 'off';
        fallback.spellcheck = false;
        fallback.focus();
        fallback.select();
      }
    }
  }
</script>

<div role="group" aria-label={label}>
  <Layout kind="tight">
    <LabelValue size="small">{label}</LabelValue>
    {#if !supported}
      <Note>Direct links require WebRTC and code compression in both apps.</Note>
    {:else}
      {#if step === 'ready' && !operator}
        <Note>
          Use the same LAN or VPN. Share codes privately with a trusted operator. Codes include
          network details.
        </Note>
      {/if}
      {#if step === 'exchange'}
        <Layout kind="row">
          <Button variant="outline" size="sm" bind:ref={primary} onclick={copy}>
            {operator ? 'Copy invite' : 'Copy reply'}
          </Button>
          {#if manual}
            <Field
              label={operator ? 'Your invite' : 'Your reply'}
              value={output}
              bind:ref={fallback}
            />
          {/if}
        </Layout>
      {/if}
      {#if (step === 'ready' && !operator) || (step === 'exchange' && operator)}
        <Field
          label={operator ? 'Player reply' : 'Operator invite'}
          type="password"
          bind:value={input}
          bind:ref={field}
          {error}
        />
      {/if}
      <Layout kind="row">
        {#if step === 'ready'}
          <Button size="sm" bind:ref={primary} onclick={submit}>
            {operator ? 'Create invite' : 'Create reply'}
          </Button>
        {:else if step === 'exchange' && operator}
          <Button size="sm" onclick={submit}>Connect</Button>
        {/if}
        {#if step !== 'ready'}
          <Button size="sm" variant="outline" bind:ref={stop} onclick={() => cancel()}>
            {step === 'connected' ? 'Disconnect' : 'Cancel'}
          </Button>
        {/if}
      </Layout>
      <Note live>
        {#if step === 'connected'}Connected
        {:else if step === 'connecting'}Connecting…
        {:else if step === 'creating'}Preparing code…
        {:else if error}{error}
        {:else if feedback}{feedback}
        {:else if step === 'exchange'}{operator
            ? 'Send the invite privately to the player, then paste their reply within three minutes.'
            : 'Send the reply privately to the operator. They have three minutes to connect.'}
        {/if}
      </Note>
    {/if}
  </Layout>
</div>
