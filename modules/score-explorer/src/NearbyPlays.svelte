<script lang="ts">
  import { onMount } from 'svelte';
  import { defaultUsername } from '@osu-toolbox/api-bridge';
  import {
    Button,
    Icon,
    Layout,
    LabelValue,
    Note,
    PageHeader,
    Pager,
    Select,
    StateView,
    Table,
  } from '@osu-toolbox/ui';
  import { comparisonModes, scoreMods } from '@osu-toolbox/score-queries';
  import { acc, sources } from './play';
  import type { NearbyAward } from './model';
  import type { LibrarySession } from './library.svelte';
  import ScanStatus from './ScanStatus.svelte';

  let {
    award,
    change,
    session,
    starting,
    explore,
    librarySettings,
  }: {
    award: NearbyAward;
    change: (award: NearbyAward) => void;
    session: LibrarySession;
    starting: boolean;
    explore: () => void;
    librarySettings: () => void;
  } = $props();

  const options = ['5', '15', '30', '60', '180', '720'].map((value) => ({
    value,
    label:
      Number(value) < 60
        ? value + ' minutes'
        : Number(value) / 60 + (value === '60' ? ' hour' : ' hours'),
  }));
  const utc = (time: number) =>
    new Date(time)
      .toISOString()
      .replace('T', ' ')
      .replace(/(?:\.000)?Z$/, '');
  let player = $state<string | null>();
  let check = 0;
  async function verifyPlayer(background = false) {
    const id = ++check;
    if (!background) player = undefined;
    if (document.hidden) return;
    const name = await defaultUsername().catch(() => null);
    if (id === check) player = name;
  }
  onMount(() => {
    void verifyPlayer();
    // A sibling window can save a different player without a focus event.
    const timer = setInterval(() => {
      if (player !== undefined && !document.hidden) void verifyPlayer(true);
    }, 3000);
    return () => clearInterval(timer);
  });
  let verified = $derived(!!player && player === award.username);
  let center = $derived(Date.parse(award.earned));
  let radius = $derived(Number(award.minutes) * 60000);
  let view = $derived(session.current);
  let managed = $derived(view?.kind === 'managed' ? view : undefined);
  let request = $derived(
    verified && !starting && !session.busy && managed?.summary.count
      ? managed.client.request(
          'nearby',
          award.playerId,
          center - radius,
          center + radius,
          award.page,
        )
      : undefined,
  );
</script>

<svelte:window onfocus={() => void verifyPlayer()} />
<svelte:document onvisibilitychange={() => void verifyPlayer()} />

<Layout>
  <PageHeader
    title="Nearby plays"
    description="Candidates only. A medal can depend on several plays."
  >
    {#snippet actions()}
      <Button variant="outline" onclick={() => history.back()}>
        <Icon name="ArrowLeft" />Back to medal
      </Button>
    {/snippet}
  </PageHeader>
  {#if player === undefined}
    <StateView kind="loading" title="Checking default player…" />
  {:else if !verified}
    <StateView
      title="Nearby plays unavailable"
      description="Return to Medal Browser and choose an earned medal for your current default player."
    />
  {:else}
    {@render details()}
  {/if}
</Layout>

{#snippet details()}
  <Layout kind="review">
    <Layout kind="tight">
      <LabelValue size="large">{award.medal}</LabelValue>
      <LabelValue>{award.username} · osu! ID {award.playerId}</LabelValue>
      <LabelValue tone="muted">Earned {utc(center)} UTC</LabelValue>
    </Layout>
    <Select
      label="Time before and after"
      {options}
      bind:value={() => award.minutes, (minutes) => change({ ...award, minutes, page: 0 })}
    />
  </Layout>
  <Layout kind="tight">
    <LabelValue>UTC · {utc(center - radius)} – {utc(center + radius)}</LabelValue>
    <Note>
      Local history can infer account IDs from previous names. Plays without an account ID are
      excluded.
    </Note>
  </Layout>
  <ScanStatus {session} />
  {#if starting || session.busy}
    {#if !session.busy}<StateView kind="loading" title="Checking local history…" />{/if}
  {:else if session.choices.length}
    <StateView
      title="Choose your saved history"
      description="Select a history in Score Explorer, then return to this medal."
    >
      {#snippet action()}<Button onclick={explore}>Choose history</Button>{/snippet}
    </StateView>
  {:else if !managed || !managed.summary.count}
    <StateView
      title={view?.sample ? 'Sample scores are excluded' : 'No local scores open'}
      description="Open imported scores or scan your game folders in Library & settings."
    >
      {#snippet action()}
        <Layout kind="row">
          {#if !managed && session.desktop}<Button onclick={() => session.open('managed')}>
              Open imported scores
            </Button>{/if}
          <Button variant="outline" onclick={librarySettings}>Library & settings</Button>
        </Layout>
      {/snippet}
    </StateView>
  {:else if request}
    {#await request}
      <StateView kind="loading" title="Finding nearby plays…" />
    {:then result}
      {#if !result.known}
        <StateView
          title="No local plays assigned to this account"
          description="Check your imported installations or scan for newer scores. A matching username alone is insufficient."
        >
          {#snippet action()}<Button onclick={librarySettings}>Library & settings</Button>{/snippet}
        </StateView>
      {:else if !result.total}
        <StateView
          title="No plays in this interval"
          description="Try a wider time range or check your imported scores."
        >
          {#snippet action()}<Button onclick={librarySettings}>Library & settings</Button>{/snippet}
        </StateView>
      {:else}
        <Layout kind="tight">
          <Note live>
            {result.total} candidate {result.total === 1 ? 'play' : 'plays'} · Newest first
          </Note>
          <Layout kind="frame">
            <Table.Root density="compact" aria-label="Candidate plays">
              <Table.Header>
                <Table.Row>
                  <Table.Head scope="col">Beatmap</Table.Head>
                  <Table.Head scope="col">Played (UTC)</Table.Head>
                  <Table.Head scope="col">Accuracy</Table.Head>
                </Table.Row>
              </Table.Header>
              <Table.Body>
                {#each result.rows as score (score.id)}
                  <Table.Row>
                    <Table.Cell wrap>
                      <Layout kind="tight">
                        <strong>{score.artist} – {score.title} [{score.difficulty}]</strong>
                        <LabelValue tone="muted" size="small">
                          {score.player} · {sources(score)} · {comparisonModes[score.mode]} · {scoreMods(
                            score,
                          )}
                        </LabelValue>
                      </Layout>
                    </Table.Cell>
                    <Table.Cell wrap>{utc(Date.parse(score.date))}</Table.Cell>
                    <Table.Cell numeric>{acc(score.accuracy)}</Table.Cell>
                  </Table.Row>
                {/each}
              </Table.Body>
            </Table.Root>
          </Layout>
          <Pager
            page={result.page}
            size={result.size}
            total={result.total}
            noun="plays"
            change={async (page) => {
              change({ ...award, page });
              document.getElementById('main')?.focus();
              window.scrollTo(0, 0);
            }}
          />
        </Layout>
      {/if}
    {:catch}
      <StateView
        kind="error"
        title="Couldn’t read nearby plays"
        description="Reopen imported scores to retry."
      >
        {#snippet action()}<Button onclick={() => session.open('managed')}>
            Reopen imported scores
          </Button>{/snippet}
      </StateView>
    {/await}
  {/if}
{/snippet}
