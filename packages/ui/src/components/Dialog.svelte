<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Button } from './ui/button';
  import * as Modal from './ui/dialog';
  import Icon, { type IconName } from './Icon.svelte';
  let {
    trigger,
    triggerLabel,
    title,
    description,
    icon,
    children,
    confirm,
    onconfirm,
    destructive = false,
  }: {
    trigger: string;
    triggerLabel?: string;
    title: string;
    description: string;
    icon?: IconName;
    children?: Snippet;
    confirm?: string;
    onconfirm?: () => void;
    destructive?: boolean;
  } = $props();
</script>

<Modal.Root>
  <Modal.Trigger>
    {#snippet child({ props })}
      <Button variant="secondary" {...props} aria-label={triggerLabel}>
        {#if icon}<Icon name={icon} />{/if}{trigger}
      </Button>
    {/snippet}
  </Modal.Trigger>
  <Modal.Content class="wrap-anywhere">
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
        <Modal.Close onclick={onconfirm}>
          {#snippet child({ props })}
            <Button variant={destructive ? 'destructive' : 'default'} {...props}>{confirm}</Button>
          {/snippet}
        </Modal.Close>
      {/if}
    </Modal.Footer>
  </Modal.Content>
</Modal.Root>
