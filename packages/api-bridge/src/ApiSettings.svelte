<script lang="ts">
  let { focusUsername = false }: { focusUsername?: boolean } = $props();
  import { onMount, tick } from 'svelte';
  import { Badge, Button, Dialog, Field, Icon, Layout, Note, Panel } from '@osu-toolbox/ui';
  import UsernameSettings from './UsernameSettings.svelte';
  import { api, type ConnectionState } from './api';

  type Operation = 'status' | 'connect' | 'disconnect' | 'forget' | 'register';
  let connection = $state.raw<ConnectionState>();
  let pending = $state<Operation>();
  let clientId = $state('');
  let secret = $state('');
  let error = $state('');
  let notice = $state('');
  let forgetOpen = $state(false);
  let idField = $state<HTMLInputElement | null>(null);
  let secretField = $state<HTMLInputElement | null>(null);
  let submitted = $state(false);

  let busy = $derived(!!pending);
  let fieldsDisabled = $derived(!connection || (busy && pending !== 'status'));
  let savedId = $derived(connection?.saved && connection.clientId === clientId.trim());
  let reuse = $derived(savedId && !secret.trim());
  let invalidId = $derived(!/^\d{1,20}$/.test(clientId.trim()) || Number(clientId) === 0);
  let missingSecret = $derived(!savedId && !secret.trim());
  let submitLabel = $derived(
    reuse
      ? connection?.connected
        ? 'Check connection'
        : 'Reconnect'
      : connection?.saved
        ? 'Replace connection'
        : 'Connect',
  );

  onMount(() => {
    void refresh();
  });

  // Focus only reads local metadata. Keep an unfinished edit when switching to the browser.
  async function refresh() {
    if (!api || busy) return;
    pending = 'status';
    try {
      const state = await api.status();
      if (
        state.clientId !== connection?.clientId ||
        state.enabled !== connection?.enabled ||
        state.connected !== connection?.connected
      ) {
        if (!secret && (!clientId || clientId === connection?.clientId)) clientId = state.clientId;
        forgetOpen = false;
        error = state.message;
        notice = '';
      }
      connection = state;
    } catch (reason) {
      connection = undefined;
      secret = '';
      notice = '';
      error = typeof reason === 'string' ? reason : 'Could not check secure storage. Try again.';
    } finally {
      pending = undefined;
    }
  }

  async function run(action: Exclude<Operation, 'status'>) {
    if (!api || busy) return;
    notice = '';
    error = '';
    if (action === 'connect' && (invalidId || missingSecret)) {
      submitted = true;
      secret = '';
      await tick();
      (invalidId ? idField : secretField)?.focus();
      return;
    }

    submitted = false;
    pending = action;
    try {
      if (action === 'register') {
        await api.register();
        notice = 'Enter the client ID and secret from your osu! OAuth application.';
        return;
      }
      const request =
        action === 'connect'
          ? reuse && connection?.enabled
            ? api.restore()
            : api.connect(clientId.trim(), secret)
          : api[action]();
      secret = '';
      connection = await request;
      clientId = connection.clientId;
      error = connection.message;
      if (!error) {
        if (action === 'forget') notice = 'Removed the saved connection for all Toolbox programs.';
        else if (action === 'disconnect')
          notice = 'Disconnected all Toolbox programs. The client is still saved.';
        else if (connection.connected) notice = 'Connected to the osu! API.';
        else notice = 'Disconnected. Choose Reconnect to enable the saved client.';
      }
    } catch (reason) {
      secret = '';
      // A failed global change can still suspend this host. Recheck before claiming it is connected.
      if (action === 'disconnect' || action === 'forget') connection = undefined;
      // Native commands return redacted messages. Never display arbitrary exception objects.
      error = typeof reason === 'string' ? reason : 'The connection request failed. Try again.';
    } finally {
      pending = undefined;
    }
    if (action === 'connect' && error) {
      await tick();
      secretField?.focus();
    }
  }
</script>

<svelte:window onfocus={refresh} />

{#snippet forget()}
  <Dialog
    trigger="Forget connection"
    variant="destructive"
    bind:open={forgetOpen}
    disabled={busy}
    title="Forget the shared osu! connection?"
    description="This removes the saved client ID and secret from this device for all Toolbox programs. You’ll need both to reconnect. The application stays registered with osu!."
    confirm="Forget for all"
    destructive
    onconfirm={() => run('forget')}
  />
{/snippet}

<Layout kind="frame">
  {#if api}<UsernameSettings {focusUsername} />{/if}

  <Panel compact joined title="osu! API connection" icon="KeyRound">
    {#snippet action()}
      {#if connection}
        <Badge variant={connection.connected ? 'success' : 'secondary'}>
          {connection.connected
            ? 'Connected'
            : connection.enabled
              ? 'Enabled'
              : connection.saved
                ? 'Disconnected'
                : 'Not set up'}
        </Badge>
      {/if}
    {/snippet}
    <Note>
      Toolbox and standalone programs share one optional osu! OAuth client in secure storage. Local
      scores work offline.
    </Note>
    {#if !api}
      <Note>Open the desktop app to manage this connection.</Note>
    {:else}
      <!-- Reserve the form during the initial status read so returning to Settings restores scroll. -->
      {#if connection || pending === 'status'}
        <form
          autocomplete="off"
          onsubmit={(event) => {
            event.preventDefault();
            void run('connect');
          }}
        >
          <Layout>
            <Layout kind="grid">
              <Field
                label="Client ID"
                bind:ref={idField}
                bind:value={clientId}
                disabled={fieldsDisabled}
                error={submitted && invalidId ? 'Enter a positive numeric client ID.' : undefined}
              />
              <Field
                label="Client secret"
                type="password"
                bind:ref={secretField}
                bind:value={secret}
                disabled={fieldsDisabled}
                placeholder={savedId ? 'Leave blank to use the saved secret' : undefined}
                error={submitted && missingSecret
                  ? 'Enter the secret for this client ID.'
                  : undefined}
              />
            </Layout>
            {#if connection?.saved}
              <Note>
                Saved client {connection.clientId}. Changing or disconnecting it affects all Toolbox
                programs. Leave the secret blank to reuse it with the same client ID.
              </Note>
            {/if}
            <Layout kind="between">
              <Layout kind="row">
                <Button type="submit" disabled={busy}>
                  {pending === 'connect' ? 'Connecting…' : submitLabel}
                </Button>
                <Button variant="outline" disabled={busy} onclick={() => run('register')}>
                  Register app <Icon name="ExternalLink" size={14} />
                </Button>
              </Layout>
              {#if connection?.saved}
                <Layout kind="row">
                  {#if connection.enabled}
                    <Button variant="outline" disabled={busy} onclick={() => run('disconnect')}>
                      Disconnect
                    </Button>
                  {/if}
                  {@render forget()}
                </Layout>
              {/if}
            </Layout>
          </Layout>
        </form>
      {/if}
      {#if error}
        <div role="alert"><Note>{error}</Note></div>
      {:else if notice || (busy && (!connection || pending !== 'status'))}
        <Note live>
          {pending === 'status' ? 'Checking saved connection…' : pending ? 'Working…' : notice}
        </Note>
      {/if}
      {#if !connection && error}
        <Layout kind="row">
          <Button variant="outline" disabled={busy} onclick={refresh}>Try again</Button>
          {@render forget()}
        </Layout>
      {/if}
    {/if}
  </Panel>
</Layout>
