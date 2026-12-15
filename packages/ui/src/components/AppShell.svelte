<script lang="ts">
  import type { Snippet } from 'svelte';
  import ThemePicker from './ThemePicker.svelte';
  import mark from '../mark.svg';

  let {
    name = 'Toolbox',
    children,
    navigation,
    actions,
  }: {
    name?: string;
    children: Snippet;
    navigation?: Snippet;
    actions?: Snippet;
  } = $props();
</script>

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
<header class="border-b bg-card">
  <div
    class="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-4 px-5 py-4 sm:px-8"
  >
    <div class="flex items-center gap-2.5 text-lg font-semibold tracking-tight">
      <img src={mark} width="34" height="34" alt="" />
      <span>osu! {name}</span>
    </div>
    <div class="flex items-center gap-3">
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
<main
  id="main"
  tabindex="-1"
  class="mx-auto grid max-w-6xl gap-6 px-5 py-8 sm:px-8 sm:py-10 focus:outline-none"
>
  {@render children()}
</main>
