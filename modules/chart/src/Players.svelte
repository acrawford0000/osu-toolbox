<script lang="ts">
  import {
    Identity,
    Collection,
    Layout,
    Button,
    Panel,
    Field,
    Checkbox,
    Note,
    Dialog,
    Icon,
    PageHeader,
    Select,
    LabelValue,
  } from '@osu-toolbox/ui';
  import { Session, modes, type Page } from './session.svelte';
  import type { Mode, Player } from './desktop';
  let {
    session,
    visit,
    username = $bindable(null),
  }: {
    session: Session;
    visit: (page: Page) => void;
    username?: HTMLInputElement | null;
  } = $props();
  let name = $state('');
  let update = $state(false);
  function add(event: SubmitEvent) {
    event.preventDefault();
    const entry = name.trim();
    if (!entry || !session.desktop || session.sample) return;
    const mode = Number(session.defaultMode) as Mode;
    const record = update;
    void session.run((d) => d.add(entry, mode, record));
    name = '';
    username?.focus();
  }
  function information(p: Player) {
    if (p.status === 'loading') return 'Loading history…';
    const country = p.profile?.country || p.profile?.countryCode;
    return [
      country,
      p.snapshots.toLocaleString() + ' saved snapshot' + (p.snapshots === 1 ? '' : 's'),
    ]
      .filter(Boolean)
      .join(' · ');
  }
</script>

<PageHeader
  title="Players"
  description="Choose a game mode for each player. Changing the default only affects new players."
>
  {#snippet actions()}
    <Layout kind="row">
      {#if session.sample}
        <Button variant="outline" onclick={() => session.exitSample()}>Exit sample</Button>
      {:else if session.players.length}
        <Dialog
          trigger="Clear all"
          title="Clear all players?"
          description="Remove all players and cached histories from this comparison. Public osu!track observations stay unchanged."
          confirm="Clear all"
          destructive
          onconfirm={() => {
            session.range = undefined;
            void session.run((d) => d.clear());
          }}
        />
      {/if}
      <Button onclick={() => visit('chart')}><Icon name="ChartLine" />View chart</Button>
    </Layout>
  {/snippet}
</PageHeader>
{#if session.sample}
  <Note>These are fictional players. Exit the sample to compare real accounts.</Note>
{:else if session.desktop}
  <Panel title="Add player" icon="UserRoundPlus">
    <form onsubmit={add}>
      <Layout>
        <Layout kind="pair">
          <Field
            compact
            label="Username"
            placeholder="osu! username"
            bind:ref={username}
            bind:value={name}
          />
          <Layout kind="row">
            <Select
              compact
              label="New player mode"
              options={modes}
              bind:value={session.defaultMode}
            />
            <Button type="submit" disabled={!name.trim()}><Icon name="Plus" />Add player</Button>
          </Layout>
        </Layout>
        <Checkbox
          label="Update osu!track when adding a player"
          bind:checked={update}
          description="Request a public snapshot before reading saved history. If the update fails, saved history is still available."
        />
      </Layout>
    </form>
    {#if session.apiStatus === 'API disconnected' || session.apiStatus === 'API unavailable'}
      <Layout kind="between">
        <Note>Connect the shared osu! API to look up usernames.</Note>
        <Button variant="outline" onclick={() => visit('settings')}>
          <Icon name="Settings" />Open settings
        </Button>
      </Layout>
    {/if}
  </Panel>
{:else}
  <Note>Open the desktop app to look up real players. The sample is available offline.</Note>
{/if}
{#if session.pending}<Note live>Loading player information…</Note>{/if}
<Collection>
  {#each session.players as p (p.key)}
    {@const display = p.profile?.username ?? p.name}
    <Layout kind="frame">
      <Identity
        name={display}
        description={information(p)}
        avatar={p.profile?.avatarUrl}
        cover={p.profile?.coverUrl}
      />
      <Layout kind="inset">
        <Select
          label={'Game mode for ' + display}
          options={modes}
          bind:value={() => String(p.mode), (v) => session.changeMode(p, v)}
        />
        {#if p.message}
          <LabelValue size="small" tone={p.status === 'failed' ? 'negative' : 'muted'}>
            {p.message}
          </LabelValue>
        {:else if p.status === 'empty'}
          <Note>No observations saved in this mode.</Note>
        {/if}
        <Layout kind="between">
          {#if !session.sample}
            {#if p.status === 'failed' || p.status === 'cancelled'}
              <Button
                variant="outline"
                aria-label={'Retry ' + display}
                onclick={() => session.run((d) => d.retry(p.key))}
              >
                <Icon name="RefreshCw" />Retry
              </Button>
            {:else if p.profile}
              <Dialog
                trigger="Update"
                triggerLabel={'Update ' + display + ' on osu!track'}
                disabled={p.status === 'loading'}
                title={'Update ' + display + ' on osu!track?'}
                description={'Request a new public snapshot in ' +
                  modes[p.mode]!.label +
                  ' and reload saved history.'}
                icon="RefreshCw"
                confirm="Update osu!track"
                onconfirm={() => session.run((d) => d.update(p.key))}
              />
            {/if}
          {/if}
          <Button
            variant="ghost"
            aria-label={'Remove ' + display}
            onclick={() => session.remove(p.key)}
          >
            <Icon name="Trash2" />Remove
          </Button>
        </Layout>
      </Layout>
    </Layout>
  {/each}
</Collection>
