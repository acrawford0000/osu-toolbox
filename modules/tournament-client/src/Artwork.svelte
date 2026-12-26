<script lang="ts">
  import { onDestroy } from 'svelte';
  import {
    Button,
    Checkbox,
    Field,
    FileButton,
    Layout,
    MediaControl,
    Note,
    Select,
    LabelValue,
  } from '@osu-toolbox/ui';
  import type { Board } from './match';
  import {
    choices,
    groups,
    motions,
    directions,
    gradients,
    cloneBranding,
    type Branding,
    type Book,
    type Screen,
    type Studio,
    type MapCard,
  } from './studio';
  import { imageFile } from './profiles';

  let {
    studio,
    board,
    tab,
    locked,
    brand,
    screen,
    book,
  }: {
    brand: Branding;
    screen: Screen;
    book: Book;
    locked: boolean;
    studio: Studio;
    board: Board;
    tab: string;
  } = $props();
  let editGradient = $state('0');
  const index = $derived(editGradient === '0' ? 0 : 1);
  const tint = $derived(screen.tint?.[index] ?? brand.gradients[index]);
  const shared = $derived(book.screens.filter((s) => !s.branding).length);
  const sharedTint = $derived(book.screens.filter((s) => !s.branding && !s.tint?.[index]).length);
  function resetTint() {
    if (screen.tint?.[index]) screen.tint[index] = gradients()[index];
    else brand.gradients[index] = gradients()[index];
  }
  let status = $state('');
  let chat = $state('');
  let current = $state('');
  let group = $state('NM');
  let title = $state('');
  let stats = $state('');
  let audio = $state.raw<HTMLAudioElement>();
  let playing = $state(false);
  let volume = $state(0.3);
  let audioMap = $state('');
  let activeMap = $state('');
  let pending = $state(false);
  let selected = $derived(studio.pool.find((m) => m.id === current));
  const formats = 'image/png,image/jpeg,image/webp';
  async function choose(file: File, set: (image: ImageBitmap) => void, wide = false) {
    pending = true;
    try {
      const image = await imageFile(file, wide);
      set(image);
      status = 'Artwork loaded.';
    } catch {
      status = 'Could not load this picture. Choose a smaller PNG, JPEG or WebP.';
    } finally {
      pending = false;
    }
  }
  function stop() {
    if (!audio) return;
    audio.pause();
    URL.revokeObjectURL(audio.src);
    audio.removeAttribute('src');
    audio = undefined;
    playing = false;
  }
  onDestroy(stop);
  function track(file: File) {
    if (!file.size || file.size > 64 * 1024 * 1024) {
      status = 'Choose an audio file up to 64 MB.';
      return;
    }
    stop();
    const player = new Audio(URL.createObjectURL(file));
    audio = player;
    audioMap = studio.song;
    player.volume = volume;
    player.onended = () => {
      if (audio === player) playing = false;
    };
    player.onerror = () => {
      if (audio === player) {
        status = 'Audio unavailable. Choose another file.';
        stop();
      }
    };
    status = 'Preview ready. Capture the app audio in OBS to include it.';
  }
  $effect(() => {
    if (locked && audio) {
      audio.pause();
      playing = false;
    }
  });
  async function toggle() {
    if (!audio) return;
    if (playing) {
      audio.pause();
      playing = false;
      return;
    }
    const player = audio;
    try {
      await player.play();
      if (audio === player) playing = true;
    } catch {
      if (audio === player) status = 'Could not play this file.';
    }
  }
  $effect(() => {
    if (audio && audioMap !== studio.song) stop();
  });
  $effect(() => {
    if (audio) audio.volume = volume;
  });
  function add() {
    if (!title.trim() || studio.pool.length >= 32) return;
    const id = crypto.randomUUID();
    const entry: MapCard = {
      id,
      group,
      title: title.trim().slice(0, 128),
      stats: stats.slice(0, 120),
      state: 'Available',
    };
    studio.pool = [...studio.pool, entry].sort(
      (a, b) => groups.indexOf(a.group) - groups.indexOf(b.group),
    );
    current = id;
    title = stats = '';
  }
  function selectMap(card: MapCard) {
    activeMap = card.id;
    studio.song = card.title;
    studio.stats = card.stats;
    studio.cover = card.cover;
    status = 'Selected for the stream. This does not change the in-game lobby.';
  }
