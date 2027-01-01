<script lang="ts">
  import {
    AssetTile,
    Button,
    Modal,
    Layout,
    MediaControl,
    Note,
    RangeField,
    Select,
    Checkbox,
    Panel,
  } from '@osu-toolbox/ui';
  import { cssColor, readLegacy } from '@osu-toolbox/module-replay-viewer/studio';
  import { imageUrl, patchIni, setText, readText, type Draft } from './draft';
  import { cursorSet } from './cursor-set';
  import { hdStats, removeHD } from './optimize';
  import { instantFade, tintArtwork } from './artwork';
  import type { Studio } from './studio.svelte';
  let { s, expanded = false }: { s: Studio; expanded?: boolean } = $props();
  let open = $state(false);
  let d = $derived(s.draft!);
  let ini = $derived.by(() => {
    try {
      return readText(d.files);
    } catch {
      return null;
    }
  });
  let general = $derived(readLegacy(ini ?? ''));
  let colors = $derived(
    Array.from((ini ?? '').matchAll(/^[ \t]*Combo([1-8])[ \t]*:[ \t]*([\d, \t]+)/gim), (match) => ({
      key: 'Combo' + match[1],
      color: cssColor(match[2])?.slice(0, 7) ?? '#ffffff',
    })).sort((a, b) => a.key.localeCompare(b.key)),
  );
  let next = $derived(
    Array.from({ length: 8 }, (_, i) => 'Combo' + (i + 1)).find(
      (k) => !colors.some((c) => c.key === k),
    ),
  );
  let kind = $state('colors'),
    keys = $state('4'),
    snap = $state(true),
    all = $state(false);
  let lanes = $derived(general.mania.get(Number(keys)));
  let widths = $derived.by(() => {
    const raw = lanes?.get('columnwidth')?.split(',').map(Number) ?? [];
    return Array.from({ length: Number(keys) }, (_, i) => raw[i] || raw[0] || 30);
  });
  let hd = $derived(hdStats(d.files));
  let stored = $derived(Object.keys(d.disabled ?? {}).length);
  let tint = $state('#ff77aa');
  let cursors = $derived(Object.keys(d.files).filter((f) => /^cursor(?:@2x)?\.png$/i.test(f)));
  let confirmed = $state('');
  let generate = $state<HTMLButtonElement | null>(null);
  let contrast = $state('');
  let review = $state.raw<{
    draft: Draft;
    color: string;
    folders: string[];
    set: Awaited<ReturnType<typeof cursorSet>>;
  }>();
  const current = $derived(
    review && review.draft === d && review.color === tint && review.folders === s.folders.empty,
  );
  async function previewSet() {
    const draft = d,
      color = tint,
      folders = s.folders.empty;
    const set = await cursorSet(draft.files, color, folders);
    if (draft !== s.draft || color !== tint || folders !== s.folders.empty)
      throw Error('The skin or cursor color changed. Preview the set again.');
    contrast = '';
    review = { draft, color, folders, set };
  }
  function applySet() {
    if (s.busy || !review || !current) return;
    s.edit(review.set.next);
    review = undefined;
    s.notice = 'Applied the cursor set to the working copy. Undo restores the previous files.';
  }
  function put(section: string, key: string, v: string) {
    if (ini === null) return;
    s.edit(
      setText(
        d.files,
        'skin.ini',
        patchIni(ini, section, key, v, section === 'Mania' ? Number(keys) : undefined),
      ),
    );
  }
  function adjust(index: number, value: number | null) {
    if (!value) return;
    let width = snap ? Math.max(4, 4 * Math.round(value / 4)) : value;
    put('Mania', 'ColumnWidth', widths.map((v, i) => (i === index || all ? width : v)).join(','));
  }
  const rgb = (hex: string) =>
    hex
      .slice(1)
      .match(/../g)!
      .map((v) => parseInt(v, 16))
      .join(',');
  async function run(tool: string) {
    const original = d;
    let files = d.files;
    if (tool === 'cursor')
      for (const cursor of cursors) files = await tintArtwork(files, cursor, tint);
    if (tool === 'hd') files = await removeHD(files, { downsample: true });
    if (tool === 'fade') files = await instantFade(files);
    if (original !== s.draft) throw Error('The skin changed during processing. Try again.');
    s.edit(files, undefined, false, undefined, tool === 'optimize' ? {} : d.disabled);
    confirmed = '';
    s.notice = 'Applied to the working copy. Undo restores the original.';
  }
  const tools = [
    { value: 'colors', label: 'Combo colors & cursor' },
    { value: 'mania', label: 'Mania lanes' },
    { value: 'tools', label: 'Optimize & presets' },
  ];
