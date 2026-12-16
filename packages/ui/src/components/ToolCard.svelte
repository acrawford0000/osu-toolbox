<script lang="ts">
  import type { Snippet } from 'svelte';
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
    illustration?: 'scores' | 'chart' | 'timing';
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
  <svg
    aria-hidden="true"
    viewBox="0 0 428 304"
    fill="none"
    class="hidden w-[36%] max-w-md shrink-0 self-stretch text-primary @min-[26rem]:block"
  >
    {#if illustration === 'chart'}
      <g stroke="currentColor" stroke-width="2">
        {#each [60, 120, 180, 240] as y (y)}<path d={'M12 ' + y + 'h388'} opacity=".16" />{/each}
        <path
          d="M22 222 88 212 153 155 202 163 272 98 340 85 412 38"
          stroke-width="6"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
        <path
          d="M22 160 88 145 153 181 202 188 272 145 340 160 412 111"
          stroke-width="5"
          stroke-linecap="round"
          stroke-linejoin="round"
          stroke="var(--chart-1)"
          opacity=".75"
        />
        <path d="M272 26V269" stroke-dasharray="5 8" />
        <circle cx="272" cy="98" r="15" fill="var(--card)" stroke-width="5" />
        <circle
          cx="272"
          cy="145"
          r="12"
          fill="var(--card)"
          stroke="var(--chart-1)"
          stroke-width="5"
        />
      </g>
    {:else if illustration === 'timing'}
      <g stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">
        {#each [62, 122, 182, 242] as y (y)}
          <path d={'M22 ' + y + 'h362'} stroke-width="3" opacity=".22" />
        {/each}
        <path d="M228 24V280" stroke-width="3" stroke-dasharray="5 8" opacity=".75" />
        {#each [[58, 62], [228, 62], [338, 62], [120, 122], [286, 122], [78, 182], [294, 182], [158, 242], [228, 242], [368, 242]] as point (point.join(','))}
          <circle cx={point[0]} cy={point[1]} r="11" fill="var(--card)" stroke-width="4" />
        {/each}
        <path
          d="M58 122h62M131 182h40M289 242h35"
          stroke="var(--chart-1)"
          stroke-width="12"
          opacity=".75"
        />
        <circle cx="228" cy="182" r="53" fill="currentColor" opacity=".09" />
        <circle cx="228" cy="182" r="36" stroke-width="4" fill="var(--card)" />
        <path d="m212 181 11 11 21-23" stroke-width="7" />
        <path d="m217 19 11 12 11-12Z" fill="currentColor" />
      </g>
    {:else}
      <circle cx="245" cy="150" r="147" fill="currentColor" opacity=".035" />
      <g stroke="currentColor">
        <circle cx="245" cy="150" r="120" opacity=".12" />

        <circle cx="245" cy="150" r="173" opacity=".15" stroke-dasharray="3 7" />
        <path
          d="M51 206 166 95Q207 54 248 96L332 184"
          stroke-width="72"
          stroke-linecap="round"
          opacity=".09"
        />
        <path
          d="M51 206 166 95Q207 54 248 96L332 184"
          stroke-dasharray="3 9"
          stroke-linecap="round"
          stroke-width="3"
          opacity=".6"
        />
        {#each [[51, 206], [207, 78], [332, 184]] as point (point[0])}
          <g transform={'translate(' + point.join(' ') + ')'}>
            <circle r="47" opacity=".3" />
            <circle r="35" fill="var(--card)" stroke-width="2.5" />
            <circle r="28" fill="currentColor" opacity=".16" />
            <circle r="8" fill="currentColor" />
          </g>
        {/each}
        <circle cx="332" cy="184" r="65" opacity=".55" />
        <path
          d="M140 228v18m-9-9h18M311 48v12m-6-6h12M74 74v10m-5-5h10"
          stroke-width="3"
          stroke-linecap="round"
        />
      </g>
    {/if}
  </svg>
</section>