</script>

{#snippet artwork(
  label: string,
  bitmap: ImageBitmap | undefined,
  set: (image?: ImageBitmap) => void,
  wide = false,
)}
  <Layout kind="row">
    <FileButton
      label={(bitmap ? 'Replace ' : 'Choose ') + label}
      accept={formats}
      disabled={pending}
      select={(file) => choose(file, set, wide)}
    />
    {#if bitmap}<Button size="sm" variant="ghost" onclick={() => set()}>Remove {label}</Button>{/if}
  </Layout>
{/snippet}
{#if tab === 'Branding' || tab === 'Gradients'}
  <Layout kind="between">
    <LabelValue>
      {screen.branding ? screen.name + ' only' : 'Shared branding · ' + shared + ' scenes'}
    </LabelValue>
    {#if screen.branding}
      <Button size="sm" variant="outline" onclick={() => (screen.branding = undefined)}>
        Use shared branding
      </Button>
    {:else}
      <Button
        size="sm"
        variant="outline"
        onclick={() => {
          const copied = cloneBranding(studio);
          for (const key of [0, 1] as const) {
            const local = screen.tint?.[key];
            if (local) copied.gradients[key] = { ...local };
          }
          screen.tint = undefined;
          screen.branding = copied;
        }}
      >
        Customize this scene
      </Button>
    {/if}
  </Layout>
{/if}
{#if tab === 'Gradients'}
  <Select
    label="Gradient layer"
    options={[
      { label: '1 · Base', value: '0' },
      { label: '2 · Overlay', value: '1' },
    ]}
    bind:value={editGradient}
  />
  <Layout kind="between">
    {#if !screen.branding || screen.tint?.[index]}
      <LabelValue>
        {screen.tint?.[index] || screen.branding
          ? screen.name + ' only'
          : 'Shared gradient · ' + sharedTint + ' scenes'}
      </LabelValue>{/if}
    {#if screen.tint?.[index]}
      <Button
        size="sm"
        variant="outline"
        onclick={() => {
          if (screen.tint) delete screen.tint[index];
        }}
      >
        {screen.branding ? 'Use scene branding' : 'Use shared gradient'}
      </Button>
    {:else if !screen.branding}
      <Button
        size="sm"
        variant="outline"
        onclick={() => {
          screen.tint ??= {};
          screen.tint[index] = { ...tint };
        }}
      >
        Customize this gradient
      </Button>
    {/if}
  </Layout>
  <Checkbox label="Enable gradient" bind:checked={tint.enabled} />
  <Layout kind="duo">
    <MediaControl label="Start color" compactColor bind:value={tint.from} />
    <MediaControl label="End color" compactColor bind:value={tint.to} />
  </Layout>
  <Select label="Direction" options={choices(directions)} bind:value={tint.direction} />
  <MediaControl label="Opacity" bind:value={tint.opacity} />
  <Checkbox label="Animate gradient" bind:checked={tint.animate} />
  <Note>
    The overlay blends over the base and background image. Reduced motion keeps both gradients
    still.
  </Note>
  <Button size="sm" variant="ghost" onclick={resetTint}>Reset gradient</Button>
{:else if tab === 'Branding'}
  <Select label="Background animation" options={choices(motions)} bind:value={brand.motion} />
  <Field label="Tournament name" bind:value={brand.title} clearable />
  <Field label="Round (optional)" bind:value={brand.round} clearable />
  {@render artwork('logo', brand.logo, (v) => (brand.logo = v))}
  {@render artwork('background', brand.background, (v) => (brand.background = v), true)}
  {#if brand.background}<MediaControl label="Background dim" bind:value={brand.dim} />{/if}
  {#each board.teams as team (team.id)}
    {@render artwork(team.name + ' badge', brand.flags[team.id], (v) => (brand.flags[team.id] = v))}
    <MediaControl
      label={team.name + ' color'}
      compactColor
      bind:value={
        () => brand.colors[team.id] || (team.id ? '#69cfff' : '#ff627a'),
        (v) => (brand.colors[team.id] = String(v))
      }
    />
  {/each}
  <Button variant="ghost" onclick={() => (brand.colors = ['', ''])}>Use theme colors</Button>
  <Checkbox label="Player names" bind:checked={brand.showNames} />
  <Checkbox label="Player PP when available" bind:checked={brand.showPP} />
{:else if tab === 'Song & chat'}
  <Field label="Song and difficulty" bind:value={studio.song} clearable />
  <Field label="Mapper and stats" bind:value={studio.stats} clearable />
  {@render artwork('song cover', studio.cover, (v) => (studio.cover = v))}
  <FileButton label="Choose local audio" accept="audio/*" select={track} />
  <Note>Preview plays on this device. Include app audio in OBS to broadcast it.</Note>
  <Field label="Lobby message" bind:value={chat} />
  <Layout kind="row">
    <Button
      size="sm"
      disabled={!chat.trim()}
      onclick={() => {
        studio.chat = [...studio.chat.slice(-4), chat.trim().slice(0, 180)];
        chat = '';
      }}
    >
      Add to preview
    </Button>
    <Button size="sm" variant="ghost" onclick={() => (studio.chat = [])}>Clear messages</Button>
  </Layout>
  <Note>These messages stay in your overlay. They are never sent to the lobby.</Note>
{:else if tab === 'Mappool'}
  <Layout kind="duo">
    <Select label="Group" options={choices(groups)} bind:value={group} />
    <Field label="Map and difficulty" bind:value={title} />
  </Layout>
  <Field label="Mapper or details" bind:value={stats} />
  <Button variant="secondary" onclick={add} disabled={!title.trim() || studio.pool.length >= 32}>
    Add map · {studio.pool.length}/32
  </Button>
  {#if studio.pool.length}
    <Select
      label="Pool map"
      bind:value={current}
      options={[
        { value: '', label: 'Select a map' },
        ...studio.pool.map((m) => ({ value: m.id, label: m.group + ' · ' + m.title })),
      ]}
    />
    {#if selected}
      {@const card = selected}
      <Field label="Edit map name" bind:value={card.title} />
      <Field label="Edit details" bind:value={card.stats} />
      <Select
        label="Map status"
        bind:value={card.state}
        options={['Available', 'Pick 1', 'Pick 2', 'Ban 1', 'Ban 2', 'Played'].map((value) => ({
          value,
          label: value.replace(
            / [12]$/,
            (n) => ' · ' + board.teams.find((t) => t.id === Number(n) - 1)?.name,
          ),
        }))}
      />
      <Layout kind="row">
        {#each board.teams as team (team.id)}
          <Button
            variant={card.state === 'Ban ' + (team.id + 1) ? 'secondary' : 'outline'}
            size="sm"
            onclick={() => (card.state = 'Ban ' + (team.id + 1))}
          >
            Ban · {team.name}
          </Button>
        {/each}
        <Button
          size="sm"
          variant={card.state === 'Played' ? 'secondary' : 'outline'}
          onclick={() => (card.state = 'Played')}
        >
          Played
        </Button>
        <Button size="sm" variant="ghost" onclick={() => (card.state = 'Available')}>
          Clear status
        </Button>
      </Layout>
      {@render artwork('map cover', card.cover, (v) => {
        card.cover = v;
        if (activeMap === card.id) studio.cover = v;
      })}
      <Layout kind="row">
        <Button disabled={!card.title.trim()} onclick={() => selectMap(card)}>Use on stream</Button>
        <Button
          variant="ghost"
          onclick={() => {
            studio.pool = studio.pool.filter((m) => m !== card);
            current = '';
          }}
        >
          Remove map
        </Button>
      </Layout>
    {/if}
    {#each studio.pool as map (map.id)}
      <Button
        size="sm"
        variant={current === map.id ? 'secondary' : 'ghost'}
        onclick={() => (current = map.id)}
      >
        {map.group} · {map.title.slice(0, 24)} · {map.state}
      </Button>
    {/each}
  {:else}<Note>Add maps in any order. The stream groups them by mod.</Note>{/if}
{/if}
{#if audio}
  <LabelValue>{audioMap || 'Local song'}</LabelValue>
  <Button size="sm" variant="outline" disabled={locked} onclick={toggle}>
    {playing ? 'Pause preview' : 'Play preview'}
  </Button>
  <MediaControl label="Song volume" bind:value={volume} />
  <Button variant="ghost" size="sm" onclick={stop}>Unload audio</Button>
{/if}
{#if status && ['Branding', 'Mappool', 'Song & chat'].includes(tab)}<Note live>{status}</Note>{/if}
