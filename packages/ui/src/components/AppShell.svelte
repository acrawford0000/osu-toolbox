<script lang="ts" module>
  import { createContext, type Snippet as ShellSnippet } from 'svelte';
  const [getNotice, setNotice, hasNotice] = createContext<ShellSnippet>();
  export { setNotice as setShellNotice };
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import AudioPlayer from './AudioPlayer.svelte';
  import { playback } from './playback.svelte';
  import ThemePicker from './ThemePicker.svelte';
  import Brand from './Brand.svelte';
  import Icon from './Icon.svelte';
  import RailItem, { setCloseDrawer, type RailAction } from './RailItem.svelte';
  import { Button } from './ui/button';
  import * as Modal from './ui/dialog';

  let {
    name = 'Toolbox',
    children,
    navigation,
    actions,
    rail,
    footer,
    backToToolbox,
    settings,
    launcher = false,
    showPlayer = false,
  }: {
    name?: string;
    children: Snippet;
    navigation?: Snippet;
    actions?: Snippet;
    rail?: Snippet;
    footer?: Snippet;
    backToToolbox?: string;
    settings?: RailAction & { current: boolean; label?: string };
    launcher?: boolean;
    showPlayer?: boolean;
  } = $props();

  const notice = hasNotice() ? getNotice() : undefined;
  const desktopWidth = 1200;
  const desktop = new MediaQuery(`min-width: ${desktopWidth}px`);
  const shortWindow = new MediaQuery('max-height: 915px');
  let drawerOpen = $state(false);
  let drawer = $state<HTMLDivElement | null>(null);
  let navigated = false;
  let placingPlayer = false;
  let playerVisible = $derived(showPlayer || !!playback.library || !!playback.track);
  let compactRail = $derived(desktop.current && shortWindow.current && playerVisible);

  function placePlayer(floating: boolean) {
    if (desktop.current) return;
    placingPlayer = true;
    drawerOpen = !floating;
  }

  function focusPlayer(event: Event) {
    if (!placingPlayer) return false;
    placingPlayer = false;
    event.preventDefault();
    document.querySelector<HTMLElement>('[data-player-placement]')?.focus();
    return true;
  }

  function closeDrawer() {
    if (!drawerOpen) return;
    navigated = true;
    drawerOpen = false;
  }

  setCloseDrawer(closeDrawer);

  function returnFocus(event: Event) {
    if (focusPlayer(event) || !navigated) return;
    navigated = false;
    event.preventDefault();
    document.getElementById('main')?.focus({ preventScroll: true });
  }
</script>

<svelte:window
  onresize={() => {
    if (window.innerWidth >= desktopWidth) {
      placingPlayer = false;
      drawerOpen = false;
    }
  }}
/>

