<script lang="ts">
  import type { Snippet } from 'svelte';
  import { matchHomeApp, type HomeApp } from '../home';
  import { Button } from './ui/button';
  import HomeShortcutEditor from './HomeShortcutEditor.svelte';
  import Icon from './Icon.svelte';
  import StateView from './StateView.svelte';
  import ToolIllustration from './ToolIllustration.svelte';

  let {
    layout,
    collapsed = $bindable([]),
    apps,
    query,
    shortcuts,
    onshortcuts,
    search,
    onclear,
  }: {
    collapsed?: string[];
    layout: 'groups' | 'cards' | 'shortcuts';
    apps: HomeApp[];
    query: string;
    shortcuts: string[];
    onshortcuts: (ids: string[]) => void;
    search: Snippet;
    onclear: () => void;
  } = $props();

  const tasks = ['Review plays', 'Explore maps', 'Track progress', 'Create'];
  // Each branch starts with its browsing apps and ends with download or verification tools.
  const branchOrder = [
    'replay-viewer',
    'replay-manager',
    'score-downloader',
    'beatmap-explorer',
    'collection-manager',
    'beatmap-auditor',
    'mapset-verifier',
  ];

  const launcherId = $props.id();
  let filtering = $derived(Boolean(query.trim()));
  let visible = $derived(apps.filter(matchHomeApp(query)));
  let groups = $derived(
    tasks
      .map((name) => ({
        name,
        apps: visible
          .filter((app) => app.group === name)
          .sort((a, b) => branchOrder.indexOf(a.id) - branchOrder.indexOf(b.id)),
      }))
      .filter((group) => group.apps.length),
  );
  let pinned = $derived(shortcuts.flatMap((id) => visible.filter((app) => app.id === id)));
  let others = $derived(
    visible
      .filter((app) => !shortcuts.includes(app.id))
      .sort((a, b) => a.title.localeCompare(b.title)),
  );

  function focusSearch() {
    document
      .getElementById(launcherId)
      ?.querySelector<HTMLInputElement>('input[type="search"]')
      ?.focus();
  }

  function clearSearch() {
    onclear();
    focusSearch();
  }

  function keydown(event: KeyboardEvent) {
    const target = event.target;
    const launcher = document.getElementById(launcherId);
    if (
      event.defaultPrevented ||
      event.isComposing ||
      event.ctrlKey ||
      event.altKey ||
      event.metaKey ||
      event.shiftKey ||
      !launcher ||
      !(target instanceof HTMLElement) ||
      (target !== document.body && target.id !== 'main' && !launcher.contains(target)) ||
      document.querySelector('[role="dialog"][data-state="open"]') ||
      target.closest('select,textarea,[contenteditable],[role="dialog"]')
    )
      return;

    if (event.key === 'Escape' && query) {
      event.preventDefault();
      clearSearch();
      return;
    }
    if (target instanceof HTMLInputElement) {
      if (target.type !== 'search') return;
      const first = launcher.querySelector<HTMLAnchorElement>('a[data-home-app]');
      if (first && event.key === 'ArrowDown') {
        event.preventDefault();
        first.focus();
      } else if (first && filtering && event.key === 'Enter' && !event.repeat) {
        event.preventDefault();
        first.click();
      }
      return;
    }

    if (layout === 'shortcuts' && /^[1-4]$/.test(event.key)) {
      const shortcut = launcher.querySelector<HTMLAnchorElement>(
        '[data-shortcut="' + event.key + '"]',
      );
      if (shortcut && !event.repeat) {
        event.preventDefault();
        shortcut.click();
      }
      return;
    }

    if (!event.key.startsWith('Arrow') || !target.matches('a[data-home-app]')) return;
    event.preventDefault();
    const links = Array.from(launcher.querySelectorAll<HTMLAnchorElement>('a[data-home-app]'));
    const origin = target.getBoundingClientRect();
    const horizontal = event.key === 'ArrowLeft' || event.key === 'ArrowRight';
    const sign = event.key === 'ArrowLeft' || event.key === 'ArrowUp' ? -1 : 1;
    // Choose the closest column on the next visible row, including at narrow widths.
    let nearest: HTMLAnchorElement | undefined;
    let distance = Infinity;
    for (const link of links) {
      const rect = link.getBoundingClientRect();
      const dx = rect.left + rect.width / 2 - origin.left - origin.width / 2;
      const dy = rect.top - origin.top;
      if (horizontal ? dy !== 0 || sign * dx <= 0 : sign * dy <= 0) continue;
      const score = horizontal ? Math.abs(dx) : Math.abs(dy) * launcher.clientWidth + Math.abs(dx);
      if (score < distance) {
        distance = score;
        nearest = link;
      }
    }
    if (!nearest && event.key === 'ArrowUp') focusSearch();
    else nearest?.focus();
  }
