<script lang="ts">
  import { Button } from './ui/button';
  import Icon from './Icon.svelte';
  import Layout from './Layout.svelte';
  import Note from './Note.svelte';

  type Option = { value: string; label: string; title: string };
  let {
    label,
    modes,
    options,
    exclusive,
    more,
    activeCondition,
    visible = 11,
    selection = $bindable({ values: [], strict: false }),
  }: {
    label: string;
    modes: readonly [string, string];
    options: Option[];
    exclusive?: string;
    more: string;
    activeCondition?: { label: string; hint: string; clearLabel: string; clear: () => void };
    visible?: number;
    selection?: { values: string[]; strict: boolean };
  } = $props();
  let expanded = $state(false);
  let group: HTMLFieldSetElement;

  // Clear and a collapsed extra choice disappear when deselected.
  function restoreFocus() {
    const moreButton = group.querySelector<HTMLButtonElement>('button[aria-expanded]');
    (moreButton ?? group.querySelector('button'))?.focus();
  }

  function toggle(value: string, index: number) {
    const previous = selection.values;
    if (!expanded && index >= visible && previous.includes(value)) restoreFocus();
    const values = previous.includes(value)
      ? previous.filter((v) => v !== value)
      : value === exclusive
        ? [value]
        : [...previous.filter((v) => v !== exclusive), value];
    selection = { ...selection, values };
  }
</script>

<fieldset bind:this={group} class="grid min-w-0 gap-2">
  <legend class="sr-only">{label}</legend>
  {#if activeCondition}
    <Layout kind="row">
      <Note>{activeCondition.label} · {activeCondition.hint}</Note>
      <Button
        size="sm"
        variant="outline"
        onclick={() => {
          group.querySelector<HTMLButtonElement>('[role="group"] button')?.focus();
          activeCondition?.clear();
        }}
      >
        {activeCondition.clearLabel}
      </Button>
    </Layout>
  {/if}
  <Layout kind="row">
    <span class="text-sm font-medium">{label}</span>
    <div
      class="inline-flex rounded-lg border border-input p-0.5"
      role="group"
      aria-label={'Match ' + label.toLowerCase()}
    >
      {#each modes as mode, index (mode)}
        {@const pressed = selection.strict === (index === 1)}
        <Button
          size="sm"
          variant={pressed ? 'default' : 'ghost'}
          disabled={!!activeCondition && index === 1}
          aria-pressed={pressed}
          onclick={() => (selection = { ...selection, strict: index === 1 })}
        >
          {mode}
        </Button>
      {/each}
    </div>
    {#each options as option, i (option.value)}
      {@const pressed = selection.values.includes(option.value)}
      {#if expanded || i < visible || pressed}
        <Button
          variant={pressed ? 'default' : 'outline'}
          size="sm"
          class="relative min-w-12 px-3.5"
          disabled={!!activeCondition && option.value === exclusive}
          aria-pressed={pressed}
          title={option.title}
          onclick={() => toggle(option.value, i)}
        >
          {#if pressed}
            <span class="absolute left-0.5"><Icon name="Check" size={14} /></span>
          {/if}
          <span class:translate-x-1={pressed}>{option.label}</span>
        </Button>
      {/if}
    {/each}
    {#if options.length > visible}
      <Button
        size="sm"
        variant="ghost"
        aria-expanded={expanded}
        onclick={() => (expanded = !expanded)}
      >
        {more}<Icon name={expanded ? 'ChevronUp' : 'ChevronDown'} size={14} />
      </Button>
    {/if}
    {#if selection.values.length}
      <Button
        size="sm"
        variant="ghost"
        aria-label={(activeCondition ? 'Clear individual ' : 'Clear ') + label.toLowerCase()}
        onclick={() => {
          restoreFocus();
          selection = { ...selection, values: [] };
        }}
      >
        <Icon name="X" size={14} />{activeCondition ? 'Clear individual' : 'Clear'}
      </Button>
    {/if}
  </Layout>
</fieldset>
