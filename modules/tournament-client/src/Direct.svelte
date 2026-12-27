<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Button, Field, LabelValue, Layout, Note, Select } from '@osu-toolbox/ui';
  import type { Skin, Viewer } from '@osu-toolbox/module-replay-viewer/spectator';
  import { Stream, type Approved } from './spectate';
  import type { Slot } from './stage';
  import PlayerLink from './PlayerLink.svelte';

  let {
    slots,
    names,
    viewer,
    locked,
  }: { slots: Slot[]; names: Map<string, string>; viewer: Viewer; locked: boolean } = $props();
  let approved = $state.raw<Approved>();
  export function song() {
    if (!approved) return '';
    const { artist, title, version } = approved.map;
    return artist + ' · ' + title + ' [' + version + ']';
  }
  let problem = $state('');
  let busy = $state(false);
  let disposed = false;
  let installed = $state<{ value: string; label: string }[]>([]);
  let skin = $state.raw<Skin>();
  let key = $state('');
  let skinMessage = $state('');
  let locate = $state('');
  let selected = $state('');
  const current = $derived(slots.find((s) => s.id === selected) ?? slots[0]!);
  const candidates = $derived([
    ...new Set(slots.map((s) => s.incoming).filter((h): h is string => !!h)),
  ]);

  function connect(slot: Slot, channel: RTCDataChannel | null) {
    slot.stream = slot.play = undefined;
    slot.status = slot.incoming = undefined;
    if (!channel) return;
    const receiver = new Stream();
    slot.stream = receiver;
    channel.onmessage = (e) => receiver.receive(e.data, performance.now());
  }
  export function paint() {
    const now = performance.now();
    for (const slot of slots) {
      const stream = slot.stream;
      if (!stream) continue;
      slot.incoming = stream.hash;
      try {
        const ready = stream.draw(now, approved, slots.length <= 4 ? 960 : 640);
        slot.play = ready ? stream : undefined;
        slot.status = !stream.hash
          ? 'Waiting for play'
          : ready
            ? 'Receiving · ' + stream.client
            : !approved
              ? 'Awaiting map approval'
              : approved.hash !== stream.hash
                ? 'Different beatmap'
                : 'Ruleset conversion unsupported';
      } catch {
        stream.clear();
        slot.play = undefined;
        slot.status = 'Could not render player';
      }
    }
  }
  async function approve(hash: string, manual = false) {
    const stream = slots.find((s) => s.incoming === hash)?.stream;
    if (!stream || locked || busy) return;
    busy = true;
    problem = '';
    try {
      const render = await import('@osu-toolbox/module-replay-viewer/spectator');
      const map = manual
        ? await viewer.locate(hash, stream.mode!, stream.mods)
        : await viewer.beatmap(hash);
      if (!map || disposed || locked) return;
      if (map.mode !== 0 && map.mode !== 1) {
        problem = 'Use a native standard or taiko difficulty.';
        return;
      }
      approved = { map, hash, render, skin: skin ?? render.builtins[0]! };
      locate = '';
      paint();
    } catch {
      problem =
        'Exact revision missing. Locate the matching .osu file or refresh your local library.';
      locate = hash;
    } finally {
      busy = false;
    }
  }
  async function list() {
    busy = true;
    try {
      const result = await viewer.installed();
      installed = result.skins.map((s) => ({ value: s.id, label: s.name + ' · ' + s.source }));
      skinMessage = installed.length ? '' : 'No skins found. Check your game installations.';
    } catch {
      skinMessage = 'Could not read installed skins.';
    } finally {
      busy = false;
    }
  }
  async function choose(value: string) {
    if (busy || locked) return;
    busy = true;
    skinMessage = '';
    try {
      const render = await import('@osu-toolbox/module-replay-viewer/spectator');
      let next = render.builtins[0]!;
      if (value) {
        const files = await viewer.installedSkin(value);
        if (disposed || locked) return;
        const context = new AudioContext();
        try {
          next = await render.parseSkin(files, context, undefined, 'playfield');
        } finally {
          await context.close();
        }
      }
      if (disposed || locked) return;
      skin = next;
      key = value;
      if (approved) approved = { ...approved, skin: next };
    } catch {
      skinMessage = 'Could not load this skin. The previous skin is still active.';
    } finally {
      busy = false;
    }
  }
  onDestroy(() => {
    disposed = true;
  });
</script>

<Layout kind="stack">
  <LabelValue>Direct spectating</LabelValue>
  <Note>
    Use the same LAN or VPN. Exchange codes privately with trusted players. Codes include network
    details. Players choose Share play and run tosu alongside osu!.
  </Note>
  <Select
    label="Player slot"
    options={slots.map((s) => ({
      value: s.id,
      label: [names.get(s.id), s.name, s.status].filter(Boolean).join(' · '),
    }))}
    bind:value={() => current.id, (v) => (selected = v)}
  />
  {#each slots as slot (slot.id)}
    <div hidden={slot !== current}>
      <Layout kind="tight">
        <Field label={names.get(slot.id) + ' name'} bind:value={slot.name} disabled={locked} />
        <PlayerLink
          role="operator"
          label={names.get(slot.id) + ' link'}
          onchange={(channel) => connect(slot, channel)}
        />
        {#if slot.status}<Note live>{slot.status}</Note>{/if}
      </Layout>
    </div>
  {/each}
  {#if approved}<LabelValue>
      {approved.map.artist} · {approved.map.title} [{approved.map.version}]
    </LabelValue>{/if}
  {#each candidates.filter((h) => h !== approved?.hash) as hash (hash)}
    <Note>Incoming map · {hash}</Note>
    <Layout kind="row">
      <Button disabled={locked || busy} onclick={() => approve(hash)}>Load local map</Button>
      {#if locate === hash}<Button
          variant="outline"
          disabled={locked || busy}
          onclick={() => approve(hash, true)}
        >
          Locate difficulty
        </Button>{/if}
    </Layout>
  {/each}
  {#if problem}<Note live>{problem}</Note>{/if}
  <Note>
    Only matching standard or taiko maps appear. Combined scores require all players. Take gameplay
    off air before changing the map or skin.
  </Note>
  {#if installed.length}
    <Select
      label="Shared playfield skin"
      options={[{ value: '', label: 'Toolbox default' }, ...installed]}
      disabled={locked || busy}
      bind:value={() => key, choose}
    />
  {:else}
    <Button variant="outline" disabled={busy || locked} onclick={list}>
      Browse installed skins
    </Button>
  {/if}
  {#if skinMessage}<Note live>{skinMessage}</Note>{/if}
</Layout>