{#snippet back()}
  {#if backToToolbox}
    <Button href={backToToolbox} variant="outline" size="sm" onclick={closeDrawer}>
      <Icon name="ArrowLeft" />Back to Toolbox
    </Button>
  {/if}
{/snippet}

{#snippet sidebar()}
  <div class="grid gap-2.5">
    <div
      class={[
        'flex min-h-13 items-center pl-1 wrap-anywhere [&>div]:text-[17px] [&>div]:font-bold [&>div]:tracking-tighter',
        !desktop.current && 'pr-8',
      ]}
    >
      <Brand {name} />
    </div>
    {@render back()}
    {#if desktop.current && actions}
      <div class="flex flex-wrap items-center gap-2 px-1">{@render actions()}</div>
    {/if}
  </div>
  <nav
    aria-label="Sections"
    class={[
      'grid grid-cols-1',
      compactRail ? 'gap-4 [&_[data-rail-item]]:min-h-8.5 [&_[data-rail-item]]:py-1.5' : 'gap-7.5',
      desktop.current && playerVisible && '-m-1.5 min-h-24 content-start overflow-y-auto p-1.5',
    ]}
  >
    {@render rail?.()}
  </nav>
  <div class="mt-auto grid shrink-0 grid-cols-1 gap-3">
    {#if playerVisible && !playback.floating}
      <AudioPlayer onplace={placePlayer} />
    {/if}
    {@render footer?.()}
    {#if settings}
      <RailItem icon="Settings" {...settings}>{settings.label ?? 'Settings'}</RailItem>
    {/if}
    <div
      class="[&_button]:w-full [&_button]:justify-start [&_button]:px-3 [&_button>svg]:ml-auto [&_button>svg]:text-primary"
    >
      <ThemePicker />
    </div>
  </div>
{/snippet}

<a
  class="sr-only focus:not-sr-only focus:absolute focus:z-50 focus:top-2 focus:left-2 focus:bg-card focus:p-3"
  href="#main"
  onclick={(event) => {
    event.preventDefault();
    const main = document.getElementById('main');
    main?.focus({ preventScroll: true });
    main?.scrollIntoView({ block: 'nearest' });
  }}
>
  Skip to content
</a>
{#if rail}
  {#if launcher && desktop.current}
    <header
      class="flex items-center gap-4 border-b bg-sidebar px-6 py-2 text-sidebar-foreground min-h-16"
    >
      <Brand {name} />
      <nav aria-label="Sections" class="border-l pl-3">{@render rail()}</nav>
      <div class="ml-auto flex min-w-0 items-center gap-2">
        {#if playerVisible && !playback.floating}
          <AudioPlayer horizontal onplace={placePlayer} />
        {/if}
        {@render actions?.()}
        {#if settings}
          <div class="shrink-0">
            <RailItem icon="Settings" {...settings}>{settings.label ?? 'Settings'}</RailItem>
          </div>
        {/if}
        <ThemePicker />
      </div>
    </header>
  {:else if desktop.current}
    <header
      class={[
        'fixed inset-y-0 left-0 flex w-58 flex-col overflow-y-auto overscroll-contain border-r border-sidebar-border bg-sidebar px-3.5 py-4 text-sidebar-foreground',
        compactRail ? 'gap-4' : 'gap-7.5',
      ]}
    >
      {@render sidebar()}
    </header>
  {:else}
    <header
      class="flex flex-wrap items-center gap-3 border-b bg-sidebar px-3 py-2.5 text-sidebar-foreground sm:px-6"
    >
      <Modal.Root bind:open={drawerOpen}>
        <Modal.Trigger>
          {#snippet child({ props })}
            <Button variant="ghost" size="icon-sm" aria-label="Open navigation" {...props}>
              <Icon name="Menu" size={20} />
            </Button>
          {/snippet}
        </Modal.Trigger>
        <!-- Keep the system color-scheme subscription and active media controls mounted. -->
        <Modal.Content
          bind:ref={drawer}
          forceMount
          preventScroll={false}
          onOpenAutoFocus={(event) => {
            if (!focusPlayer(event)) drawer?.scrollTo(0, 0);
          }}
          onCloseAutoFocus={returnFocus}
          class="top-0 left-0 flex h-dvh max-h-dvh w-68 max-w-full translate-x-0 translate-y-0 flex-col gap-6 overscroll-contain rounded-none border-r border-sidebar-border bg-sidebar p-3.5 text-sidebar-foreground data-[state=closed]:hidden"
        >
          <Modal.Title class="sr-only">Navigation</Modal.Title>
          <Modal.Description class="sr-only">
            Choose a section or change the theme.
          </Modal.Description>
          {@render sidebar()}
        </Modal.Content>
      </Modal.Root>
      <div class="min-w-0 flex-1 basis-40 wrap-anywhere [&>div]:text-base"><Brand {name} /></div>
      {@render back()}
      {@render actions?.()}
    </header>
  {/if}
{:else}
  <header class="border-b bg-card">
    <div
      class="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-4 px-5 py-4 sm:px-8"
    >
      <Brand {name} />
      <div class="flex flex-wrap items-center gap-3">
        {@render actions?.()}
        <ThemePicker />
      </div>
    </div>
    {#if navigation}
      <nav
        aria-label="Sections"
        class="mx-auto flex max-w-6xl gap-5 px-5 sm:gap-7 sm:px-8 overflow-x-auto"
      >
        {@render navigation()}
      </nav>
    {/if}
  </header>
{/if}
{#if rail && playerVisible && playback.floating}
  <AudioPlayer onplace={placePlayer} />
{/if}
<main
  id="main"
  tabindex="-1"
  class={launcher
    ? 'grid min-w-0 grid-cols-1 focus:outline-none'
    : rail
      ? ['grid min-w-0 grid-cols-1 gap-4 p-3 focus:outline-none sm:p-6', desktop.current && 'ml-58']
      : 'mx-auto grid grid-cols-1 max-w-6xl gap-6 px-5 py-8 sm:px-8 sm:py-10 focus:outline-none'}
>
  {@render notice?.()}
  {@render children()}
</main>
