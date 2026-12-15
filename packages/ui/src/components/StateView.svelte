<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  let {
    kind = 'empty',
    title,
    description,
    action,
  }: {
    kind?: 'empty' | 'loading' | 'error';
    title: string;
    description?: string;
    action?: Snippet;
  } = $props();
</script>

<div class="flex flex-col items-center gap-2 px-4 py-8 text-center">
  <div role={kind === 'error' ? 'alert' : 'status'} class="grid justify-items-center gap-2">
    <span
      class={[
        'mb-2 grid size-12 place-items-center rounded-xl',
        kind === 'error' ? 'bg-destructive/10 text-destructive' : 'bg-accent text-primary',
      ]}
    >
      {#if kind === 'loading'}<span class="motion-safe:animate-spin">
          <Icon name="LoaderCircle" size={24} />
        </span>
      {:else}<Icon name={kind === 'error' ? 'CircleAlert' : 'Layers'} size={24} />{/if}
    </span>
    <h2 class="text-lg font-semibold tracking-tight">{title}</h2>
    {#if description}<p class="max-w-sm text-muted-foreground leading-relaxed">
        {description}
      </p>{/if}
  </div>
  {#if action}<div class="mt-2">{@render action()}</div>{/if}
</div>
