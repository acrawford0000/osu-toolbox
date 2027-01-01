<script lang="ts">
  import { tick, untrack } from 'svelte';
  import {
    AppShell,
    Badge,
    Button,
    Icon,
    LabelValue,
    Layout,
    Note,
    PageHeader,
    RailGroup,
    RailItem,
    StateView,
    screenHistory,
  } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import type { Manager } from './desktop';
  import { Session } from './session.svelte';
  import Editor from './Editor.svelte';
  import Browser from './Browser.svelte';
  import Archive from './Archive.svelte';
  let {
    manager,
    visible = true,
    backToToolbox,
    preview,
  }: {
    manager?: Manager;
    visible?: boolean;
    backToToolbox?: string;
    preview?: (revision: string) => void;
  } = $props();
  const s = untrack(() => (manager ? new Session(manager, () => visible) : undefined));
  let launched = $state(false);
  const pop = screenHistory({
    active: () => visible && launched,
    read: () => ({
      page: s?.screen ?? 'sources',
      copy: s?.draft?.version.id,
      replacing: s?.screen === 'browse' ? s.replacing : undefined,
    }),
    restore: ({ page, copy, replacing }) => {
      if (!s || s.busy) return;
      // Back can precede the next scroll event. Read the list while it is
      // still mounted so Forward can restore it once search results arrive.
      if (visible && s.screen === 'browse') s.browser.y = window.scrollY;
      // Never resurrect a discarded copy or apply an old replacement to a different draft.
      if (page !== 'settings' && page !== 'sources' && copy !== s.draft?.version.id) {
        s.screen = 'sources';
        return;
      }
      if (page === 'browse') {
        if (!s.draft || (replacing && s.draft.rows[s.draft.current] !== replacing)) {
          s.screen = s.draft ? 'editor' : 'sources';
          return;
        }
        s.replacing = replacing;
      }
      s.screen = page;
    },
  });
  let failure = $state<HTMLButtonElement | null>(null);
  $effect(() => {
    if (visible && s?.error && failure) {
      failure.focus();
      failure.scrollIntoView({ block: 'center' });
    }
  });
  let returning = false,
    scroll = 0,
    focused = '';
  $effect(() => {
    if (!visible || !s) return;
    const refresh = (event?: Event) => {
      if (event instanceof CustomEvent && event.detail === 'collection-manager') return;
      void s.refreshHeads();
    };
    untrack(() => {
      if (returning) refresh();
      if (!s.start) {
        s.start = true;
        void s.launch().then(() => (launched = true));
      } else if (returning && s.screen !== 'browse') {
        const restoreFocus = focused,
          restoreScroll = scroll;
        void tick().then(() =>
          requestAnimationFrame(() => {
            if (!visible || s.screen === 'browse') return;
            (document.getElementById(restoreFocus) ?? document.getElementById('main'))?.focus({
              preventScroll: true,
            });
            window.scrollTo(0, restoreScroll);
          }),
        );
      }
    });
    // The next Toolbox route may focus its controls before this effect unmounts.
    const route = location.hash;
    const remember = () => {
      if (location.hash === route) scroll = window.scrollY;
    };
    const focus = (e: FocusEvent) => {
      if (
        location.hash === route &&
        e.target instanceof HTMLElement &&
        e.target.id &&
        e.target.id !== 'main'
      )
        focused = e.target.id;
    };
    window.addEventListener('scroll', remember);
    window.addEventListener('focusin', focus);
    window.addEventListener('focus', refresh);
    window.addEventListener('toolbox-copies-changed', refresh);
    return () => {
      returning = true;
      window.removeEventListener('scroll', remember);
      window.removeEventListener('focusin', focus);
      window.removeEventListener('focus', refresh);
      window.removeEventListener('toolbox-copies-changed', refresh);
    };
  });
  $effect(() => {
    if (s && !s.dirty) untrack(() => s.release());
  });
  function warn(event: BeforeUnloadEvent) {
    if (s?.dirty) {
      event.preventDefault();
      event.returnValue = true;
    }
  }
</script>

