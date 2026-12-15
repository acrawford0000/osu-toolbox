<script lang="ts">
  import type { Snippet } from 'svelte';
  let { title, description, action }: { title: string; description: string; action?: Snippet } =
    $props();
</script>

<section
  class="relative isolate grid min-h-[60dvh] place-content-center justify-items-center gap-4 rounded-xl border bg-card px-6 py-12 text-center"
>
  <svg
    width="252"
    height="144"
    viewBox="0 0 252 144"
    fill="none"
    aria-hidden="true"
    class="text-primary max-w-full"
  >
    <g stroke="currentColor" opacity=".25">
      <ellipse
        cx="126"
        cy="78"
        rx="113"
        ry="37"
        transform="rotate(-15 126 78)"
        stroke-dasharray="4 5"
      />
      <circle cx="126" cy="72" r="64" /><circle cx="126" cy="72" r="53" />
    </g>
    <g stroke="currentColor" stroke-width="2.75" stroke-linecap="round" stroke-linejoin="round">
      <path d="M44 33v12m-6-6h12m158 53v12m-6-6h12M175 18v8m-4-4h8" />
      <circle cx="197" cy="46" r="4" /><circle cx="58" cy="102" r="3" />
      <g transform="rotate(-9 126 75)">
        <path d="M109 54V44a5 5 0 0 1 5-5h24a5 5 0 0 1 5 5v10" stroke-width="5" />
        <rect x="82" y="53" width="88" height="57" rx="9" fill="var(--accent)" />
        <path d="M82 75q44 16 88 0" />
        <circle cx="126" cy="82" r="12" fill="var(--card)" />
        <circle cx="126" cy="82" r="4" fill="currentColor" />
      </g>
    </g>
  </svg>
  <div class="grid gap-2">
    <h2 class="text-2xl font-semibold tracking-tight">{title}</h2>
    <p class="max-w-sm text-muted-foreground leading-relaxed">{description}</p>
  </div>
  {@render action?.()}
</section>
