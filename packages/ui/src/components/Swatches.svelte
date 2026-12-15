<script lang="ts">
  const tokens = [
    'background',
    'card',
    'foreground',
    'muted-foreground',
    'primary',
    'primary-foreground',
    'secondary',
    'accent',
    'muted',
    'border',
    'input',
    'ring',
    'success',
    'destructive',
    'scrim',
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
