<script lang="ts">
  import { onDestroy } from 'svelte';
  import { invoke, isTauri } from '@tauri-apps/api/core';
  import { Button, Layout, Note } from '@osu-toolbox/ui';
  import PlayerLink from './PlayerLink.svelte';
  import { playerSender } from './sender';

  const desktop = isTauri();
  let sender = $state.raw<ReturnType<typeof playerSender>>();
  let sharing = $state(false);
  let status = $state('');

  function paired(channel: RTCDataChannel | null) {
    sender?.stop();
    sender = undefined;
    status = '';
    if (!channel || !desktop) return;
    sender = playerSender(
      channel,
      (stable) => invoke<[number, number] | null>('spectator_cursor', { stable }),
      (message, active) => {
        sharing = active;
        status = message;
      },
    );
  }

  function stop() {
    sender?.stop();
  }
  onDestroy(stop);
</script>

<svelte:window onpagehide={stop} />

<Layout>
  <Note>
    Start tosu on this computer and pair with a trusted operator. Start sharing sends your map
    checksum, mode, mods, speed, client, play time, score, live PP and four gameplay buttons.
    Sharing pauses when tosu reports a pause or loss of focus and resumes when you return. Detection
    can lag briefly. Stop sharing before switching apps for privacy.
  </Note>
  <Note>
    osu!taiko uses buttons only. For osu!, the operator also sees your pointer on the playfield.
    Play fullscreen with a mouse on the primary display. Raw input, tablets and custom scaling can
    make the pointer inaccurate.
  </Note>
  {#if desktop}
    <PlayerLink role="player" label="Operator link" onchange={paired} />
  {:else}
    <Note>Open the desktop app on the player's computer to share play.</Note>
  {/if}
  <Layout kind="row">
    {#if sharing}
      <Button variant="destructive" onclick={stop}>Stop sharing</Button>
    {:else}
      <Button disabled={!sender} onclick={() => sender?.start()}>Start sharing</Button>
    {/if}
    <Note live>{status}</Note>
  </Layout>
</Layout>
