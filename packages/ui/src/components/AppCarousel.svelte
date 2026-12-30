<script lang="ts">
  import { tick } from 'svelte';
  import { prefersReducedMotion } from 'svelte/motion';
  import { activePalette } from '../theme';
  import { matchWords } from '../search';
  import type { HomeApp } from '../home';
  import ToolIllustration from './ToolIllustration.svelte';
  import SearchField from './SearchField.svelte';
  import Icon from './Icon.svelte';
  import StateView from './StateView.svelte';
  import { Button } from './ui/button';
  import * as Modal from './ui/dialog';

  let {
    apps,
    query = $bindable(''),
    selection = $bindable(''),
    favoritesOnly = $bindable(false),
    alphabetical = $bindable(false),
    favorites,
    onfavorites,
    previewRoot,
  }: {
    apps: HomeApp[];
    query?: string;
    selection?: string;
    favoritesOnly?: boolean;
    alphabetical?: boolean;
    favorites: string[];
    onfavorites: (ids: string[]) => void;
    previewRoot?: string;
  } = $props();

  let search = $state<HTMLInputElement | null>(null);
  const reelId = $props.id();
  let zoom = $state(false);
  let failed = $state('');
  let filtered = $derived.by(() => {
    const matches = matchWords(query);
    const results = apps.filter(
      (app) =>
        (!favoritesOnly || favorites.includes(app.id)) &&
        matches([app.title, app.group, app.description, app.caption].join(' ')),
    );
    if (alphabetical) results.sort((a, b) => a.title.localeCompare(b.title));
    return results;
  });
  let index = $derived(
    Math.max(
      0,
      filtered.findIndex((app) => app.id === selection),
    ),
  );
  let active = $derived(filtered[index]);
  let preview = $derived(
    active && previewRoot ? previewRoot + '/' + active.id + '-' + $activePalette + '.webp' : '',
  );
  let displayed = $state('');
  let previous = $state('');
  let backdrop = $derived(displayed === preview ? previous : displayed);
  let pinned = $derived(!!active && favorites.includes(active.id));

  function reveal(image: Element) {
    const src = image.getAttribute('src');
    if (!image.isConnected || !src || src !== preview || displayed === src) return;
    previous = displayed;
    displayed = src;
    if (previous && !prefersReducedMotion.current) {
      image.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 155, easing: 'ease-out' });
    }
  }

  let movement: 'step' | 'wrap-up' | 'wrap-down' | undefined;
  let firstClick: { id: string; x: number; y: number; time: number } | undefined;

  function previewRow(event: MouseEvent, i: number) {
    if (event.detail) {
      firstClick = {
        id: filtered[i]!.id,
        x: event.clientX,
        y: event.clientY,
        time: event.timeStamp,
      };
    }
    void select(i, true);
  }

  function center(current: number, activeId: string | undefined) {
    return (list: HTMLDivElement) => {
      const strip = list.firstElementChild as HTMLElement;
      const row = strip.children[current] as HTMLElement | undefined;
      if (!row || !activeId) return;
      const direction = movement;
      movement = undefined;
      const centerTop = () => row.offsetTop - (list.clientHeight - row.offsetHeight) / 2;
      let target = centerTop();
      // Commit the scroll position once. Animate the visual delta on one layer
      // so the compositor can keep moving while a preview decodes.
      const from = list.scrollTop;
      const interrupted = strip.getAnimations()[0];
      const remaining = interrupted ? new DOMMatrix(getComputedStyle(strip).transform).m42 : 0;
      interrupted?.cancel();
      list.scrollTop = target;
      let motion: Animation | undefined;
      if (direction && !prefersReducedMotion.current) {
        const step = direction === 'step';
        const delta = step
          ? list.scrollTop - from + remaining
          : row.offsetHeight * (direction === 'wrap-up' ? -0.5 : 0.5);
        motion = strip.animate(
          [
            { transform: 'translateY(' + delta + 'px)', opacity: step ? 1 : 0.35 },
            { transform: 'translateY(0px)', opacity: 1 },
          ],
          { duration: step ? 220 : 200, easing: 'cubic-bezier(0.2, 0.8, 0.3, 1)' },
        );
      }
      const resize = new ResizeObserver(() => {
        const next = centerTop();
        if (next === target) return;
        motion?.cancel();
        target = next;
        list.scrollTop = target;
      });
      resize.observe(list);
      resize.observe(row);
      return () => resize.disconnect();
    };
  }
  async function select(i: number, focus = false) {
    if (!filtered.length) return;
    const next = (i + filtered.length) % filtered.length;
    if (next !== index) movement = i < 0 ? 'wrap-up' : i >= filtered.length ? 'wrap-down' : 'step';
    selection = filtered[next]!.id;
    if (focus) {
      await tick();
      document
        .getElementById(reelId)
        ?.firstElementChild?.children[next]?.querySelector('button')
        ?.focus({ preventScroll: true });
    }
  }
  function keydown(event: KeyboardEvent) {
    firstClick = undefined;
    if (
      event.defaultPrevented ||
      event.ctrlKey ||
      event.altKey ||
      event.metaKey ||
      event.isComposing ||
      document.querySelector('[role="dialog"][data-state="open"]')
    )
      return;
    const target = event.target;
    if (!(target instanceof HTMLElement) || (!target.closest('#main') && target !== document.body))
      return;
    if (event.key === 'Escape' && query) {
      event.preventDefault();
      query = '';
      // The clear button disappears along with the query.
      if (search?.parentElement?.contains(target)) search.focus();
      return;
    }
    if (!active) return;
    const row = target.closest('[data-carousel-row]');
    const browsing =
      !!row ||
      target === document.body ||
      target.id === 'main' ||
      target === search ||
      target.id === reelId;
    if (!browsing) return;
    const previous = event.key === 'ArrowUp' || (target !== search && event.key === 'ArrowLeft');
    const next = event.key === 'ArrowDown' || (target !== search && event.key === 'ArrowRight');
    if (previous || next) {
      event.preventDefault();
      void select(index + (previous ? -1 : 1), target !== search);
    } else if (event.key === 'Enter' && !target.closest('a')) {
      event.preventDefault();
      location.hash = active.href;
    }
  }
  function browseReel(node: HTMLElement) {
    let last = -Infinity;
    let direction = 0;
    function turn(event: WheelEvent) {
      firstClick = undefined;
      if (event.ctrlKey || event.altKey || !event.deltaY || filtered.length < 2) return;
      event.preventDefault();
      const step = Math.sign(event.deltaY);
      if (direction === step && event.timeStamp - last < 105) return;
      direction = step;
      last = event.timeStamp;
      void select(index + step, document.activeElement !== search);
    }
    // The first click starts centering immediately, so the next click can hit a different row.
    function secondClick(event: MouseEvent) {
      const first = firstClick;
      firstClick = undefined;
      if (
        !first ||
        !event.detail ||
        active?.id !== first.id ||
        !(event.target instanceof Element && node.contains(event.target))
      )
        return;
      const sameRow =
        event.detail === 2 &&
        event.target.closest('[data-carousel-row]') === node.firstElementChild?.children[index];
      const sameSpot =
        event.timeStamp - first.time <= 500 &&
        Math.hypot(event.clientX - first.x, event.clientY - first.y) <= 6;
      if (!sameRow && !sameSpot) return;
      event.preventDefault();
      event.stopPropagation();
      location.hash = active.href;
    }
    window.addEventListener('click', secondClick, true);
    node.addEventListener('wheel', turn, { passive: false });
    return () => {
      firstClick = undefined;
      window.removeEventListener('click', secondClick, true);
      node.removeEventListener('wheel', turn);
    };
  }
  async function toggleFavorite(event: MouseEvent) {
    if (!active) return;
    const removingRow = favoritesOnly && pinned;
    onfavorites(pinned ? favorites.filter((id) => id !== active.id) : [...favorites, active.id]);
    if (!removingRow || event.detail) return;
    await tick();
    if (active) await select(index, true);
    else search?.focus();
  }

  function clear() {
    query = '';
    favoritesOnly = false;
    search?.focus();
  }
