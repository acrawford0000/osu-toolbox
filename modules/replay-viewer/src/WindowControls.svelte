<script lang="ts">
  import { Layout, Button, Note, Icon } from '@osu-toolbox/ui';
  import WindowMixer from './WindowMixer.svelte';
  import { mix, mixer } from './mixer';
  import type { Linked } from './linked.svelte';
  import type { InstalledSkin } from './model';
  import { message } from './player.svelte';
  import type { Snippet } from 'svelte';
  let {
    links,
    installed,
    children,
    actions,
    detached = false,
  }: {
    links: Linked;
    installed?: InstalledSkin[];
    children?: Snippet;
    actions?: Snippet;
    detached?: boolean;
  } = $props();
  let expanded = $state(false);
  const toggleId = $props.id();
  function collapse() {
    expanded = false;
    document.getElementById(toggleId)?.focus({ preventScroll: true });
  }
  let busy = $state(false);
  const controls = $derived(mixer(links, busy));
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
    {#if links.viewer.popout && !detached}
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
  {#if expanded && !detached}
    {#if links.session.enabled && links.p.map}
      <Layout kind="row">
        <Button size="sm" variant="outline" onclick={() => (links.p.page = 'windows')}>
          <Icon name="Monitor" />Manage windows
        </Button>
        <Button
          size="sm"
          variant="outline"
          onclick={() => {
            links.p.page = 'windows';
            void links.session.grids.open();
          }}
          disabled={links.full || links.session.grids.busy}
        >
          Open replay grid
        </Button>
        <Button
          size="sm"
          variant="outline"
          disabled={links.full || links.session.busy}
          onclick={() => links.session.openSearch('', 'window')}
        >
          <Icon name="Plus" />Add another replay
        </Button>
      </Layout>
    {/if}
    <WindowMixer
      skinSearch={links.session.skinSearch}
      links={controls}
      send={(a) => void run(() => mix(links, a))}
      {collapse}
      {actions}
    />
  {/if}
{/if}
