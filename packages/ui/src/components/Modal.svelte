<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Button } from './ui/button';
  import * as Dialog from './ui/dialog';
  import Icon from './Icon.svelte';

  let {
    open = $bindable(false),
    title,
    description,
    returnFocus,
    actions,
    children,
  }: {
    open?: boolean;
    title: string;
    description: string;
    returnFocus?: () => HTMLElement | null;
    actions?: Snippet;
    children: Snippet;
  } = $props();

  let content = $state<HTMLDivElement | null>(null);
  let close = $state<HTMLButtonElement | null>(null);

  export function resetScroll(focus = false) {
    content?.scrollTo(0, 0);
    if (focus) close?.focus({ preventScroll: true });
  }
  function restore(event: Event) {
    const target = returnFocus?.();
    if (!target?.isConnected) return;
    event.preventDefault();
    target.focus({ preventScroll: true });
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Content
    bind:ref={content}
    showCloseButton={false}
    onOpenAutoFocus={(event) => {
      event.preventDefault();
      resetScroll(true);
    }}
    onCloseAutoFocus={restore}
    class="grid-cols-1 gap-0 p-0 sm:max-w-3xl max-h-[94dvh] overscroll-contain wrap-anywhere scroll-pt-16 max-[21rem]:scroll-pt-24"
  >
    <div
      class="sticky top-0 z-10 flex flex-wrap items-center gap-x-2 gap-y-1 border-b bg-popover py-2 pr-2 pl-4"
    >
      <Dialog.Title class="min-w-0 flex-1 font-semibold leading-tight">{title}</Dialog.Title>
      <Dialog.Description class="sr-only">{description}</Dialog.Description>
      {#if actions}
        <div
          class="flex min-w-0 items-center justify-center gap-2 max-[21rem]:order-last max-[21rem]:basis-full"
        >
          {@render actions()}
        </div>
      {/if}
      <Dialog.Close>
        {#snippet child({ props })}
          <Button bind:ref={close} variant="ghost" size="icon-sm" aria-label="Close" {...props}>
            <Icon name="X" />
          </Button>
        {/snippet}
      </Dialog.Close>
    </div>
    <div class="min-w-0">
      {@render children()}
    </div>
  </Dialog.Content>
</Dialog.Root>