</script>

<svelte:window onkeydown={keydown} />
<div class="carousel">
  <h1 class="sr-only">Tools</h1>
  <section class="catalog" aria-label="App carousel">
    <div class="filters">
      <SearchField
        bind:ref={search}
        compact
        quick
        label="Find an app or task"
        placeholder="Find an app or task"
        bind:value={query}
      />
      <div class="mt-2 flex flex-wrap items-center gap-2 text-xs">
        <Button
          size="sm"
          variant={favoritesOnly ? 'secondary' : 'default'}
          aria-pressed={!favoritesOnly}
          onclick={() => (favoritesOnly = false)}
        >
          All apps
        </Button>
        <Button
          size="sm"
          variant={favoritesOnly ? 'default' : 'secondary'}
          aria-pressed={favoritesOnly}
          onclick={() => (favoritesOnly = true)}
        >
          <Icon name="Star" />Favorites
        </Button>
        <Button
          size="sm"
          variant={alphabetical ? 'default' : 'secondary'}
          aria-pressed={alphabetical}
          aria-label="Sort alphabetically"
          onclick={() => (alphabetical = !alphabetical)}
        >
          A–Z
        </Button>
        <span aria-live="polite" class="ml-auto font-semibold tabular-nums">
          {filtered.length > 1
            ? `${index + 1} of ${filtered.length} apps`
            : filtered.length === 1
              ? '1 app'
              : '0 apps'}
        </span>
      </div>
    </div>
    {#if active}
      <div
        class="reel"
        data-carousel-viewport
        id={reelId}
        {@attach center(index, active?.id)}
        {@attach browseReel}
      >
        <div class="strip">
          {#each filtered as app, i (app.id)}
            {@const selected = app === active}
            {@const distance = Math.abs(i - index)}
            <div
              class="position"
              data-carousel-row
              style:--left={(selected ? 5.5 : Math.min(21, 11 + distance ** 1.75)) + 'cqw'}
              style:--stripe={'var(--chart-' + ((apps.indexOf(app) % 5) + 1) + ')'}
              style:--hue={((apps.indexOf(app) * 67) % 360) + 'deg'}
            >
              <div class={['track', { selected }]}>
                <Button
                  variant="ghost"
                  class="min-w-0 h-full flex-1 justify-start text-left bg-transparent hover:bg-transparent px-3 sm:px-5 gap-3 focus-visible:-outline-offset-4"
                  aria-label={'Preview ' + app.title}
                  aria-pressed={selected}
                  tabindex={selected ? 0 : -1}
                  onclick={(event) => previewRow(event, i)}
                >
                  <span class="glyph"><Icon name={app.icon} size={24} /></span>
                  <span class="min-w-0">
                    <strong>{app.title}</strong>
                    <span class="caption">{app.caption}</span>
                  </span>
                </Button>
                <span class="art">
                  <ToolIllustration illustration={app.illustration} class="h-full w-full" />
                </span>
                <Button
                  variant="ghost"
                  class="mr-3 size-9 shrink-0 rounded-full bg-background/65 text-foreground hover:bg-background"
                  href={app.href}
                  aria-label={'Open ' + app.title}
                  title={'Open ' + app.title}
                  data-home-app={app.id}
                  tabindex={selected ? 0 : -1}
                  onfocus={(event) => {
                    if (event.currentTarget.matches(':focus-visible')) void select(i);
                  }}
                  onclick={() => (selection = app.id)}
                >
                  <Icon name="ArrowUpRight" />
                </Button>
              </div>
            </div>
          {/each}
        </div>
      </div>
    {:else}
      <StateView
        title={favoritesOnly && !favorites.length ? 'No favorite apps yet' : 'No matching apps'}
        description={favoritesOnly && !favorites.length
          ? 'Use the star beside Open to add a favorite.'
          : undefined}
      >
        {#snippet action()}<Button onclick={clear}>Show all apps</Button>{/snippet}
      </StateView>
    {/if}
  </section>
  {#if active}
    <section class="info" aria-label="Selected app">
      <div aria-live="polite" aria-atomic="true">
        <div class="kicker"><Icon name={active.icon} size={20} />{active.group}</div>
        <h2>{active.title}</h2>
        <p>{active.description}</p>
      </div>
      <div class="screen">
        <div class="mb-2 flex items-center justify-between">
          <h3 class="text-lg font-bold tracking-tight">App preview</h3>
        </div>
        {#if preview && failed !== preview}
          <Modal.Root bind:open={zoom}>
            <Modal.Trigger>
              {#snippet child({ props })}
                <button
                  {...props}
                  type="button"
                  class="shot"
                  aria-label={'Enlarge ' + active.title + ' preview'}
                >
                  {#if backdrop}
                    <img src={backdrop} alt="" width="1440" height="900" />
                  {/if}
                  {#key preview}
                    <img
                      src={preview}
                      decoding="async"
                      data-app-preview={active.id}
                      alt={active.title + ' preview'}
                      class={{ pending: preview !== displayed }}
                      width="1440"
                      height="900"
                      onload={(event) => reveal(event.currentTarget)}
                      onerror={(event) => (failed = event.currentTarget.getAttribute('src') ?? '')}
                    />
                  {/key}
                  <span><Icon name="Maximize2" /></span>
                </button>
              {/snippet}
            </Modal.Trigger>
            <Modal.Content class="max-w-[94vw] sm:max-w-[94vw] w-fit p-4">
              <Modal.Title>{active.title}</Modal.Title>
              <Modal.Description class="sr-only">App preview</Modal.Description>
              <img
                src={preview}
                alt={active.title + ' preview'}
                class="max-h-[76dvh] max-w-[88vw] rounded-lg object-contain"
              />
            </Modal.Content>
          </Modal.Root>
        {:else}
          <ToolIllustration illustration={active.illustration} class="h-44 w-full text-primary" />
        {/if}
      </div>
      <div class="actions">
        <Button
          href={active.href}
          class="min-h-12 text-base font-bold px-5 gap-4 shadow-lg"
          aria-label={'Launch ' + active.title}
          onclick={() => (selection = active.id)}
        >
          <span>Open {active.title}</span><Icon name="ArrowUpRight" />
        </Button>
        <Button
          variant="secondary"
          aria-label={pinned ? 'Remove from favorites' : 'Add to favorites'}
          aria-pressed={pinned}
          title={pinned ? 'Remove from favorites' : 'Add to favorites'}
          class="size-12 aria-pressed:text-primary"
          onclick={toggleFavorite}
        >
          <Icon name="Star" size={20} />
        </Button>
      </div>
    </section>
  {/if}
  <footer>
    <span>
      <kbd>↑</kbd><kbd>↓</kbd><kbd class="horizontal">←</kbd><kbd class="horizontal">→</kbd>
      Browse
    </span>
    <span><kbd>Enter</kbd> Open</span>
    <span class="double-click">Double-click an app to open</span>
    <span><kbd>/</kbd> Search</span>
  </footer>
</div>

<style>
  .carousel {
    --sky: url('../sunset.svg');
    display: grid;
    grid-template-columns: 51% 49%;
    grid-template-rows: minmax(0, 1fr) auto;
    overflow: clip;
    isolation: isolate;
    position: relative;
    height: max(36rem, calc(100dvh - 4.1875rem));
    background: var(--background);
    color: var(--foreground);
  }
  .carousel::before,
  .carousel::after,
  .track::before,
  .track::after {
    position: absolute;
    content: '';
    inset: 0;
    pointer-events: none;
    z-index: -1;
  }
  .carousel::before {
    background: var(--sky) center/cover;
    opacity: 0.84;
  }
  .carousel::after {
    background:
      linear-gradient(
        90deg,
        color-mix(in srgb, var(--background) 78%, transparent),
        transparent 60%
      ),
      linear-gradient(
        0deg,
        var(--background),
        transparent 37%,
        color-mix(in srgb, var(--background) 76%, transparent)
      );
  }
  :global(html[data-scheme='light']) .carousel::before {
    opacity: 0.34;
  }
  .info {
    grid-area: 1/1;
    align-self: center;
    display: grid;
    gap: clamp(0.9rem, 3vh, 2.1rem);
    min-width: 0;
    padding: 1rem 1.8vw 1rem 4.35vw;
    max-width: 58rem;
    width: 100%;
    justify-self: end;
  }
  .kicker {
    display: flex;
    gap: 0.65rem;
    align-items: center;
    text-transform: uppercase;
    letter-spacing: 0.15em;
    color: color-mix(in srgb, var(--primary) 60%, var(--foreground));
    font-size: 0.73rem;
    font-weight: 800;
  }
  .kicker::after {
    content: '';
    width: 4rem;
    height: 1px;
    background: linear-gradient(90deg, var(--primary), transparent);
  }
  h2 {
    font-size: clamp(2rem, 3.65vw, 4.3rem);
    font-weight: 820;
    letter-spacing: -0.057em;
    line-height: 1.12;
    margin: 0.55rem 0;
    overflow-wrap: anywhere;
  }
  .info p {
    font-size: clamp(0.94rem, 1.22vw, 1.25rem);
    line-height: 1.55;
    max-width: 32em;
    text-wrap: pretty;
  }
  .shot {
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    width: 100%;
    overflow: hidden;
    border-radius: 0.875rem;
    background: var(--background);
    box-shadow: 0 12px 42px var(--scrim);
    outline: 1px solid color-mix(in srgb, var(--foreground) 28%, transparent);
    cursor: zoom-in;
  }
  .shot img {
    grid-area: 1/1;
    width: 100%;
    max-height: 44vh;
    object-fit: contain;
  }
  .shot img.pending {
    opacity: 0;
  }
  .shot span {
    position: absolute;
    bottom: 0.65rem;
    right: 0.65rem;
    display: grid;
    place-items: center;
    width: 2.25rem;
    height: 2.25rem;
    border: 1px solid var(--border);
    background: var(--card);
    border-radius: 0.6rem;
  }
  .shot:is(:hover, :focus-visible) {
    outline: 3px solid var(--ring);
  }
  .actions {
    display: flex;
    gap: 0.875rem;
    align-items: center;
    transform: skewX(-9deg);
  }
  .actions :global(span),
  .actions :global(svg) {
    transform: skewX(9deg);
  }
  .actions :global(button[aria-pressed='false'] svg) {
    fill: none;
  }
  .actions :global(button[aria-pressed='true'] svg) {
    fill: currentColor;
  }
  .catalog {
    grid-area: 1/2;
    position: relative;
    min-width: 0;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
  }
  .catalog::before {
    content: '';
    position: absolute;
    inset: 0;
    clip-path: polygon(15% 0, 100% 0, 100% 100%, 0 100%);
    background: color-mix(in srgb, var(--background) 35%, transparent);
    backdrop-filter: blur(6px);
    z-index: -1;
  }
  .filters {
    padding: 1.05rem 2vw 0.5rem 12%;
  }
  .filters :global(input) {
    height: 2.85rem;
    font-size: 0.94rem;
    background: var(--card);
  }
  .reel {
    --step: clamp(3.8rem, calc((100dvh - 15rem) / 8.25), 7.5rem);
    position: relative;
    overflow: auto;
    overflow-x: hidden;
    overflow-anchor: none;
    scrollbar-width: none;
    overscroll-behavior: contain;
    mask-image: linear-gradient(transparent, black 6%, black 94%, transparent);
    container-type: size;
  }
  .strip {
    position: relative;
    /* Shifted rows extend past the right edge. Keep focus from scrolling sideways. */
    overflow: clip;
  }
  .strip::before,
  .strip::after {
    content: '';
    display: block;
    height: calc(50cqh - var(--step) / 2);
  }
  .position {
    height: var(--step);
    display: flex;
    align-items: center;
    position: relative;
    --shift: var(--left);
    transform: translateX(var(--shift));
  }
  .track {
    position: relative;
    isolation: isolate;
    transform: skewX(-9deg);
    display: flex;
    align-items: center;
    overflow: hidden;
    width: calc(100% + 0.5rem);
    flex-shrink: 0;
    padding-right: 0.45rem;
    height: calc(100% - 6px);
    border-radius: 0.9rem 0 0 0.9rem;
    border: 1px solid var(--border);
    border-left: 0.4rem solid var(--stripe);
    background: var(--card);
    color: var(--card-foreground);
    box-shadow: 0 4px 14px var(--scrim);
  }
  .track::before {
    background: var(--sky) center 55% / cover;
    filter: hue-rotate(var(--hue));
    opacity: 0.64;
  }
  .track::after {
    background: linear-gradient(
      100deg,
      var(--card) 2%,
      color-mix(in srgb, var(--card) 86%, transparent) 40%,
      transparent 110%
    );
  }
  .track :global(> a),
  .art {
    transform: translateX(calc(-1 * var(--shift))) skewX(9deg);
  }
  .track :global(> button) {
    transform: skewX(9deg);
    padding-right: 21cqw;
    color: inherit;
  }
  .track strong {
    display: block;
    font-weight: 740;
    letter-spacing: -0.025em;
    font-size: clamp(1rem, 1.28vw, 1.425rem);
    line-height: 1.32;
  }
  .caption {
    font-size: clamp(0.75rem, 0.94vw, 0.96rem);
    line-height: 1.35;
    display: block;
    margin-top: 0.15rem;
  }
  .glyph {
    display: grid;
    place-items: center;
    width: 2.6rem;
    height: 2.6rem;
    flex: none;
    border-radius: 50%;
    background: color-mix(in srgb, var(--stripe) 15%, var(--card));
    color: var(--stripe);
  }
  :global(html[data-scheme='light']) .glyph {
    color: var(--foreground);
  }
  .art {
    position: absolute;
    right: 10%;
    width: 22%;
    color: var(--stripe);
    pointer-events: none;
    opacity: 0.86;
  }
  .track.selected {
    border: 2px solid var(--primary);
    border-left-width: 0.5rem;
    box-shadow: 0 0 20px color-mix(in srgb, var(--primary) 35%, transparent);
    height: calc(100% - 2px);
  }
  .selected::after {
    background: linear-gradient(
      105deg,
      color-mix(in srgb, var(--card) 80%, var(--primary)),
      color-mix(in srgb, var(--card) 67%, var(--primary)) 48%,
      color-mix(in srgb, var(--primary) 40%, transparent)
    );
  }
  .selected strong {
    font-weight: 820;
    font-size: clamp(1.25rem, 1.7vw, 1.95rem);
  }
  .selected .glyph {
    background: var(--primary);
    color: var(--primary-foreground) !important;
  }
  .selected .art {
    color: var(--foreground);
  }
  .position:has(.selected)::before {
    content: '';
    position: absolute;
    left: -1.7rem;
    border: 0.55rem solid transparent;
    border-left: 0.8rem solid var(--foreground);
  }
  .track:focus-within {
    outline: 2px solid var(--ring);
    outline-offset: 1px;
  }
  .position:hover {
    --shift: calc(var(--left) - 0.5rem);
  }
  footer {
    grid-column: 1/-1;
    display: flex;
    align-items: center;
    gap: 2rem;
    padding: 0.85rem 2vw;
    background: var(--sidebar);
    border-top: 1px solid var(--border);
    color: var(--muted-foreground);
    font-size: 0.8rem;
  }
  footer span {
    display: flex;
    align-items: center;
    gap: 0.45rem;
  }
  kbd {
    font: inherit;
    color: var(--foreground);
    display: inline-grid;
    place-items: center;
    min-width: 1.6rem;
    height: 1.5rem;
    padding: 0 0.4rem;
    border-radius: 0.375rem;
    background: var(--secondary);
    border: 1px solid var(--border);
  }
  @media (prefers-reduced-motion: no-preference) {
    .strip,
    .position {
      will-change: transform;
    }
    .position,
    .track :global(> a),
    .art {
      transition: transform 220ms cubic-bezier(0.2, 0.8, 0.3, 1);
    }
  }
  @media (max-height: 815px) {
    .info {
      gap: 0.9rem;
    }
    h2 {
      font-size: clamp(2rem, 5.2vh, 2.8rem);
      margin: 0.25rem 0;
    }
    .info p {
      font-size: 0.94rem;
    }
    .shot img {
      max-height: 40vh;
    }
    .filters {
      padding-top: 0.6rem;
    }
    .filters :global(input) {
      height: 2.45rem;
    }
    footer {
      padding-block: 0.6rem;
    }
  }
  @media (max-width: 1200px) {
    .art {
      width: 20%;
      right: 13%;
    }
    .glyph {
      height: 2.15rem;
      width: 2.15rem;
    }
    .selected strong {
      font-size: 1.2rem;
    }
    .position:has(.selected)::before {
      left: -1.2rem;
    }
  }
  @media (max-width: 1020px) {
    .art {
      display: none;
    }
    .filters {
      padding-left: 6%;
    }
    .filters :global(button) {
      padding-inline: 0.5rem;
    }
    .caption {
      font-size: 0.7rem;
    }
    .actions :global(a) {
      font-size: 0.875rem;
      padding-inline: 0.875rem;
    }
  }
  @media (max-width: 700px) {
    .double-click {
      display: none;
    }
  }
  @media (max-width: 480px) {
    .horizontal {
      display: none;
    }
  }
  @media (max-width: 860px) {
    .carousel {
      height: auto;
      grid-template-columns: 100%;
      grid-template-rows: 22rem auto auto;
      min-height: calc(100dvh - 4.1875rem);
    }
    .catalog {
      grid-area: 1/1;
    }
    .info {
      grid-area: 2/1;
      padding: 1.2rem 5vw;
      gap: 1rem;
      background: color-mix(in srgb, var(--background) 58%, transparent);
    }
    .screen {
      order: 1;
    }
    .shot img {
      max-height: none;
    }
    .filters {
      padding-inline: 4vw;
    }
    .position {
      --shift: min(9cqw, var(--left));
    }
    .position:hover {
      --shift: min(9cqw, var(--left));
    }
    .reel {
      --step: 3.85rem;
    }
    .track strong,
    .selected strong {
      font-size: 0.95rem;
    }
    .glyph {
      width: 1.9rem;
      height: 1.9rem;
    }
    .track :global(> button) {
      padding-inline: 0.5rem;
      gap: 0.45rem;
    }
    footer {
      gap: 1rem;
      justify-content: center;
      font-size: 0.72rem;
    }
  }
</style>
