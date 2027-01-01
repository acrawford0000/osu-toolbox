<script lang="ts">
  import {
    AssetTile,
    Panel,
    Button,
    Icon,
    MediaControl,
    Checkbox,
    SearchField,
    Select,
    Layout,
    Note,
    Pager,
  } from '@osu-toolbox/ui';
  import { layers, copyLayer, type Layer } from './layout';
  import { layerKey } from './draft';
  import { display, groupSlots, keyOf, slot } from './mixer';
  import { animationFps } from './animation';
  import Alternatives from './Alternatives.svelte';
  import ArtworkEditor from './ArtworkEditor.svelte';
  import HudPreview from './HudPreview.svelte';
  import { canSample, hudSkin, sampler } from './hud-library';
  import { catalog, family, type Entry } from './catalog';
  import { isImage, imageUrl, isSound, media, matches, merge } from './draft';
  import { processAudio } from './audio';
  import type { Studio } from './studio.svelte';
  import { modes } from '@osu-toolbox/module-replay-viewer/studio';
  import { onDestroy } from 'svelte';
  let { s, sounds = false }: { s: Studio; sounds?: boolean } = $props();
  let preferences = $derived(sounds ? s.soundFilters : s.elementFilters);
  let related = $state(true);
  let gain = $state(1);
  let normalize = $state(false);
  let batch = $state(false);
  let chosen = $state.raw<string[]>([]);
  let donor = $derived(!!s.donor && s.source === 'donor');
  let current = $derived(donor ? s.donor! : s.draft!);
  let files = $derived(media(current.files));
  let size = $state(8);
  let inspect = $state(false);
  let stagedOrder = $state.raw<string[]>([]);
  let groupsBySlot = $derived(groupSlots(files));
  let fps = $derived(animationFps(current.files));
  function favorite(r: Row) {
    return s.favorites.some(
      (f) => matches(f, current) && (r.file ? keyOf(f.asset) === keyOf(r.file) : f.asset === r.id),
    );
  }
  function orderKey(r: Row) {
    return r.file ? keyOf(r.file) : r.entry ? r.entry.kind + ':' + r.entry.id.toLowerCase() : r.id;
  }
  function rank(r: Row) {
    const n = s.order.indexOf(orderKey(r));
    return n === -1 ? Infinity : n;
  }
  function details(file: string) {
    return display(current.files, groupsBySlot.get(keyOf(file))!, fps);
  }
  function addOrder() {
    if (row && !stagedOrder.includes(orderKey(row))) stagedOrder = [...stagedOrder, orderKey(row)];
  }
  let scope = $derived(preferences.allModes ? 'all' : 'mode');
  let groups = $derived([
    ...new Set(
      catalog.filter((item) => (sounds ? item.kind === 'sound' : true)).map((f) => f.group),
    ),
  ]);
  type Row = { label: string; id: string; file?: string; entry?: Entry; layer?: Layer };
  let rows = $derived.by(() => {
    const entries = new Map<string, Entry>();
    const result: Row[] = [];
    for (const entry of catalog) entries.set(entry.id.toLowerCase(), entry);
    const present = new Set<string>();
    for (const names of groupsBySlot.values()) {
      const file = names[0]!;
      const id = slot(file);
      present.add(keyOf(file));
      const entry =
        entries.get(id) ?? entries.get(file.replace(/(?:@2x)?\.[^.]+$/i, '').toLowerCase());
      result.push({ id: file, file, entry, label: names.length > 1 ? (entry?.label ?? id) : file });
    }
    if (current.client === 'lazer' && !sounds) {
      for (const l of layers(current.files, s.mode)) {
        result.push({
          id: layerKey(l, s.mode, current),
          layer: l,
          label: l.name,
          entry: entries.get(l.name.toLowerCase()),
        });
      }
    }
    if (!donor)
      for (const entry of catalog) {
        if (present.has(entry.kind + ':' + entry.id.toLowerCase()) && entry.kind !== 'hud')
          continue;
        result.push({ id: 'catalog:' + entry.id, label: entry.label, entry });
      }
    const words = preferences.query.toLowerCase().trim().split(/\s+/);
    return result
      .filter(({ file, label, entry, layer, id }) => {
        const type = file ? (isSound(file) ? 'sound' : 'image') : (entry?.kind ?? 'hud');
        if (
          preferences.kind &&
          preferences.kind !== type &&
          preferences.kind !== entry?.scene &&
          !(preferences.kind === 'ui' && !entry?.modes.length && entry?.scene !== 'gameplay')
        )
          return false;
        if (sounds && !(file ? isSound(file) : entry?.kind === 'sound')) return false;
        if (entry?.client === 'lazer' && current.client === 'stable') return false;
        if (
          preferences.group === 'layout'
            ? !layer
            : preferences.group && preferences.group !== entry?.group
        )
          return false;
        if (scope === 'mode' && entry?.modes.length && !entry.modes.includes(s.mode)) return false;
        if (
          (preferences.status === 'present' && !file && !layer) ||
          (preferences.status === 'missing' && (file || layer || entry?.kind === 'hud')) ||
          (preferences.status === 'stars' &&
            !s.favorites.some(
              (f) => f.asset === (file ?? (layer ? id : undefined)) && matches(f, current),
            ))
        )
          return false;
        return words.every((w) =>
          [label, id, entry?.id, entry?.label, entry?.group].join(' ').toLowerCase().includes(w),
        );
      })
      .sort(
        (a, b) =>
          (preferences.query
            ? Number(
                (b.entry?.id ?? b.label).toLowerCase() === preferences.query.trim().toLowerCase(),
              ) -
              Number(
                (a.entry?.id ?? a.label).toLowerCase() === preferences.query.trim().toLowerCase(),
              )
            : 0) ||
          (preferences.stars ? Number(favorite(b)) - Number(favorite(a)) : 0) ||
          (preferences.sort === 'custom'
            ? rank(a) - rank(b)
            : preferences.sort === 'name'
              ? a.label.localeCompare(b.label)
              : preferences.sort === 'group'
                ? (a.entry?.group ?? '').localeCompare(b.entry?.group ?? '')
                : 0),
      );
  });
  let index = $derived(Math.min(preferences.page, Math.max(0, Math.ceil(rows.length / size) - 1)));
  let row = $derived(
    rows.find(
      (item) => item.id === s.selected || (item.file && keyOf(item.file) === keyOf(s.selected)),
    ) ?? rows[index * size],
  );
  let file = $derived(row?.file);
  const visibleRows = $derived(rows.slice(index * size, (index + 1) * size));
  // A favorite can remain selected after sorting moves it to another page.
  // Selecting a visible row must not reload all eight thumbnails.
  const extra = $derived(row && canSample(row) && !visibleRows.includes(row) ? row : undefined);
  const hudItems = $derived(
    extra ? [...visibleRows.filter(canSample), extra] : visibleRows.filter(canSample),
  );
  const sample = $derived(sampler(s.mode));
  let samplePosition = $state(0.57);
  let sampleLight = $state(false);
  let projection = $state.raw<Awaited<ReturnType<typeof hudSkin>>>();
  let previewFailed = $state(false);
  let previous: typeof s.previewCache;
  $effect(() => {
    const items = hudItems;
    const source = current;
    projection = undefined;
    previewFailed = false;
    if (!items.length) {
      previous = undefined;
      return;
    }
    let cancelled = false;
    const start = setTimeout(() => {
      void hudSkin(source.files, items, s.p.audio.audio, previous ?? s.previewCache)
        .then((value) => {
          if (!cancelled) projection = previous = value;
        })
        .catch(() => {
          if (!cancelled) previewFailed = true;
        });
    }, 45);
    return () => {
      cancelled = true;
      clearTimeout(start);
    };
  });
  let alternate = $state(false);
  let slotKey = $derived(
    file
      ? keyOf(file)
      : row?.entry && row.entry.kind !== 'hud'
        ? row.entry.kind + ':' + row.entry.id.toLowerCase()
        : '',
  );
  let starred = $derived(s.favorites.some((f) => matches(f, current) && f.asset === file));
  let toCopy = $derived(chosen.length ? chosen : file ? [file] : []);
  let bundle = $derived(
    files.filter((f) => toCopy.some((key) => (related ? family(key) === family(f) : f === key))),
  );
  function reset() {
    preferences.query = '';
    s.selected = '';
    preferences.group = '';
    preferences.status = '';
    preferences.page = 0;
    chosen = [];
    preferences.kind = '';
    inspect = false;
  }
  async function volume() {
    if (!file || !isSound(file) || donor) return;
    const d = s.draft!;
    const targets = batch
      ? rows.flatMap((r) => (r.file && isSound(r.file) ? [r.file] : []))
      : [file];
    s.stop();
    const next = await processAudio(s.p.audio.audio, d.files, targets, gain, normalize);
    if (s.draft !== d) throw Error('Your draft changed. Apply the sound adjustments again.');
    s.edit(next);
    s.selected = file.replace(/\.[^.]+$/, '.wav');
    preferences.query = '';
    gain = 1;
    normalize = false;
    batch = false;
    s.notice = 'Updated ' + targets.length + ' sound files. Undo restores the original formats.';
  }
  onDestroy(() => s.stop());