<svelte:window onpopstate={pop} onbeforeunload={warn} />
{#snippet rail()}
  {#if s}
    <RailGroup label="Toolbox copies">
      {#each s.rail as head (head.id)}
        {@const copy = s.drafts[head.id]}
        <RailItem
          icon="Layers"
          current={s.draft?.version.id === head.id && ['editor', 'browse'].includes(s.screen)}
          count={String(copy?.rows.length ?? head.count)}
          onclick={() => s.open(head)}
        >
          {head.name}{copy?.dirty ? ' *' : ''}
        </RailItem>
      {/each}
      <RailItem
        icon="History"
        current={s.screen === 'history'}
        onclick={() => {
          const first = s.draft?.version ?? s.heads[0];
          if (first) void s.history(first);
          else s.go('history');
        }}
      >
        Backups & restore
      </RailItem>
    </RailGroup>
    <RailGroup label="Game sources">
      <RailItem
        icon="List"
        current={s.screen === 'sources'}
        onclick={() => {
          s.go('sources');
          void s.run('Checking sources', () => s.library());
        }}
      >
        Game collections
      </RailItem>
      {#each s.sources as source, i (source.id)}
        <RailItem
          icon="HardDrive"
          onclick={() => {
            if (s.busy) return;
            s.go('sources');
            s.chosen =
              s.lists.find((c) => c.source.startsWith('osu!' + source.kind + ' ' + (i + 1) + ' ·'))
                ?.id ?? '';
            s.source = undefined;
          }}
        >
          {source.kind}
          {i + 1}{source.available ? '' : ' · Offline'}
        </RailItem>
      {/each}
      <RailItem icon="Plus" onclick={() => s.go('settings')}>Add installation</RailItem>
      <Layout kind="line">
        <Icon name="Eye" /><LabelValue size="small" tone="muted">Read only</LabelValue>
      </Layout>
    </RailGroup>
  {/if}
{/snippet}
{#if visible}
  <AppShell
    name="Collection Manager"
    {rail}
    {backToToolbox}
    settings={{
      label: 'Global Settings',
      current: s?.screen === 'settings',
      onclick: () => s?.go('settings'),
    }}
  >
    {#if !s}
      <StateView
        title="Open Collection Manager on desktop"
        description="The desktop app reads approved game folders and keeps local copies."
      />
    {:else}
      {#if s.busy}<Layout kind="review">
          <Note live>{s.busy}… {s.progress}</Note>{#if s.refreshing || s.progress}<Button
              variant="outline"
              onclick={() => s.cancel()}
            >
              Cancel
            </Button>{/if}
        </Layout>{/if}
      {#if s.error}<Layout kind="review">
          <Badge variant="destructive">Action failed</Badge><Note live>{s.error}</Note><Button
            bind:ref={failure}
            variant="outline"
            onclick={() => {
              s.error = '';
              if (!s.draft && s.screen !== 'history') void s.launch();
            }}
          >
            {s.draft || s.screen === 'history' ? 'Dismiss' : 'Retry'}
          </Button>
        </Layout>{/if}
      {#if s.warning}<Note live>{s.warning}</Note>{/if}
      {#if s.copyWarning}<Note live>{s.copyWarning}</Note>{/if}
      {#if s.draft && ['editor', 'browse', 'history'].includes(s.screen)}
        {#if !s.currentHead}
          <Note live>This copy is unavailable. Your unsaved changes are still open.</Note>
        {:else if s.currentHead.version !== s.draft.version.version}
          <Note live>
            Version {s.currentHead.version} is available.
            {s.draft.dirty
              ? 'Your unsaved changes are preserved. Discard and reload to use the newer version.'
              : 'Reload the copy in the editor to see the latest entries.'}
          </Note>
        {/if}
      {/if}
      {#if s.note}<Note live>{s.note}</Note>{/if}
      {#if s.screen === 'settings'}
        <PageHeader title="Global Settings">
          {#snippet actions()}<Button
              variant="outline"
              onclick={() => {
                s.go('sources');
                void s.run('Checking sources', () => s.library());
              }}
            >
              Back to collections
            </Button>{/snippet}
        </PageHeader><GlobalSettings />
      {:else if s.draft && (s.screen === 'editor' || (s.screen === 'browse' && !s.replacing))}
        {@const d = s.draft}
        {#key d}
          <Editor
            {s}
            {d}
            {preview}
            {visible}
            busy={!!s.busy}
            save={() => s.save(d)}
            reload={() => s.open(d.version, true)}
            history={() => s.history(d.version)}
            browse={(row) => {
              s.replacing = row;
              s.browser.focus = 'search';
              s.browser.y = 0;
              s.go('browse');
            }}
            undoEdit={() => {
              s.note = '';
              d.undo();
            }}
            edit={(action) => s.edit(action)}
          />
        {/key}
      {:else if s.screen === 'browse' && s.draft}
        <Browser {s} d={s.draft} {preview} {visible} />
      {:else}
        <Archive {s} {preview} />
      {/if}
    {/if}
  </AppShell>
{/if}
