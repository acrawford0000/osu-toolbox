<script lang="ts">
  import { onMount } from 'svelte';
  import { applyTheme, readTheme, saveTheme, themeNames, type Theme } from '../theme';
  import Icon from './Icon.svelte';
  import { Button } from './ui/button';
  import * as Modal from './ui/dialog';

  const choices = Object.keys(themeNames) as Theme[];
  let theme = $state<Theme>('system');
  let saved = $state(true);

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
  <Modal.Root>
    <Modal.Trigger>
      {#snippet child({ props })}
        <Button variant="ghost" aria-label={'Change theme, ' + themeNames[theme]} {...props}>
          <span class="text-primary"><Icon name="Palette" size={18} /></span>
          <span class="hidden sm:inline">{themeNames[theme]}</span>
          <span class="sm:hidden">Theme</span>
          <Icon name="ChevronDown" size={14} />
        </Button>
      {/snippet}
    </Modal.Trigger>
    <Modal.Content class="p-6 sm:max-w-xl">
      <Modal.Header>
        <Modal.Title>Choose a theme</Modal.Title>
        <Modal.Description>System follows your device’s light or dark setting.</Modal.Description>
      </Modal.Header>
      <div class="grid gap-2 sm:grid-cols-2">
        {#each choices as choice (choice)}
          <Modal.Close onclick={() => choose(choice)}>
            {#snippet child({ props })}
              <Button
                {...props}
                variant="ghost"
                aria-pressed={theme === choice}
                class="h-13 justify-start border-border px-3 text-sm gap-3 aria-pressed:border-primary aria-pressed:bg-accent"
              >
                {#if choice === 'system'}
                  <span class="grid place-items-center w-12">
                    <Icon name="Monitor" size={20} />
                  </span>
                {:else}
                  <span
                    data-swatch={choice}
                    aria-hidden="true"
                    class="inline-flex h-6 w-12 overflow-hidden rounded-sm border"
                  >
                    <span class="flex-1 bg-background"></span>
                    <span class="flex-1 bg-brand"></span>
                    <span class="flex-1 bg-foreground"></span>
                  </span>
                {/if}
                {themeNames[choice]}
                {#if theme === choice}<span class="ml-auto text-primary">
                    <Icon name="Check" />
                  </span>{/if}
              </Button>
            {/snippet}
          </Modal.Close>
        {/each}
      </div>
    </Modal.Content>
  </Modal.Root>
  {#if !saved}<span class="text-xs text-muted-foreground" role="status">
      Theme applies until you close this window.
    </span>{/if}
</div>
