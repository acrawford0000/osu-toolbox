<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Button, type ButtonVariant } from './ui/button';
  import * as Modal from './ui/dialog';
  import Icon, { type IconName } from './Icon.svelte';
  let {
    trigger,
    triggerLabel,
    iconOnly = false,
    title,
    description,
    icon,
    children,
    confirm,
    onconfirm,
    destructive = false,
    open = $bindable(false),
    variant = 'secondary',
    wide = false,
    disabled = false,
  }: {
    trigger: string;
    triggerLabel?: string;
    iconOnly?: boolean;
    title: string;
    description: string;
    icon?: IconName;
    children?: Snippet;
    confirm?: string;
    onconfirm?: () => void;
    destructive?: boolean;
    open?: boolean;
    variant?: ButtonVariant;
    wide?: boolean;
    disabled?: boolean;
  } = $props();
</script>

<Modal.Root bind:open>
  <Modal.Trigger {disabled}>
    {#snippet child({ props })}
      <Button
        {variant}
        {...props}
        size={iconOnly && icon ? 'icon-sm' : 'default'}
        aria-label={triggerLabel ?? (iconOnly ? trigger : undefined)}
        title={iconOnly ? trigger : undefined}
      >
        {#if icon}<Icon name={icon} />{/if}{#if !iconOnly || !icon}{trigger}{/if}
      </Button>
    {/snippet}
  </Modal.Trigger>
  <Modal.Content class={wide ? 'wrap-anywhere sm:max-w-3xl' : 'wrap-anywhere'}>
    <Modal.Header>
      <Modal.Title class="pr-8">{title}</Modal.Title>
      <Modal.Description>{description}</Modal.Description>
    </Modal.Header>
    {@render children?.()}
    <Modal.Footer>
      <Modal.Close>
        {#snippet child({ props })}
          <Button variant="outline" {...props}>{confirm ? 'Cancel' : 'Done'}</Button>
        {/snippet}
      </Modal.Close>
      {#if confirm}
        <Button
          variant={destructive ? 'destructive' : 'default'}
          {disabled}
          onclick={() => {
            onconfirm?.();
            open = false;
          }}
        >
          {confirm}
        </Button>
      {/if}
    </Modal.Footer>
  </Modal.Content>
</Modal.Root>
