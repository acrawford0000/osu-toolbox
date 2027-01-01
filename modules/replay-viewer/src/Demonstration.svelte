<script lang="ts">
  import {
    Button,
    Checkbox,
    Icon,
    Layout,
    Modal,
    Note,
    SearchField,
    LabelValue,
  } from '@osu-toolbox/ui';
  import { onDestroy, tick } from 'svelte';
  import { demoPlays, discover, type DemoTrack } from './demonstration';
  import { modes } from './review';
  import { message } from './player.svelte';
  import { offsetText, type Session } from './session.svelte';
  let { session: s }: { session: Session } = $props();
  let open = $state(false);
  let query = $state('');
  let busy = $state(false);
  let launching = $state(false);
  let status = $state('');
  let unknown = $state(0);
  let tracks = $state.raw<DemoTrack[]>([]);
  let auto = $state<boolean[]>([]);
  let input = $state<HTMLInputElement | null>(null);
  let request = 0;
  function reset() {
    request++;
    busy = false;
    launching = false;
    status = '';
    unknown = 0;
    tracks = [];
    auto = [];
  }
  onDestroy(() => {
    request++;
  });
  async function find() {
    reset();
    const token = request;
    busy = true;
    status = 'Checking the local beatmap library…';
    try {
      const found = await discover(
        s.links.viewer,
        query,
        () => request === token,
        (n, skipped) => {
          unknown = skipped;
          status = 'Checked ' + n + ' local difficulties. Looking for matching audio…';
        },
      );
      if (token !== request) return;
      tracks = found;
      auto = found.map((t) => !t.recording);
      status = '';
    } catch (e) {
      if (token === request) status = message(e);
    } finally {
      if (token === request) busy = false;
    }
  }
  async function launch() {
    const token = request;
    launching = true;
    status = 'Connecting three linked windows…';
    try {
      await s.demonstrate(demoPlays(tracks, auto), () => token === request && open);
    } catch (e) {
      if (token === request) status = message(e);
    } finally {
      if (token === request) launching = false;
    }
  }
</script>

<Button
  variant="outline"
  disabled={s.p.pending || s.busy}
  onclick={async () => {
    reset();
    open = true;
    await tick();
    input?.focus();
  }}
>
  <Icon name="Layers" />Four-mode demo
</Button>
<Modal
  title="Four-mode demo"
  description="Find one song with four native difficulties across your local stable and lazer installations. Leave the search blank to check all songs."
  bind:open={
    () => open,
    (v) => {
      open = v;
      if (!v) reset();
    }
  }
>
  <Layout kind="inset">
    <Layout kind="field-action">
      <SearchField
        label="Song or artist"
        placeholder="All installed songs"
        bind:ref={input}
        disabled={busy || launching}
        bind:value={
          () => query,
          (v) => {
            query = v;
            reset();
          }
        }
      />
      <Button disabled={busy || launching} onclick={find}><Icon name="Search" />Find song</Button>
    </Layout>
    <Note>Base comparisons such as stars&gt;5 apply to each of the four native difficulties.</Note>
    {#if unknown}
      <Note live>
        {unknown.toLocaleString()} skipped for missing base values. In Beatmap Explorer, choose Filters
        → Index base difficulty.
      </Note>
    {/if}
    {#if tracks[0]}
      <strong>{tracks[0].choice.artist} – {tracks[0].choice.title}</strong>
      {#each tracks as t, i (t.choice.revision)}
        <Layout kind="list-row">
          <Layout kind="tight">
            <LabelValue>
              {String.fromCharCode(65 + i)} · {modes[i]} · {t.choice.difficulty}
            </LabelValue>
            <Note>
              {i === 0
                ? 'Main audio'
                : (t.same ? 'Identical audio' : 'Waveform match') + ' · ' + offsetText(t.shift)}
            </Note>
          </Layout>
          <Layout kind="tight">
            {#if t.recording}
              <Note>{t.recording.player} · osu!{t.client}</Note>
              <Checkbox
                label={'Use Auto for ' + modes[i]}
                disabled={launching}
                bind:checked={auto[i]}
              />
            {:else}<Note>
                Auto · {t.unavailable ? 'Recording lookup incomplete' : 'No usable recording found'}
              </Note>{/if}
          </Layout>
        </Layout>
      {/each}
      <Note>
        Standard sets the clock. Opening replaces the current comparison. Each other mode opens in
        its own muted window.
      </Note>
      {#if s.links.available < 3 && !launching}<Note live>
          Free three preview slots to continue.
        </Note>{/if}
    {/if}
    {#if status}<Note live>{status}</Note>{/if}
  </Layout>
  {#snippet actions()}
    <Button
      variant="outline"
      onclick={() => {
        reset();
        open = false;
      }}
    >
      Cancel
    </Button>
    {#if tracks.length}<Button
        disabled={launching || s.links.available < 3 || !s.links.viewer.popout}
        onclick={launch}
      >
        Open synchronized windows
      </Button>{/if}
  {/snippet}
</Modal>