</script>

{#if !expanded}<Layout kind="row">
    <Button size="sm" variant="outline" aria-expanded={open} onclick={() => (open = !open)}>
      {open ? 'Hide skin controls' : 'Skin controls'}
    </Button>
    <Note>Colors · Cursor · Mania · Optimize</Note>
  </Layout>{/if}
{#if open || expanded}
  <Panel title="Skin controls" icon="Palette">
    <Layout kind="row">
      {#each tools as t (t.value)}
        <Button
          size="sm"
          variant={kind === t.value ? 'secondary' : 'ghost'}
          aria-pressed={kind === t.value}
          onclick={() => {
            kind = t.value;
            confirmed = '';
          }}
        >
          {t.label}
        </Button>
      {/each}
    </Layout>
    {#if ini === null}<Note>Cannot safely decode skin.ini.</Note>
    {:else if kind === 'colors'}
      <Layout kind="duo">
        <Layout kind="compact">
          {#each colors as c (c.key)}
            <Layout kind="pair">
              <MediaControl
                label={c.key}
                commitColor
                sample={s.bridge?.sample}
                bind:value={() => c.color, (v) => put('Colours', c.key, rgb(String(v)))}
              />
            </Layout>
          {:else}<Note>Using default combo colors.</Note>{/each}
          {#if next}<Button variant="outline" onclick={() => put('Colours', next, '255,119,170')}>
              Add combo color
            </Button>{/if}
        </Layout>
        <Layout kind="compact">
          <Checkbox
            label="Cursor spin"
            bind:checked={
              () => general.cursorRotate, (v) => put('General', 'CursorRotate', v ? '1' : '0')
            }
          />
          <Checkbox
            label="Expand on click"
            bind:checked={
              () => general.cursorExpand, (v) => put('General', 'CursorExpand', v ? '1' : '0')
            }
          />
          <Checkbox
            label="Spin cursor trail"
            bind:checked={
              () => general.cursorTrailRotate !== false,
              (v) => put('General', 'CursorTrailRotate', v ? '1' : '0')
            }
          />
          <MediaControl label="Cursor tint" sample={s.bridge?.sample} bind:value={tint} />
          <Button
            bind:ref={generate}
            disabled={s.busy}
            variant="outline"
            onclick={() => s.run(previewSet)}
          >
            Preview cursor set
          </Button>
          <Note>Generate a matching cursor, center dot and trail at 1× and 2×.</Note>
          {#if cursors.length}
            <Button disabled={s.busy} onclick={() => s.run(() => run('cursor'))}>
              Tint cursor PNGs
            </Button>
            <Note>
              Recolors the cursor artwork in this working copy. Undo restores both densities.
            </Note>
          {/if}
        </Layout>
      </Layout>
    {:else if kind === 'mania'}
      <Layout kind="row">
        <Select
          label="Key count"
          bind:value={keys}
          options={Array.from({ length: 18 }, (_, i) => ({
            label: i + 1 + 'K',
            value: String(i + 1),
          }))}
        />
        <Select
          label="Scroll direction"
          bind:value={
            () => (lanes?.get('upsidedown') === '1' ? '1' : '0'),
            (v) => put('Mania', 'UpsideDown', v)
          }
          options={[
            { label: 'Down', value: '0' },
            { label: 'Up', value: '1' },
          ]}
        />
        <Checkbox label="Snap widths to 4 px" bind:checked={snap} />
        <Checkbox label="Resize together" bind:checked={all} />
      </Layout>
      <Layout kind="tiles">
        {#each widths as width, i (i)}
          <RangeField
            label={'Lane ' + (i + 1) + ' width'}
            min={4}
            max={148}
            step="1"
            value={width}
            change={(v) => adjust(i, v)}
          />
        {/each}
      </Layout>
      <Note>
        Widths apply to this key count only. Choose a matching mania map in Workspace to preview.
      </Note>
    {:else}
      <Note>
        {stored} inactive files · {hd.pairs + hd.orphaned} @2x elements · {(
          hd.bytes / 1048576
        ).toFixed(2)} MiB of HD artwork. {hd.orphaned} require a new standard image, reducing the savings.
      </Note>
      <Layout kind="row">
        <Button
          variant="outline"
          disabled={!stored || s.busy}
          onclick={() => (confirmed = 'optimize')}
        >
          Optimize
        </Button>
        <Button variant="outline" disabled={!hd.bytes || s.busy} onclick={() => (confirmed = 'hd')}>
          Remove @2x
        </Button>
        <Button variant="outline" disabled={s.busy} onclick={() => (confirmed = 'fade')}>
          Instant fade
        </Button>
      </Layout>
      {#if confirmed}
        <Note>
          {confirmed === 'hd'
            ? 'Remove HD files and create missing 1× copies by downsampling. References are checked before removal.'
            : confirmed === 'fade'
              ? 'Bake hit circles into the number font for osu!standard. This changes combo tint and slider appearance.'
              : 'Discard the inactive frame backups for static animations. Other artwork and unrecognized files stay untouched.'}
        </Note>
        <Layout kind="row">
          <Button disabled={s.busy} onclick={() => s.run(() => run(confirmed))}>
            Apply to working copy
          </Button><Button variant="ghost" onclick={() => (confirmed = '')}>Cancel</Button>
        </Layout>
      {/if}
    {/if}
  </Panel>
{/if}

<Modal
  bind:open={
    () => !!review,
    (value) => {
      if (!value) review = undefined;
    }
  }
  title="Matching cursor set"
  description="Review generated artwork and any files it will replace."
  returnFocus={() => generate}
>
  {#if review}
    {@const replacements = review.set.previews.filter((item) => item.replace).length}
    <Layout kind="inset">
      <Note>
        {review.draft.name} · {review.color} · Click a preview or press Space to change its background.
      </Note>
      <Layout kind="duo">
        {#each review.set.previews as item (item.name)}
          <AssetTile
            compact
            label={item.name}
            detail={(item.replace ? 'Replace' : 'New') +
              ' · ' +
              item.side +
              ' × ' +
              item.side +
              ' px'}
            src={imageUrl(item.name, review.set.next[item.name]!)}
            active={contrast === item.name}
            alternate={contrast === item.name}
            onclick={() => (contrast = contrast === item.name ? '' : item.name)}
          />
        {/each}
      </Layout>
      {#if review.set.center}
        <Note>Studio will also set CursorCentre to 1 in skin.ini to center the artwork.</Note>
      {/if}
      <Note>
        {6 - replacements} new PNGs · {replacements}
        {replacements === 1 ? 'replacement' : 'replacements'}
        in this working copy. Undo restores the previous files together.
      </Note>
      {#if !current}<Note live>The skin or color changed. Close and preview again.</Note>{/if}
      <Layout kind="actions">
        <Button variant="ghost" onclick={() => (review = undefined)}>Cancel</Button>
        <Button disabled={s.busy || !current} onclick={applySet}>
          {replacements ? 'Confirm replacements' : 'Apply cursor set'}
        </Button>
      </Layout>
    </Layout>
  {/if}
</Modal>
