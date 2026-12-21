<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  let {
    src,
    heading,
    byline,
    detail,
    rating,
    tag,
    actions,
    size = 'card',
  }: {
    src?: string;
    heading: string;
    byline: string;
    detail?: string;
    rating?: string;
    tag?: string;
    actions?: Snippet;
    size?: 'thumb' | 'tile' | 'card' | 'hero' | 'compact' | 'banner' | 'preview';
  } = $props();
  let failed = $state('');
</script>

<span
  class={[
    'relative isolate flex min-w-0 overflow-hidden bg-sidebar text-media-ink text-left',
    size === 'thumb' ? 'w-16 h-11 shrink-0 rounded-md' : 'flex-col',
    size !== 'thumb' && size !== 'preview' && 'justify-end',
    size === 'tile' && 'size-full rounded-lg',
    size === 'hero' && 'h-[164px]',
    size === 'banner' && 'min-h-32 rounded-xl p-5 sm:p-6',
    size === 'preview' && 'min-h-32 justify-center px-5 py-4',
    size === 'card' && 'h-[clamp(148px,18.5vh,222px)]',
    size === 'compact' && 'h-[clamp(130px,14.6vh,188px)]',
  ]}
>
  {#if src && src !== failed}
    <img
      alt=""
      {src}
      decoding={size === 'preview' ? 'async' : undefined}
      onerror={() => {
        failed = src ?? '';
      }}
      class="absolute inset-0 size-full -z-20 object-cover"
    />
  {:else}
    <span
      class="absolute inset-0 -z-20 grid place-items-center bg-linear-to-tr from-sidebar via-accent to-secondary text-primary"
    >
      {#if size !== 'banner'}<Icon name="Music" size={size === 'thumb' ? 18 : 32} />{/if}
    </span>
  {/if}
  {#if size === 'preview'}
    <span
      class="absolute inset-0 -z-10 bg-linear-to-r from-media-shade/95 via-media-shade/75 via-70% to-media-shade/25"
    ></span>
    <span class="flex items-center justify-between gap-4">
      <span class="min-w-0 max-w-[85%] grid gap-1 drop-shadow-md">
        {#if detail}<span class="truncate text-xs font-semibold">{detail}</span>{/if}
        <strong
          class="text-xl leading-tight tracking-tight wrap-anywhere line-clamp-2"
          title={heading}
        >
          {heading}
        </strong>
        <span class="text-sm font-medium wrap-anywhere">{byline}</span>
      </span>
      <span class="grid size-8 shrink-0 place-items-center rounded-full bg-media-shade/70">
        <Icon name="ChevronRight" size={18} />
      </span>
    </span>
  {:else if size === 'banner'}
    <span
      class={[
        'absolute inset-0 -z-10 bg-linear-to-r from-media-shade/95',
        actions
          ? 'via-media-shade/25 to-media-shade/20'
          : 'via-media-shade/75 via-70% to-media-shade/40',
      ]}
    ></span>
    <span class="flex flex-wrap justify-between gap-4 items-center">
      <span class="min-w-0 grid gap-1 drop-shadow-md">
        {#if detail}<span class="text-xs font-semibold">{detail}</span>{/if}
        <strong class="text-2xl sm:text-3xl tracking-tight wrap-anywhere">{heading}</strong>
        <span class="text-sm font-medium wrap-anywhere">{byline}</span>
      </span>
      <span class="flex flex-wrap gap-2 text-foreground">{@render actions?.()}</span>
    </span>
  {:else if size !== 'thumb' && size !== 'tile'}
    <span
      class="absolute inset-0 -z-10 bg-linear-to-t from-media-shade/95 via-media-shade/65 via-35% to-transparent"
    ></span>
    <span
      class="absolute flex items-start justify-between gap-2 inset-x-3 top-3 text-xs font-semibold"
    >
      {#if rating}<span class="flex items-center gap-1 rounded-md bg-media-shade/80 px-2 py-1">
          <Icon name="Star" size={14} />{rating}
        </span>{/if}
      {#if tag}<span
          class="truncate ml-auto max-w-[60%] rounded-md bg-media-shade/80 px-2 py-1"
          title={tag}
        >
          {tag}
        </span>{/if}
    </span>
    <span class="grid gap-0.5 px-4 pb-3.5 text-xs font-medium drop-shadow-md">
      <span class="truncate">{byline}</span>
      <strong
        title={heading}
        class={[
          'truncate leading-tight font-semibold tracking-tight',
          size === 'hero' ? 'text-2xl' : 'text-xl',
        ]}
      >
        {heading}
      </strong>
      {#if detail}<span class="truncate" title={detail}>{detail}</span>{/if}
    </span>
  {/if}
</span>