</script>

<Layout kind="strip">
  <Button
    size="sm"
    variant={donor ? 'ghost' : 'secondary'}
    onclick={() => {
      s.source = 'draft';
      reset();
    }}
  >
    {s.draft!.name}
  </Button>
  {#if s.donor}<Button
      size="sm"
      variant={donor ? 'secondary' : 'ghost'}
      onclick={() => {
        s.source = 'donor';
        reset();
      }}
    >
      Donor · {s.donor.name}
    </Button>{/if}
  <Button
    size="sm"
    variant="outline"
    onclick={() => {
      s.choosingComparison = true;
      s.comparisonTarget = sounds ? 'sounds' : 'elements';
      s.page = 'library';
    }}
  >
    Choose donor for bulk copy
  </Button>
  <Layout kind="actions">
    <Select
      compact
      label="Element modes"
      bind:value={
        () => scope,
        (v) => {
          preferences.allModes = v === 'all';
          preferences.page = 0;
        }
      }
      options={[
        { label: modes[s.mode]! + ' + shared', value: 'mode' },
        { label: 'All modes', value: 'all' },
      ]}
    />
    <Button
      size="sm"
      disabled={!s.bridge || s.busy}
      onclick={() =>
        s.run(async () => {
          const files = await s.bridge!.assets();
          if (files) s.assets(files, false);
        })}
    >
      <Icon name="Plus" />Add files
    </Button>
  </Layout>
</Layout>
<Layout kind="mixer">
  <Panel compact title={current.name + ' elements'}>
    <Layout kind="row">
      <Select
        compact
        label="Sort elements"
        bind:value={preferences.sort}
        options={[
          { label: 'Skin order', value: 'default' },
          { label: 'Name', value: 'name' },
          { label: 'Group', value: 'group' },
          { label: 'My order', value: 'custom' },
        ]}
      />
      <Checkbox label="Favorites first" bind:checked={preferences.stars} />
    </Layout>
    <Layout kind="tight">
      <SearchField
        label="Search elements"
        placeholder="Filename, element or group…"
        bind:value={
          () => preferences.query,
          (v) => {
            preferences.query = v;
            s.selected = '';
            preferences.page = 0;
          }
        }
      />
      <Layout kind="small-grid">
        <Select
          label="Group"
          bind:value={
            () => preferences.group,
            (v) => {
              preferences.group = v;
              preferences.page = 0;
            }
          }
          options={[
            { value: '', label: 'All groups' },
            ...(!sounds && current.client === 'lazer'
              ? [{ label: 'Current HUD layers', value: 'layout' }]
              : []),
            ...groups.map((value) => ({ value, label: value })),
          ]}
        />
        <Select
          label="Show"
          bind:value={
            () => preferences.status,
            (v) => {
              preferences.status = v;
              preferences.page = 0;
            }
          }
          options={[
            { value: '', label: 'All elements' },
            { value: 'present', label: 'In skin' },
            ...(donor ? [] : [{ value: 'missing', label: 'Uses fallback' }]),
            { value: 'stars', label: 'Favorites' },
          ]}
        />
      </Layout>
    </Layout>
    <Layout kind="small-grid">
      {#if !sounds}<Select
          compact
          label="Element type"
          bind:value={
            () => preferences.kind,
            (v) => {
              preferences.kind = v;
              preferences.page = 0;
            }
          }
          options={[
            { label: 'All types', value: '' },
            { label: 'Artwork', value: 'image' },
            { label: 'Sounds', value: 'sound' },
            { label: 'Interface', value: 'ui' },
            { label: 'Song select', value: 'song-select' },
            { label: 'Gameplay', value: 'gameplay' },
            { label: 'Results', value: 'results' },
            { label: 'Lazer layers', value: 'hud' },
          ]}
        />{/if}
      <Select
        compact
        label="Animation playback"
        bind:value={
          () => s.motion,
          (v) => {
            s.motion = v;
            s.write('motion', v);
          }
        }
        options={[
          { label: 'Play visible', value: 'visible' },
          { label: 'Selected only', value: 'selected' },
          { label: 'Motion off', value: 'off' },
        ]}
      />
    </Layout>
    <Note>
      {current.name} · osu!{current.client} · {rows.length} matching slots. Missing overrides use the
      game’s defaults.
    </Note>
    <Layout kind="tight">
      {#each visibleRows as r (r.id)}
        {@const art = r.file ? details(r.file) : undefined}
        {#snippet thumbnail()}
          <HudPreview
            compact
            label={r.label}
            draw={projection ? (canvas) => sample(canvas, projection!.skin, r, 0.57) : undefined}
          />
        {/snippet}
        <AssetTile
          compact
          preview={canSample(r) ? thumbnail : undefined}
          label={r.label}
          src={art?.src}
          frames={art?.frames}
          fps={art?.fps}
          play={s.motion === 'visible' || (s.motion === 'selected' && row === r)}
          info={current.name +
            ' · ' +
            r.label +
            ' · ' +
            (art?.info ?? (r.layer ? 'Current layer' : 'Game default'))}
          oninspect={r.file && isImage(r.file) && !donor
            ? () => {
                s.selected = r.id;
                inspect = true;
              }
            : undefined}
          kind={r.layer ? 'hud' : r.file && isSound(r.file) ? 'sound' : r.entry?.kind}
          detail={r.layer
            ? 'HUD · ' + r.layer.scope
            : r.file
              ? (chosen.includes(r.file) ? 'Selected · ' : '') +
                (art?.info ?? r.entry?.group ?? 'Custom file')
              : r.entry?.kind === 'hud'
                ? 'Lazer component'
                : 'Fallback'}
          active={r.id === row?.id}
          onclick={() => {
            s.stop();
            inspect = false;
            s.selected = r.id;
          }}
        />
      {:else}<Note>No matching elements. Try All modes or clear your filters.</Note><Button
          variant="outline"
          onclick={reset}
        >
          Clear filters
        </Button>{/each}
    </Layout>
    {#if rows.length}<Pager
        page={index}
        {size}
        pageSize={{
          choices: [8, 16, 32, 64],
          label: 'Elements per page',
          change: (n) => {
            size = n;
            preferences.page = 0;
          },
        }}
        total={rows.length}
        noun="elements"
        change={async (next) => {
          preferences.page = next;
          s.selected = '';
        }}
      />{/if}
    {#if !donor && row}
      <Layout kind="row">
        <Button size="sm" variant="ghost" onclick={addOrder}>Add to order</Button>
        <Button
          size="sm"
          variant="outline"
          disabled={!stagedOrder.length}
          onclick={() => {
            s.write('order', stagedOrder);
            s.order = stagedOrder;
            preferences.sort = 'custom';
            preferences.stars = false;
            preferences.page = 0;
            stagedOrder = [];
          }}
        >
          Save order ({stagedOrder.length})
        </Button>
        {#if stagedOrder.length}<Button
            size="sm"
            variant="ghost"
            onclick={() => (stagedOrder = stagedOrder.slice(0, -1))}
          >
            Undo last
          </Button>{/if}
      </Layout>
      {#if stagedOrder.length}<Note>
          {stagedOrder.map((k) => k.split(':').at(-1)).join(' → ')}
        </Note>{/if}
    {/if}
    {#if !donor && file && isImage(file)}
      {@const art = details(file)}
      <AssetTile
        label={art.count ? (row?.label ?? slot(file)) : file}
        {alternate}
        src={art.src}
        frames={art.frames}
        fps={art.fps}
        play={s.motion !== 'off'}
        detail={art.info}
        onclick={() => (alternate = !alternate)}
      />
    {/if}
  </Panel>
  <Panel compact title={row?.label ?? 'File preview'} icon={sounds ? 'Volume2' : 'Layers'}>
    {#if row}
      {#if row.entry}<Note>{row.entry.description} · {row.entry.id}</Note>{/if}
      {#if canSample(row)}
        {@const selected = row}
        {#if previewFailed}
          <Note>Couldn’t load this skin’s HUD artwork.</Note>
        {:else}
          <AssetTile
            large
            kind="hud"
            label={'Sample playback · ' + modes[s.mode]}
            alternate={sampleLight}
            detail="Click to switch backdrop"
            onclick={() => (sampleLight = !sampleLight)}
          >
            {#snippet preview()}
              <HudPreview
                label={selected.label}
                draw={projection
                  ? (canvas) => sample(canvas, projection!.skin, selected, samplePosition)
                  : undefined}
              />
            {/snippet}
          </AssetTile>
          {#if /SongProgress|HealthDisplay|Counter|Meter|RankDisplay/.test(selected.layer?.name ?? selected.entry?.id ?? '')}
            <MediaControl label="Sample position" bind:value={samplePosition} />
          {/if}
        {/if}
      {:else if !file && row.entry?.kind === 'hud' && row.entry.scene === 'results'}
        <Note>
          Preview and edit this component in Results. Adding the first component starts a custom
          layout shared across modes. Undo restores the previous layout.
        </Note>
      {:else if !file && row.entry?.kind === 'hud'}
        <Note>
          {row.entry.id === 'SkinnableSprite'
            ? 'Select an image file to preview it before adding it to the HUD.'
            : 'Visual preview unavailable for this native component.'}
        </Note>
      {/if}
      {#if slotKey.startsWith('sound:')}
        <Layout kind="row">
          <Button variant="outline" onclick={() => s.run(() => s.referenceSound(slotKey.slice(6)))}>
            Preview default sound
          </Button>
          <Note>
            {s.donor?.name.toLowerCase() === 'default'
              ? 'Uses the Default donor when available.'
              : 'Load a Default donor for original audio. Otherwise plays a synthesized reference.'}
          </Note>
        </Layout>
      {/if}
      {#if !donor && slotKey}
        {#key slotKey}<Alternatives
            {s}
            target={slotKey}
            original={groupsBySlot.get(slotKey) ?? []}
          />{/key}
      {/if}
      {#if row.layer}
        {@const l = row.layer}
        {@const favorite = s.favorites.some((f) => f.asset === row?.id && matches(f, current))}
        <Note>{l.scope} · {l.anchor} · X {l.x}, Y {l.y} · Scale {l.scale}×</Note>
        {#if l.image && current.files[l.image]}<AssetTile
            label={l.image}
            src={imageUrl(l.image, current.files[l.image]!)}
            onclick={() => (s.selected = l.image!)}
          />{/if}
        <Button variant="outline" aria-pressed={favorite} onclick={() => s.star(current, row!.id)}>
          <Icon name="Star" />{favorite ? 'Unfavorite HUD layer' : 'Favorite HUD layer'}
        </Button>
        <Button
          variant="secondary"
          onclick={() => {
            s.page = 'workspace';
            s.scene = 'hud';
            s.view = donor ? 'compare' : 'edit';
            if (!donor) s.layerId = l.id;
          }}
        >
          {donor ? 'Compare on map' : 'Edit on map'}
        </Button>
        {#if donor && s.draft?.client === 'lazer'}
          <Button
            disabled={s.busy}
            onclick={() =>
              s.run(() => {
                s.edit(copyLayer(s.draft!.files, current.files, s.mode, l.id));
                s.notice = 'Copied ' + l.name + ' and its linked artwork to the draft.';
              })}
          >
            Copy HUD layer
          </Button>
        {/if}
      {:else if file}
        {#if isImage(file)}
          {#if donor}{@const art = details(file)}<AssetTile
              label={art.count ? (row?.label ?? slot(file)) : file}
              large
              {alternate}
              src={art.src}
              frames={art.frames}
              fps={art.fps}
              play={s.motion !== 'off'}
              detail={art.info + ' · Click to switch backdrop'}
              onclick={() => (alternate = !alternate)}
            />{/if}
          {#if !donor}
            <Button variant="outline" aria-expanded={inspect} onclick={() => (inspect = !inspect)}>
              {inspect ? 'Close image tools' : 'Resize & edit frames'}
            </Button>
            {#if inspect}{#key file}<ArtworkEditor {s} {file} />{/key}{/if}
          {/if}
        {:else if isSound(file)}
          <Layout kind="row">
            <Button onclick={() => s.listen(current.files[file!]!, file!, gain, normalize)}>
              <Icon name="Play" />Preview sound
            </Button><Button variant="outline" onclick={() => s.stop()}>Stop</Button>
          </Layout>
          {#if !donor}
            <MediaControl label="Sound volume" min={0} max={2} bind:value={gain} />
            <Checkbox label="Normalize peaks to −1 dB" bind:checked={normalize} />
            <Checkbox label="Apply to all filtered sounds" bind:checked={batch} />
            <Note>
              Each selected sample becomes a PCM16 WAV. Volume applies after peak normalization.
              Peaks are limited to avoid clipping.
            </Note>
            <Button disabled={s.busy} onclick={() => s.run(volume)}>
              Apply to {batch
                ? rows.filter((r) => r.file && isSound(r.file)).length + ' sounds'
                : 'this sound'}
            </Button>
          {/if}{/if}
        <Button variant="outline" aria-pressed={starred} onclick={() => s.star(current, file)}>
          <Icon name="Star" />{starred ? 'Unfavorite element' : 'Favorite element'}
        </Button>
        {#if donor}
          <Checkbox
            label="Include this file"
            bind:checked={
              () => chosen.includes(file!),
              (v) => (chosen = v ? [...chosen, file!] : chosen.filter((k) => k !== file))
            }
          />
          <Checkbox label="Include animation, density and sound variants" bind:checked={related} />
          <Note>{bundle.join(' · ')}</Note>
          <Note>
            {related
              ? 'Replaces matching families and removes stale variants.'
              : 'Replaces matching names and competing audio formats.'} One undo restores all files.
          </Note>
          <Button
            disabled={!bundle.length || s.busy}
            onclick={() => {
              s.edit(merge(s.draft!.files, current.files, toCopy, related));
              s.notice = 'Copied ' + bundle.length + ' files into ' + s.draft!.name;
              chosen = [];
            }}
          >
            Copy {bundle.length} to draft
          </Button>
        {:else}
          {#if isImage(file) && current.client === 'lazer'}<Button
              onclick={() => s.run(() => s.add(undefined, file))}
            >
              Add as HUD image
            </Button>{/if}
          <Button
            variant="destructive"
            onclick={() => {
              const next = { ...current.files };
              for (const key of groupsBySlot.get(keyOf(file!)) ?? []) delete next[key];
              s.edit(next);
              s.selected = '';
            }}
          >
            Remove from draft
          </Button>
        {/if}
      {:else if row.entry?.kind === 'hud'}
        {#if row.entry.addable && (!row.entry.modes.length || row.entry.modes.includes(s.mode))}
          <Button onclick={() => s.run(() => s.add(row?.entry))}>
            {row.entry.scene === 'results' ? 'Add to Results' : 'Add to HUD'}
          </Button>
        {:else}<Note>
            Reference only for this preview mode. Existing native settings are preserved.
          </Note>{/if}
      {:else}<Note>Preview only until you apply a replacement.</Note>{/if}
    {/if}
  </Panel>
</Layout>
