<script lang="ts">
  import { Layout, Note, AssetTile, Button, MediaControl, PreviewFrame } from '@osu-toolbox/ui';
  import { builtins } from '@osu-toolbox/module-replay-viewer/studio';
  import type { Studio } from './studio.svelte';
  import type { display } from './mixer';
  import { SongScene } from './song';
  type Art = ReturnType<typeof display>;
  let {
    s,
    target,
    base,
    preview,
    name,
  }: { s: Studio; target: string; base?: Art; preview: Art; name: string } = $props();
  let contextual = $derived(
    s.draft!.client === 'stable' &&
      /^(menu-back|menu-button-background|selection-(mode|mods|options|random)(-over)?|selection-mod-(?!touchdevice|freemodallowed|target)[a-z0-9]+|songselect-(top|bottom))$/.test(
        target,
      ),
  );
  let scene = $state(true);
  let override = $state<boolean>();
  let playing = $derived(override ?? s.motion !== 'off');
  let frame = $state(0);
  let count = $derived(Math.max(preview.count, base?.count ?? 0, 1));
  let fps = $derived(preview.fps || base?.fps || 1);
  let alternate = $state(false);
  let visible = $state(false);
  let left = $state<HTMLCanvasElement>(),
    right = $state<HTMLCanvasElement>();

  function src(art: Art | undefined) {
    return art?.frames[frame % art.frames.length] ?? art?.src;
  }
  $effect(() => {
    if (!left) return;
    const io = new IntersectionObserver(([entry]) => (visible = !!entry?.isIntersecting));
    io.observe(left);
    return () => io.disconnect();
  });
  $effect(() => {
    if (!playing || count < 2 || (left && !visible)) return;
    const total = count,
      rate = fps;
    const timer = setInterval(
      () => {
        if (!document.hidden) frame = (frame + 1) % total;
      },
      Math.max(16, 1000 / rate),
    );
    return () => clearInterval(timer);
  });
  function draw(canvas: HTMLCanvasElement | undefined, url: string | undefined, density = 1) {
    if (!canvas) return;
    const mode = s.mode,
      key = target;
    const song = new SongScene();
    if (key.startsWith('selection-mod-')) {
      song.showMods(mode);
      song.toggleMod(key.slice('selection-mod-'.length));
    }
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    let cancelled = false;
    function render(image?: HTMLImageElement) {
      if (cancelled || !ctx) return;
      ctx.canvas.width = 720;
      ctx.canvas.height = 405;
      song.draw(
        ctx,
        {
          ...builtins[0]!,
          images: image ? { [key.replace(/-over$/, '')]: image } : {},
          density: { [key.replace(/-over$/, '')]: density },
          animations: {},
        },
        mode,
        0,
      );
    }
    if (!url) render();
    else {
      const img = new Image();
      img.src = url;
      void img.decode().then(
        () => render(img),
        () => render(),
      );
    }
    return () => {
      cancelled = true;
    };
  }
  $effect(() => draw(left, src(base), base?.density));
  $effect(() => draw(right, src(preview), preview.density));
</script>

<Layout kind="duo">
  {#if contextual && scene}
    <Layout kind="tight">
      <strong>Current · {s.draft!.name}</strong><PreviewFrame
        label="Current song select"
        bind:canvas={left}
      /><Note>{base?.info ?? 'Game fallback'}</Note>
    </Layout>
    <Layout kind="tight">
      <strong>Candidate · {name}</strong><PreviewFrame
        label="Candidate song select"
        bind:canvas={right}
      /><Note>{preview.info}</Note>
    </Layout>
  {:else}
    <AssetTile
      large
      {alternate}
      label={'Current · ' + s.draft!.name}
      src={src(base)}
      detail={base?.info ?? 'Game fallback'}
      onclick={() => (alternate = !alternate)}
    />
    <AssetTile
      large
      {alternate}
      label={'Candidate · ' + name}
      src={src(preview)}
      detail={preview.info}
      onclick={() => (alternate = !alternate)}
    />
  {/if}
</Layout>
{#if count > 1 || contextual}
  <Layout kind="row">
    {#if count > 1}
      <Button size="sm" variant="outline" onclick={() => (override = !playing)}>
        {playing ? 'Pause animation' : 'Play animation'}
      </Button>
      <MediaControl
        label={'Frame ' + (frame + 1) + ' / ' + count}
        showValue={false}
        min={0}
        max={count - 1}
        step={1}
        bind:value={
          () => frame,
          (v) => {
            override = false;
            frame = Number(v);
          }
        }
      />
    {/if}
    {#if contextual}<Button size="sm" variant="ghost" onclick={() => (scene = !scene)}>
        {scene ? 'View artwork' : 'View in song select'}
      </Button>{/if}
  </Layout>
{/if}
