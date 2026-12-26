<script lang="ts">
  import { Button, Dialog, Field, Icon, Layout, Note } from '@osu-toolbox/ui';
  import { defaultFilters, formatTable, scoreMods } from '@osu-toolbox/score-queries';
  import type { LibrarySession } from './library.svelte';
  import type { Workspace } from './workspace.svelte';
  import { pp, acc, reason } from './play';
  import GameplayTags from './GameplayTags.svelte';
  let { session, view }: { session: LibrarySession; view: Workspace } = $props();
  let name = $state('');
  let searches = $state(false);
  let exporting = $state(false);
  let status = $state('');
  let pending = $state(false);
  let canExport = $derived(!view.loading && !!view.result?.total);
  async function output(copy: boolean) {
    pending = true;
    status = '';
    try {
      const filter = view.filters.collection;
      status = await view.collections.exportWarning(filter);
      if (status || filter !== view.filters.collection || !canExport) return;
      if (copy) {
        const result = formatTable(
          'Score Explorer',
          ['Song', 'Mods', 'PP', 'Accuracy', 'Misses', 'Combo'].map((label) => ({ label })),
          (view.result?.rows ?? []).map((s) => [
            s.title,
            scoreMods(s),
            pp(s.pp),
            acc(s.accuracy),
            String(s.misses),
            String(s.combo),
          ]),
        );
        await navigator.clipboard.writeText(result.full);
        status = 'Page copied.';
      } else {
        const result = await view.client.request('export', view.filters, null, false);
        if (!result.count) {
          status = 'No matching plays.';
          return;
        }
        if (session.desktop) {
          if (!(await session.desktop.csv(result.csv))) {
            status = 'Export cancelled.';
            return;
          }
        } else {
          const link = document.createElement('a');
          link.href = URL.createObjectURL(
            new Blob([result.csv], { type: 'text/csv;charset=utf-8' }),
          );
          link.download = 'scores.csv';
          link.click();
          setTimeout(() => URL.revokeObjectURL(link.href), 5000);
        }
        status = result.count.toLocaleString() + ' scores exported.';
      }
    } catch (e) {
      status = copy ? 'Clipboard unavailable. Allow clipboard access or export a CSV.' : reason(e);
    } finally {
      pending = false;
    }
  }
</script>

<Layout kind="row">
  {#if session.desktop}
    {#if view.kind === 'managed'}
      <Dialog
        variant="ghost"
        icon="RefreshCw"
        trigger="Rescan"
        title="Rescan your library"
        description="Refresh your existing installations or add another folder."
        disabled={!!session.busy}
        confirm="Rescan now"
        onconfirm={() => session.scan()}
      >
        <Button variant="outline" onclick={() => session.showSettings()}>Import scores</Button>
      </Dialog>
    {:else}
      <Button variant="ghost" disabled={!!session.busy} onclick={() => session.open('managed')}>
        <Icon name="Disc3" />Open imported scores
      </Button>
    {/if}
  {/if}
  {#if view.desktop?.patterns}<GameplayTags {view} />{/if}
  <Dialog
    variant="ghost"
    icon="Bookmark"
    trigger="Saved searches"
    bind:open={searches}
    title="Saved searches"
    description="Save filters and sorting on this device for this app."
  >
    <Field label="Search name" bind:value={name} placeholder="Name this search" />
    <Button
      disabled={!name.trim() ||
        name.trim().length > 80 ||
        view.saved.some((s) => s.name === name.trim()) ||
        view.saved.length >= 50}
      onclick={() => {
        view.save(name.trim());
        name = '';
      }}
    >
      Save current search
    </Button>
    {#if view.saved.length >= 50}<Note>Remove a search before saving another.</Note>{/if}
    {#each view.saved as saved (saved.name)}
      <Layout kind="between">
        <Button
          variant="ghost"
          onclick={() => {
            view.patch({ ...defaultFilters, ...saved.filters });
            searches = false;
          }}
        >
          {saved.name.slice(0, 25)}
        </Button>
        <Button
          variant="outline"
          size="icon-sm"
          aria-label={'Remove search ' + saved.name}
          onclick={() => {
            view.saved = view.saved.filter((s) => s !== saved);
            view.persist();
          }}
        >
          <Icon name="Trash2" />
        </Button>
      </Layout>
    {/each}
  </Dialog>
  <Dialog
    variant="ghost"
    trigger="Export"
    bind:open={
      () => exporting,
      (v) => {
        exporting = v;
        if (v) status = '';
      }
    }
    icon="Download"
    title="Export results"
    description="Export all filtered plays as CSV, or copy this page as a text table."
    disabled={!canExport}
  >
    <Note live>{pending ? 'Preparing export…' : status}</Note>
    <Button disabled={pending || !canExport} onclick={() => output(false)}>
      <Icon name="Download" />Export CSV
    </Button>
    <Button variant="outline" disabled={pending || !canExport} onclick={() => output(true)}>
      <Icon name="Copy" />Copy page
    </Button>
  </Dialog>
  <Layout kind="group">
    <Button
      size="sm"
      variant={!view.table ? 'secondary' : 'ghost'}
      aria-pressed={!view.table}
      onclick={() => view.changeView(false)}
    >
      <Icon name="LayoutGrid" />Cards
    </Button>
    <Button
      size="sm"
      variant={view.table ? 'secondary' : 'ghost'}
      aria-pressed={view.table}
      onclick={() => view.changeView(true)}
    >
      <Icon name="Table2" />Table
    </Button>
  </Layout>
</Layout>
