<script lang="ts">
  import { onMount } from 'svelte';
  import MediaControl from './MediaControl.svelte';
  let {
    music = $bindable(),
    effects = $bindable(),
    active = true,
  }: { music: number; effects: number; active?: boolean } = $props();
  let open = $state(false);
  let panel = $state<HTMLElement>();
  let timer: ReturnType<typeof setTimeout>;
  function hide() {
    clearTimeout(timer);
    timer = setTimeout(() => {
      if (!panel?.matches(':hover, :focus-within')) open = false;
    }, 1600);
  }
  onMount(() => {
    function wheel(e: WheelEvent) {
      if (
        !active ||
        !e.deltaY ||
        document.querySelector('dialog[open],[role=dialog][data-state=open]')
      )
        return;
      const target = e.target instanceof Element ? e.target : null;
      const inside = !!panel?.contains(target);
      if (!e.altKey && !inside) return;
      e.preventDefault();
      open = true;
      const step = Math.sign(e.deltaY) * 0.02;
      const change = (v: number) => Math.max(0, Math.min(1, Math.round((v - step) * 100) / 100));
      if (inside && target?.closest('[data-effects]')) effects = change(effects);
      else music = change(music);
      hide();
    }
    window.addEventListener('wheel', wheel, { passive: false });
    return () => {
      clearTimeout(timer);
      window.removeEventListener('wheel', wheel);
    };
  });
</script>

{#if open && active}
  <section
    bind:this={panel}
    aria-label="Playback volume"
    class="fixed top-16 right-6 z-50 w-72 max-w-[88vw] rounded-xl border bg-background p-4 shadow-xl"
    onpointerleave={hide}
    onfocusout={hide}
  >
    <MediaControl label="Music" bind:value={music} />
    <div data-effects><MediaControl label="Hitsounds" bind:value={effects} /></div>
  </section>
{/if}