</script>

<svelte:window onkeydown={keydown} />

{#snippet glyph(app: HomeApp)}
  <span
    class="grid size-8 shrink-0 place-items-center rounded-lg bg-accent text-primary group-hover:bg-primary group-hover:text-primary-foreground group-focus-visible:bg-primary group-focus-visible:text-primary-foreground"
  >
    <Icon name={app.icon} size={18} />
  </span>
{/snippet}

{#snippet hint(keys: string[], text: string)}
  <span class="flex items-center gap-1.5">
    {#each keys as key (key)}
      <kbd
        class="min-w-6 rounded border bg-card px-1.5 text-center font-sans text-xs font-medium leading-5 text-foreground"
      >
        {key}
      </kbd>
    {/each}
    {text}
  </span>
{/snippet}

<div id={launcherId} class="@container isolate grid min-w-0 gap-4">
  <div class="flex flex-wrap items-center gap-2.5">
    <div class="min-w-36 max-w-76 flex-1">{@render search()}</div>
    {#if layout === 'groups'}
      <Button
        variant="secondary"
        onclick={() => {
          collapsed = [];
          onclear();
        }}
      >
        <Icon name="LayoutGrid" /> All apps <span class="text-muted-foreground">{apps.length}</span>
      </Button>
      {#if !filtering}
        <Button
          class="ml-auto"
          variant="outline"
          onclick={() => (collapsed = collapsed.length === tasks.length ? [] : [...tasks])}
        >
          {collapsed.length === tasks.length ? 'Expand all' : 'Collapse all'}
          <Icon name={collapsed.length === tasks.length ? 'ChevronRight' : 'ChevronDown'} />
        </Button>
      {/if}
    {:else if layout === 'shortcuts'}
      <div class="ml-auto">
        <HomeShortcutEditor {apps} {shortcuts} {onshortcuts} />
      </div>
    {/if}
    {#if layout === 'cards' || filtering}
      <span class="ml-auto text-muted-foreground" role="status">
        {visible.length}
        {visible.length === 1 ? 'app' : 'apps'}
      </span>
    {/if}
  </div>

  {#if !visible.length}
    <StateView title="No apps found">
      {#snippet action()}
        <Button variant="outline" onclick={clearSearch}>Clear search</Button>
      {/snippet}
    </StateView>
  {:else if layout === 'cards'}
    <div class="grid grid-cols-[repeat(auto-fill,minmax(min(100%,19.5rem),1fr))] gap-3">
      {#each visible as app (app.id)}
        <section
          class="@container/card relative grid min-h-37.5 content-between gap-1.5 rounded-xl border bg-card py-3.5 pl-4 pr-2"
        >
          <h2 class="flex items-center gap-2.5 text-lg font-semibold tracking-tight wrap-anywhere">
            {@render glyph(app)}
            {app.title}
          </h2>
          <p class="text-[13px] leading-5 text-muted-foreground @min-[17.5rem]/card:mr-[32%]">
            {app.summary ?? app.description}
          </p>
          <Button
            href={app.href}
            data-home-app={app.id}
            class="h-auto min-h-7.5 w-fit max-w-full gap-1.5 whitespace-normal px-2.5 py-1 text-[13px]"
          >
            Open {app.title}<Icon name="ArrowRight" size={14} />
          </Button>
          <ToolIllustration
            illustration={app.illustration}
            class="pointer-events-none absolute top-[54%] right-1.5 hidden w-[31%] -translate-y-1/2 text-primary @min-[17.5rem]/card:block"
          />
        </section>
      {/each}
    </div>
  {:else if layout === 'groups'}
    <div class="branches">
      {#each groups as group (group.name)}
        {@const expanded = filtering || !collapsed.includes(group.name)}
        <section class="branch group/branch">
          <h2>
            <Button
              variant="ghost"
              class="h-auto justify-start gap-2 px-0 py-1.5 text-[15px] font-semibold tracking-tight group-focus-within/branch:text-primary hover:bg-transparent hover:text-primary"
              aria-expanded={expanded}
              disabled={filtering}
              onclick={() =>
                (collapsed = expanded
                  ? [...collapsed, group.name]
                  : collapsed.filter((name) => name !== group.name))}
            >
              <span
                class="size-3.5 rounded-full border-3 border-muted-foreground bg-background group-focus-within/branch:border-primary"
              ></span>
              {group.name}
              <span class="text-muted-foreground">
                <Icon name={expanded ? 'ChevronDown' : 'ChevronRight'} size={14} />
              </span>
            </Button>
          </h2>
          {#if expanded}
            <div class="branch-apps">
              {#each group.apps as app (app.id)}
                <Button
                  href={app.href}
                  data-home-app={app.id}
                  aria-label={'Open ' + app.title}
                  variant="ghost"
                  class="group relative flex h-auto min-h-29 min-w-0 flex-col items-start justify-start gap-1 rounded-xl border-border bg-card p-2.5 text-left whitespace-normal hover:border-primary hover:bg-card focus-visible:border-primary @min-[60rem]:min-h-32.5 @min-[60rem]:p-3.5"
                >
                  {@render glyph(app)}
                  <ToolIllustration
                    illustration={app.illustration}
                    class="absolute top-2 right-2 w-[46%] max-w-23 text-primary"
                  />
                  <span
                    class="mt-auto pt-4 text-base font-semibold leading-tight tracking-tight wrap-anywhere @min-[60rem]:pt-5"
                  >
                    {app.title}
                  </span>
                  <span class="text-[13px] font-normal leading-4.5 text-muted-foreground">
                    {app.caption}
                  </span>
                </Button>
              {/each}
            </div>
          {/if}
        </section>
      {/each}
    </div>
  {:else}
    {#if pinned.length}
      <section>
        <div class="mb-3 flex items-center justify-between">
          <h2 class="flex items-center gap-2.5 text-lg font-semibold tracking-tight">
            <span class="text-primary"><Icon name="Pin" size={18} /></span> My shortcuts
          </h2>
          <span class="text-muted-foreground">{pinned.length} of 4</span>
        </div>
        <div
          class="grid grid-cols-[repeat(auto-fit,minmax(min(100%,11rem),1fr))] rounded-2xl border bg-card @min-[48rem]:grid-cols-[repeat(auto-fit,minmax(21%,1fr))]"
        >
          {#each pinned as app (app.id)}
            {@const number = shortcuts.indexOf(app.id) + 1}
            <Button
              href={app.href}
              data-home-app={app.id}
              data-shortcut={number}
              aria-keyshortcuts={String(number)}
              aria-label={'Open ' + app.title}
              variant="ghost"
              class="relative h-auto min-h-40 min-w-0 flex-col gap-1 whitespace-normal rounded-xl p-3 hover:text-primary @min-[48rem]:min-h-62.5 @min-[48rem]:not-first:before:absolute @min-[48rem]:not-first:before:inset-y-7 @min-[48rem]:not-first:before:left-0 @min-[48rem]:not-first:before:border-l"
            >
              <kbd
                class="absolute top-3 left-3 grid size-6 place-items-center rounded-sm border border-primary/40 bg-accent font-sans text-primary @min-[48rem]:top-6 @min-[48rem]:left-4.5"
              >
                {number}
              </kbd>
              <ToolIllustration
                illustration={app.illustration}
                class="mb-1 w-25 text-primary @min-[48rem]:mb-3 @min-[48rem]:w-[67%] @min-[48rem]:max-w-40"
              />
              <span
                class="text-base font-semibold tracking-tight wrap-anywhere @min-[48rem]:text-xl"
              >
                {app.title}
              </span>
              <span class="font-normal text-muted-foreground">{app.caption}</span>
            </Button>
          {/each}
        </div>
      </section>
    {/if}
    {#if others.length}
      <section class="@min-[48rem]:mt-3">
        <div class="mb-2 flex items-center justify-between @min-[48rem]:mb-4">
          <h2 class="text-lg font-semibold tracking-tight">
            {pinned.length ? 'Other apps' : 'All apps'}
          </h2>
          <span class="text-muted-foreground">A–Z</span>
        </div>
        <div class="grid grid-cols-[repeat(auto-fill,minmax(min(100%,8.75rem),1fr))] gap-y-2">
          {#each others as app (app.id)}
            <Button
              href={app.href}
              data-home-app={app.id}
              aria-label={'Open ' + app.title}
              variant="ghost"
              class="h-auto min-w-0 flex-col justify-start gap-1 px-1 py-2 whitespace-normal hover:text-primary"
            >
              <ToolIllustration
                illustration={app.illustration}
                class="mb-1 w-[75%] max-w-26 text-primary"
              />
              <span
                class="grid min-h-10 text-center place-items-center text-base font-semibold leading-5 tracking-tight wrap-anywhere"
              >
                {app.title}
              </span>
              <span class="text-[13px] font-normal text-muted-foreground">{app.caption}</span>
            </Button>
          {/each}
        </div>
      </section>
    {/if}
  {/if}

  {#if layout !== 'cards' && visible.length}
    <footer
      class="mt-1 hidden flex-wrap items-center justify-between gap-3 border-t pt-3.5 text-[13px] text-muted-foreground @min-[44rem]:flex"
    >
      {#if layout === 'groups'}
        {@render hint(['←', '→'], 'Move along a branch')}
        {@render hint(['↑', '↓'], 'Change group')}
      {:else}
        {#if pinned.length}
          {@render hint(
            pinned.map((app) => String(shortcuts.indexOf(app.id) + 1)),
            'Open shortcut',
          )}
        {/if}
        {@render hint(['↑', '↓'], 'Change row')}
      {/if}
      {@render hint(['Enter'], 'Open app')}
    </footer>
  {/if}
</div>

<style>
  .branches {
    display: grid;
    gap: 0.5rem;
  }

  .branch {
    position: relative;
    display: grid;
    gap: 0.25rem;
    align-items: center;
  }

  .branch:not(:last-child)::before {
    position: absolute;
    content: '';
    top: 1rem;
    left: 0.375rem;
    height: calc(100% + 0.5rem);
    border-left: 2px solid var(--muted-foreground);
    opacity: 0.65;
    z-index: -1;
  }

  .branch-apps {
    display: grid;
    margin-left: 1.375rem;
    gap: 0.625rem;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 11.5rem), 1fr));
  }

  @container (min-width: 60rem) {
    .branches {
      gap: 1.125rem;
    }

    .branch {
      grid-template-columns: 10.125rem minmax(0, 1fr);
      gap: 0;
      min-height: 2.25rem;
    }

    .branch:not(:last-child)::before {
      top: 50%;
      height: calc(50% + 1.125rem);
    }

    .branch:not(:first-child)::after {
      position: absolute;
      content: '';
      left: 0.375rem;
      top: -1.125rem;
      height: calc(50% + 1.125rem);
      border-left: 2px solid var(--muted-foreground);
      opacity: 0.65;
      z-index: -1;
    }

    .branch-apps {
      margin-left: 0;
      gap: 1.25rem;
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }

    .branch-apps > :global(a)::before {
      position: absolute;
      content: '';
      top: 50%;
      right: 100%;
      width: 1.25rem;
      border-top: 1px solid var(--muted-foreground);
    }

    .branch-apps > :global(a:first-child)::before {
      width: 0.75rem;
    }
  }
</style>
