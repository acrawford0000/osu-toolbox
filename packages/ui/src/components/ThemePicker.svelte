<script lang="ts">
  import { onMount } from 'svelte';
  import { applyTheme, readTheme, saveTheme, type Theme } from '../theme';
  import Icon from './Icon.svelte';
  import { Button } from './ui/button';
  let theme = $state<Theme>('system');
  let saved = $state(true);

  const choices = [
    { value: 'system', name: 'Monitor', label: 'System' },
    { value: 'light', name: 'Sun', label: 'Light' },
    { value: 'dark', name: 'Moon', label: 'Dark' },
  ] as const;

  onMount(() => {
    theme = readTheme();
    const media = matchMedia('(prefers-color-scheme: dark)');
    function sync() {
      if (theme === 'system') applyTheme(theme);
    }
    sync();
    media.addEventListener('change', sync);
    return () => media.removeEventListener('change', sync);
  });

  function choose(next: Theme) {
    theme = next;
    saved = saveTheme(next);
  }
</script>

<div class="flex flex-col items-end gap-1">
  <div
    class="inline-flex rounded-xl border bg-background p-1 gap-0.5"
    role="group"
    aria-label="Theme"
  >
    {#each choices as choice (choice.value)}
      <Button
        size="icon-sm"
        variant="ghost"
        aria-pressed={theme === choice.value}
        aria-label={choice.label + ' theme'}
        title={choice.label + ' theme'}
        class="text-muted-foreground aria-pressed:bg-secondary aria-pressed:text-foreground"
        onclick={() => choose(choice.value)}
      >
        <Icon name={choice.name} />
      </Button>
    {/each}
  </div>
  {#if !saved}<span class="text-xs text-muted-foreground" role="status">
      Theme applies until you close this window.
    </span>{/if}
</div>
