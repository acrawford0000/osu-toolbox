<script lang="ts">
  import Icon from './Icon.svelte';
  let {
    src,
    heading,
    byline,
    detail,
    rating,
    tag,
    size = 'card',
  }: {
    src?: string;
    heading: string;
    byline: string;
    detail?: string;
    rating?: string;
    tag?: string;
    size?: 'thumb' | 'card' | 'hero' | 'compact';
  } = $props();
  let failed = $state('');
</script>

<span
  class={[
    'relative isolate flex min-w-0 overflow-hidden bg-sidebar text-media-ink text-left',
    size === 'thumb' ? 'w-16 h-11 shrink-0 rounded-md' : 'flex-col justify-end',
    size === 'hero' && 'h-[164px]',
    size === 'card' && 'h-[clamp(148px,18.5vh,222px)]',
    size === 'compact' && 'h-[clamp(130px,14.6vh,188px)]',
  ]}
>
  {#if src && src !== failed}
    <img
      alt=""
      {src}
      onerror={() => {
        failed = src ?? '';
      }}
      class="absolute inset-0 size-full -z-20 object-cover"
    />
  {:else}
    <span
      class="absolute inset-0 -z-20 grid place-items-center bg-linear-to-tr from-sidebar via-accent to-secondary text-primary"
    >
      <Icon name="Music" size={size === 'thumb' ? 18 : 32} />
    </span>
  {/if}
  {#if size !== 'thumb'}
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
