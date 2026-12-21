<script lang="ts">
  import { AssetTile, Button, Checkbox, Layout, RangeField, Select, Note } from '@osu-toolbox/ui';
  import {
    animationGroups,
    animationTiming,
    animationFps,
    staticAnimation,
    retimeAnimation,
    setAnimationFps,
  } from './animation';
  import { resizeArtwork } from './artwork';
  import { artworkSize } from './artwork-pixels';
  import { display, groupSlots, keyOf, slot } from './mixer';
  import type { Studio } from './studio.svelte';
  import type { Files } from './desktop';
  import { imageUrl } from './draft';
  import { untrack } from 'svelte';
  let { s, file }: { s: Studio; file: string } = $props();
  let draft = $derived(s.draft!);
  let files = $derived(draft.files);
  let group = $derived(animationGroups(files).find((x) => x.id === slot(file)));
  let timing = $derived(group ? animationTiming(group, files) : undefined);
  let backups = $derived(groupSlots(Object.keys(draft.disabled ?? {})).get(keyOf(file)) ?? []);
  let frame = $state('0');
  let image = $derived(group?.frames.find((f) => String(f.index) === frame));
  let current = $derived(image?.sd ?? image?.hd ?? file);
  let size = $derived.by(() => {
    try {
      return artworkSize(current, files[current]!);
    } catch {
      return null;
    }
  });
  let width = $state<number | null>(null),
    height = $state<number | null>(null);
  let smooth = $state(true);
  let fps = $state<number | null>(untrack(() => animationFps(files) ?? -1));
  let ms = $state<number | null>(null);
  let count = $state<number | null>(null);
  let calculated = $derived(
    ms
      ? Math.max(
          1,
          Math.round(
            (ms * (group?.fixedFps ?? (fps && fps > 0 ? fps : (timing?.fps ?? 1)))) / 1000,
          ),
        )
      : (count ?? (group?.frames.length ?? 1) * 2),
  );
  let staged = $state.raw<{ base: Files; next: Files }>();
  let stagedPreview = $derived.by(() => {
    if (!staged || staged.base !== files) return;
    const names = groupSlots(Object.keys(staged.next)).get(keyOf(file));
    if (names) return display(staged.next, names, group?.fixedFps ?? animationFps(staged.next));
  });
  $effect(() => {
    if (!staged || staged.base !== files || !s.links.slots.length) return;
    const proposal = { base: draft, files: staged.next, label: 'Animation · ' + slot(file) };
    s.proposal = proposal;
    return () => {
      if (s.proposal === proposal) s.proposal = undefined;
    };
  });
  function commit(next: Files, disabled = draft.disabled) {
    s.edit(next, undefined, false, undefined, disabled);
    s.selected = groupSlots(Object.keys(next)).get(keyOf(file))?.[0] ?? '';
    staged = undefined;
  }
  function still() {
    const next = staticAnimation(files, group!.id, Number(frame));
    const disabled = { ...draft.disabled };
    for (const f of groupSlots(Object.keys(files)).get(keyOf(file)) ?? []) disabled[f] = files[f]!;
    commit(next, disabled);
  }
  function restore() {
    const next = { ...files },
      disabled = { ...draft.disabled };
    for (const f of Object.keys(files)) if (keyOf(f) === keyOf(file)) delete next[f];
    for (const f of backups) {
      next[f] = disabled[f]!;
      delete disabled[f];
    }
    commit(next, disabled);
  }
  async function preview() {
    const base = files;
    let input = base;
    if (group?.timing === 'global' && fps !== null && fps !== (animationFps(base) ?? -1))
      input = setAnimationFps(base, fps);
    const next = await retimeAnimation(input, group!.id, {
      frames: calculated,
      interpolation: smooth ? 'smooth' : 'hold',
    });
    if (base === s.draft?.files) staged = { base, next };
  }
</script>

<Layout kind="compact">
  {#if group?.frames.length}
    <Layout kind="row">
      <Select
        label="Frame"
        bind:value={
          () => frame,
          (v) => {
            frame = v;
            width = null;
            height = null;
          }
        }
        options={group.frames.map((f) => ({
          value: String(f.index),
          label: 'Frame ' + (f.index + 1),
        }))}
      />
      <Button variant="outline" disabled={!image || s.busy} onclick={() => s.run(still)}>
        Make static
      </Button>
    </Layout>
    <Note>Keep this frame at both available densities. Optimize discards inactive originals.</Note>
    {#if group.timing === 'global' || group.timing === 'fixed'}
      <Layout kind="duo">
        <RangeField
          label="Output frames"
          min={1}
          max={240}
          step="1"
          value={calculated}
          change={(v) => {
            count = v;
            ms = null;
            staged = undefined;
          }}
        />
        {#if group.timing === 'global'}<RangeField
            label="Skin-wide FPS (−1 auto)"
            min={-1}
            max={1000}
            step="1"
            value={fps}
            change={(v) => {
              fps = v;
              staged = undefined;
            }}
          />{/if}
        {#if group.fixedFps || (fps && fps > 0)}
          <RangeField
            label="Duration (ms)"
            min={1}
            max={60000}
            value={ms ?? Math.round((calculated * 1000) / (group.fixedFps ?? fps!))}
            change={(v) => {
              ms = v;
              staged = undefined;
            }}
          />
        {:else}<Note>
            Auto fits all frames in one second. Set positive FPS to edit duration. FPS changes
            affect the entire skin.
          </Note>{/if}
      </Layout>
      <Checkbox
        label="Interpolate between frames"
        bind:checked={
          () => smooth,
          (v) => {
            smooth = v;
            staged = undefined;
          }
        }
      />
      <Button variant="outline" disabled={s.busy} onclick={() => s.run(preview)}>
        Preview animation
      </Button>
      {#if stagedPreview}<AssetTile
          label="Animation preview"
          play
          src={stagedPreview.src}
          frames={stagedPreview.frames}
          fps={stagedPreview.fps}
          detail={stagedPreview.info}
          onclick={() => (staged = undefined)}
        />
        <Button onclick={() => commit(staged!.next)}>Apply animation</Button>{/if}
    {:else}<Note>Gameplay controls timing for this sequence.</Note>{/if}
  {/if}
  {#if backups.length}<Button variant="outline" onclick={restore}>Restore animation</Button>{/if}
  {#if size}
    <AssetTile
      label={current}
      src={imageUrl(current, files[current]!)}
      detail={size.width + ' × ' + size.height + ' px'}
      onclick={() => {
        width = null;
        height = null;
      }}
    />
    <Layout kind="duo">
      <RangeField
        label="Width (px)"
        min={1}
        max={4096}
        step="1"
        value={width ?? size.width}
        change={(v) => (width = v)}
      />
      <RangeField
        label="Height (px)"
        min={1}
        max={4096}
        step="1"
        value={height ?? size.height}
        change={(v) => (height = v)}
      />
    </Layout>
    <Button
      variant="outline"
      disabled={s.busy}
      onclick={() =>
        s.run(async () => {
          const original = files;
          const next = await resizeArtwork(files, current, {
            width: width ?? size!.width,
            height: height ?? size!.height,
          });
          if (original === s.draft?.files) commit(next);
        })}
    >
      Resize image
    </Button>
  {/if}
</Layout>
