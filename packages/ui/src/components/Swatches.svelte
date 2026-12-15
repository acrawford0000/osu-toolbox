<script lang="ts">
  const tokens = [
    'accent',
    'accent-foreground',
    'background',
    'border',
    'brand',
    'card',
    'card-foreground',
    'chart-1',
    'chart-2',
    'chart-3',
    'chart-4',
    'chart-5',
    'chart-axis',
    'chart-background',
    'chart-cursor',
    'chart-grid',
    'destructive',
    'destructive-foreground',
    'field',
    'foreground',
    'info',
    'info-foreground',
    'input',
    'media-ink',
    'media-shade',
    'muted',
    'muted-foreground',
    'popover',
    'popover-foreground',
    'primary',
    'primary-foreground',
    'ring',
    'scrim',
    'secondary',
    'secondary-foreground',
    'sidebar',
    'sidebar-accent',
    'sidebar-accent-foreground',
    'sidebar-border',
    'sidebar-foreground',
    'sidebar-primary',
    'sidebar-primary-foreground',
    'sidebar-ring',
    'success',
    'success-foreground',
    'warning',
    'warning-foreground',
  ];
</script>

<ul class="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-5">
  {#each tokens as token (token)}
    <li class="flex flex-col gap-2 min-w-0">
      <div class="h-16 rounded-lg border" style:background-color={'var(--' + token + ')'}></div>
      <code class="text-xs break-all">--{token}</code>
    </li>
  {/each}
</ul>
