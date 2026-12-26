<script lang="ts">
  import type { Snippet } from 'svelte';
  import ToolArt from './ToolIllustration.svelte';
  import type { ToolIllustration } from '../home';
  import Icon, { type IconName } from './Icon.svelte';

  let {
    title,
    description,
    icon,
    illustration = 'scores',
    actions,
  }: {
    title: string;
    description: string;
    icon: IconName;
    illustration?: ToolIllustration;
    actions: Snippet;
  } = $props();
</script>

<section
  class="@container relative isolate flex min-w-0 items-center justify-between overflow-hidden rounded-2xl border bg-card"
>
  <div class="flex min-w-0 flex-1 flex-col justify-between self-stretch gap-6 p-6 @min-[34rem]:p-9">
    <div class="grid gap-3">
      <span class="mb-1 grid size-12 place-items-center rounded-xl bg-accent text-primary">
        <Icon name={icon} size={24} />
      </span>
      <h2 class="text-2xl font-semibold tracking-tight">{title}</h2>
      <p class="max-w-md text-base leading-relaxed text-muted-foreground wrap-anywhere">
        {description}
      </p>
    </div>
    <div class="flex flex-wrap items-center gap-3">{@render actions()}</div>
  </div>
  <ToolArt
    {illustration}
    class="hidden w-[36%] max-w-md shrink-0 self-stretch text-primary @min-[26rem]:block"
  />
</section>
