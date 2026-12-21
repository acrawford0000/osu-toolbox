<script lang="ts">
  import { Layout, Button, MediaControl, Select, SearchPicker, Note, Icon } from '@osu-toolbox/ui';
  import type { Linked } from './linked.svelte';
  import type { InstalledSkin } from './model';
  import { message } from './player.svelte';
  import type { Snippet } from 'svelte';
  let {
    links,
    installed,
    children,
  }: { links: Linked; installed?: InstalledSkin[]; children?: Snippet } = $props();
  let expanded = $state(false);
  const toggleId = $props.id();
  function collapse() {
    expanded = false;
    document.getElementById(toggleId)?.focus({ preventScroll: true });
  }
  let busy = $state(false);
  const choices = $derived(links.choices);
  $effect(() => {
    if (installed) links.installed = installed;
  });
  async function run(action: () => Promise<void>) {
    busy = true;
    try {
      await action();
    } catch (e) {
      links.p.problem = message(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if children || links.viewer.popout || (!installed && links.p.canSwitch)}
  <Layout kind="row">
    {@render children?.()}
    {#if !installed && links.p.canSwitch}
      <Button
        size="sm"
        variant={links.p.replay?.auto ? 'secondary' : 'outline'}
        aria-pressed={!!links.p.replay?.auto}
        disabled={links.p.pending || !links.p.autoAvailable}
        title="Switch inputs at this time (V)"
        onclick={() => links.p.toggleAuto()}
      >
        {links.p.replay?.auto ? 'Return to replay' : 'Watch Auto'}
      </Button>
      {#if !links.p.autoAvailable}<Note>
          Auto needs a playable map with a fixed clock and supported mods.
        </Note>{/if}
    {/if}
    {#if links.viewer.popout}
      <Button
        id={toggleId}
        size="sm"
        variant="outline"
        aria-expanded={expanded}
        title={expanded ? 'Collapse window controls' : 'Expand window controls'}
        onclick={() => {
          expanded = !expanded;
          if (expanded && !installed)
            void run(async () => {
              links.installed = (await links.viewer.installed()).skins;
            });
        }}
      >
        Linked windows ({links.slots.length})
        <Icon name={expanded ? 'ChevronUp' : 'ChevronDown'} />
      </Button>
    {/if}
  </Layout>
  {#if expanded}
    <Layout kind="compact">
      {#if links.attempts.length}
        <Select label="New window replay" options={links.attempts} bind:value={links.target} />
      {/if}
      <Layout kind="pair">
        <SearchPicker
          label="New window skin"
          searchLabel="Search skins"
          placeholder="Skin name, author or client…"
          options={choices}
          bind:value={links.destination}
        />
        <Layout kind="row">
          <Button
            disabled={busy || links.full || !links.p.map}
            onclick={() => run(() => links.open(links.destination))}
          >
            Pop out replay
          </Button>
          <Button variant="ghost" size="sm" onclick={collapse}>
            <Icon name="ChevronUp" />Collapse
          </Button>
        </Layout>
      </Layout>
      {#if links.full}<Note live>
          All 10 previews are open. Close one in Skin Studio or Replay Viewer to open another.
        </Note>{/if}
      {#if links.slots.length}
        <Layout kind="row">
          {#if !links.comparing}<MediaControl
              label="Main window hitsounds"
              bind:value={
                () => (links.windowsOnly ? 0 : links.main),
                (v) => {
                  links.windowsOnly = false;
                  links.main = Number(v);
                }
              }
            />{/if}
          <Button
            size="sm"
            variant="outline"
            onclick={() => {
              links.windowsOnly = false;
              links.main = 1;
              links.listenTo = 'current';
              for (const x of links.slots) links.volume(x.id, 0);
            }}
          >
            Main only
          </Button>
          <Button
            size="sm"
            variant="outline"
            onclick={() => {
              links.windowsOnly = false;
              links.main = 1;
              links.other = 1;
              links.listenTo = links.comparing ? 'both' : 'current';
              for (const x of links.slots) links.volume(x.id, 1);
            }}
          >
            All hitsounds
          </Button>
          <Note>One music track · Play and seek in any window</Note>
        </Layout>
      {/if}
      {#each links.slots as win (win.id)}
        <Layout kind="row">
          {#if links.attempts.length}
            <Select
              label={'Window ' + win.id + ' replay'}
              options={links.attempts}
              bind:value={
                () => links.slots.find((item) => item.id === win.id)?.attempt ?? 'follow',
                (v) => links.selectAttempt(win.id, v)
              }
            />
          {/if}
          <SearchPicker
            label={'Window ' + win.id + ' skin'}
            searchLabel="Search skins"
            placeholder="Skin name, author or client…"
            options={choices}
            disabled={busy}
            bind:value={
              () => links.slots.find((item) => item.id === win.id)?.source ?? 'main',
              (v) => void run(() => links.change(win.id, v))
            }
          />
          <MediaControl
            label={'Window ' + win.id + ' hitsounds'}
            bind:value={
              () => links.slots.find((item) => item.id === win.id)?.gain ?? 0,
              (v) => links.volume(win.id, Number(v))
            }
          />
          <Button
            size="sm"
            variant="outline"
            onclick={() => {
              links.windowsOnly = true;
              for (const x of links.slots) links.volume(x.id, x.id === win.id ? 1 : 0);
            }}
          >
            Solo {win.id}
          </Button>
          <Button size="sm" variant="ghost" onclick={() => links.close(win.id)}>
            Close window {win.id}
          </Button>
        </Layout>
      {/each}
    </Layout>
  {/if}
{/if}
