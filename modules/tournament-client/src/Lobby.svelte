<script lang="ts">
  import { tick } from 'svelte';
  import { Panel, Button, Layout, Note, Field, Select } from '@osu-toolbox/ui';
  import StableDesk from './StableDesk.svelte';
  import StableLookup from './StableLookup.svelte';
  import LazerDesk from './LazerDesk.svelte';
  import { roomId, type Roster } from './lobby';
  import type { Pair } from './match';

  let {
    onapply,
    pool,
    onshare,
    sharing,
    started,
  }: {
    pool: import('./studio').MapCard[];
    onapply: (roster: Roster, teams: Pair<string>, room: number) => Promise<boolean>;
    onshare: () => void;
    sharing: boolean;
    started: boolean;
  } = $props();
  let expanded = $state(false);
  let locked = $state(false);
  let value = $state('');
  let client = $state('stable');
  let failure = $state('');
  let notice = $state('');
  let advanced = $state(false);
  let field = $state<HTMLInputElement | null>(null);
  let section = $state<HTMLElement>();
  let collapse = $state<HTMLButtonElement | null>(null);
  const lazer = $derived(client === 'lazer');
  const id = $derived(roomId(value, lazer));
  const options = [
    { label: 'osu!stable · osu!tourney', value: 'stable' },
    { label: 'osu!lazer', value: 'lazer' },
  ];
  export async function open() {
    expanded = true;
    await tick();
    (locked ? section : field)?.focus({ preventScroll: true });
    section?.scrollIntoView({ block: 'start' });
  }
  async function apply(
    roster: Roster,
    teams: Pair<string> = lazer ? ['Red', 'Blue'] : ['Blue', 'Red'],
  ) {
    const changed = await onapply(roster, teams, id);
    notice = changed
      ? 'Check the spectator window and team names before going live.'
      : 'Stop capture, disconnect scores, switch Source to a window and clear live output before replacing players.';
    if (changed) expanded = false;
    return changed;
  }
</script>

<Panel title="Multiplayer lobby" icon="Users" compact>
  {#snippet action()}
    <Layout kind="row">
      {#if locked}<Note>
          Referee · room {id} · Leaving Tournament Client ends this session
        </Note>{/if}
      <Button
        bind:ref={collapse}
        variant={expanded ? 'outline' : 'secondary'}
        aria-expanded={expanded}
        onclick={() => {
          if (expanded) {
            expanded = false;
            collapse?.focus();
          } else void open();
        }}
      >
        {expanded ? 'Hide lobby' : 'Open lobby'}
      </Button>
    </Layout>
  {/snippet}
  {#if failure}<Note live>{failure}</Note>{/if}
  {#if notice}<Note live>{notice}</Note>{/if}
  <section hidden={!expanded} tabindex="-1" bind:this={section} aria-label="Lobby controls">
    <Layout kind="stack">
      <Layout kind="duo">
        <Select
          label="Game client"
          {options}
          disabled={locked}
          bind:value={
            () => client,
            (v) => {
              client = v;
              value = notice = failure = '';
            }
          }
        />
        <Field
          label="Lobby ID or URL"
          disabled={locked}
          bind:ref={field}
          bind:value={
            () => value,
            (v) => {
              value = v;
              notice = failure = '';
            }
          }
        />
      </Layout>
      {#if id}
        <Layout kind="between">
          <Note>
            {lazer ? 'Lazer room' : 'Stable match'}
            {id} · {started
              ? 'Importing replaces player slots only. Team names and results stay in place.'
              : 'Start with your format and team names, or the default team colours.'}
          </Note>
          {#if !started}
            <Button variant="outline" onclick={() => apply([[''], ['']])}>
              Start without roster
            </Button>
          {/if}
        </Layout>
        {#key client + '-' + id}
          {#if lazer}
            <LazerDesk
              {pool}
              roomId={id}
              bind:locked
              onfailure={(msg) => (failure = msg)}
              onroster={apply}
            />
          {:else}
            <StableLookup roomId={id} onroster={apply} />
            <StableDesk {pool} room={String(id)} onroster={apply} />
          {/if}
        {/key}
      {:else}
        <Note>
          {value
            ? 'Enter a valid ' + (lazer ? 'lazer room' : 'stable match') + ' ID or osu.ppy.sh URL.'
            : 'Paste a ' +
              (lazer ? 'multiplayer room' : 'match history') +
              ' link or enter its number. Only the broadcaster runs Toolbox and the official spectator client.'}
        </Note>
      {/if}
      <Layout kind="row">
        <Button variant="ghost" aria-expanded={advanced} onclick={() => (advanced = !advanced)}>
          Experimental player links
        </Button>
        {#if advanced}
          <Button variant="outline" onclick={onshare}>
            {sharing ? 'Close sharing' : 'Share play'}
          </Button>
          <Note>
            Private network pairing requires software on each player PC. For regular tournaments,
            use the official spectator above.
          </Note>
        {/if}
      </Layout>
    </Layout>
  </section>
</Panel>
