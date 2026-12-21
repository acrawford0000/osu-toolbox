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
  import { animationFrame } from './catalog-assets';
  import { catalog, family, type Entry } from './catalog';
  import { isImage, imageUrl, isSound, media, matches, merge } from './draft';
  import { processAudio } from './audio';
  import type { Studio } from './studio.svelte';
  import { modes } from '@osu-toolbox/module-replay-viewer/studio';
  import { onDestroy } from 'svelte';
  let { s, sounds = false }: { s: Studio; sounds?: boolean } = $props();
  let group = $state('');
  let status = $state('');
  let page = $state(0);
  let related = $state(true);
  let gain = $state(1);
  let normalize = $state(false);
  let batch = $state(false);
  let chosen = $state.raw<string[]>([]);
  let donor = $derived(!!s.donor && s.source === 'donor');
  let current = $derived(donor ? s.donor! : s.draft!);
  let files = $derived(media(current.files));
  let size = 18;
  let scope = $derived(s.showAllModes ? 'all' : 'mode');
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
    for (const file of files) {
      const id = family(file);
      present.add(id);
      const entry =
        entries.get(id) ?? entries.get(file.replace(/(?:@2x)?\.[^.]+$/i, '').toLowerCase());
      result.push({ id: file, file, entry, label: file });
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
        if (present.has(family(entry.id)) && entry.kind !== 'hud') continue;
        result.push({ id: 'catalog:' + entry.id, label: entry.label, entry });
      }
    const words = s.query.toLowerCase().trim().split(/\s+/);
    return result.filter(({ file, label, entry, layer, id }) => {
      if (sounds && !(file ? isSound(file) : entry?.kind === 'sound')) return false;
      if (entry?.client === 'lazer' && current.client === 'stable') return false;
      if (group === 'layout' ? !layer : group && group !== entry?.group) return false;
      if (scope === 'mode' && entry?.modes.length && !entry.modes.includes(s.mode)) return false;
      if (
        (status === 'present' && !file && !layer) ||
        (status === 'missing' && (file || layer || entry?.kind === 'hud')) ||
        (status === 'stars' &&
          !s.favorites.some(
            (f) => f.asset === (file ?? (layer ? id : undefined)) && matches(f, current),
          ))
      )
        return false;
      return words.every((w) =>
        [label, id, entry?.id, entry?.label, entry?.group].join(' ').toLowerCase().includes(w),
      );
    });
  });
  let index = $derived(Math.min(page, Math.max(0, Math.ceil(rows.length / size) - 1)));
  let row = $derived(rows.find((item) => item.id === s.selected) ?? rows[index * size]);
  let file = $derived(row?.file);
  let alternate = $state(false);
  let frame = $state(0);
  let frames = $derived.by(() => {
    if (!file || !animationFrame(file)) return [];
    const hd = /@2x\./i.test(file);
    return files.filter(
      (f) => animationFrame(f)?.group === family(file!) && hd === /@2x\./i.test(f),
    );
  });
  let animate = $state(false);
  let artwork = $derived(animate && frames.length ? frames[frame % frames.length]! : file);
  $effect(() => {
    if (!animate || frames.length < 2) return;
    const timer = setInterval(() => (frame = (frame + 1) % frames.length), 1000 / 30);
    return () => clearInterval(timer);
  });
  let starred = $derived(s.favorites.some((f) => matches(f, current) && f.asset === file));
  let toCopy = $derived(chosen.length ? chosen : file ? [file] : []);
  let bundle = $derived(
    files.filter((f) => toCopy.some((key) => (related ? family(key) === family(f) : f === key))),
  );
  function reset() {
    s.query = '';
    s.selected = '';
    group = '';
    status = '';
    page = 0;
    chosen = [];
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
    s.query = '';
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
  <Button size="sm" variant="outline" onclick={() => (s.page = 'library')}>Choose donor</Button>
  <Layout kind="actions">
    <Select
      compact
      label="Element modes"
      bind:value={
        () => scope,
        (v) => {
          s.showAllModes = v === 'all';
          page = 0;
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
<Layout kind="inspector">
  <Layout>
    <Layout kind="search">
      <SearchField
        label="Search elements"
        placeholder="Filename, element or group…"
        bind:value={
          () => s.query,
          (v) => {
            s.query = v;
            page = 0;
          }
        }
      />
      <Layout kind="field-action">
        <Select
          label="Group"
          bind:value={
            () => group,
            (v) => {
              group = v;
              page = 0;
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
            () => status,
            (v) => {
              status = v;
              page = 0;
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
    <Note>
      {current.name} · osu!{current.client} · {rows.filter((r) => r.file).length} matching files. Missing
      overrides use the game’s defaults.
    </Note>
    <Layout kind="tiles">
      {#each rows.slice(index * size, (index + 1) * size) as r (r.id)}
        <AssetTile
          label={r.label}
          src={r.file && isImage(r.file) ? imageUrl(r.file, current.files[r.file]!) : undefined}
          kind={r.layer ? 'hud' : r.file && isSound(r.file) ? 'sound' : r.entry?.kind}
          detail={r.layer
            ? 'HUD · ' + r.layer.scope
            : r.file
              ? (chosen.includes(r.file) ? 'Selected · ' : '') + (r.entry?.group ?? 'Custom file')
              : r.entry?.kind === 'hud'
                ? 'Lazer component'
                : 'Fallback'}
          active={r.id === row?.id}
          onclick={() => {
            s.stop();
            animate = false;
            frame = 0;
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
        total={rows.length}
        noun="elements"
        change={async (next) => {
          page = next;
          s.selected = '';
        }}
      />{/if}
  </Layout>
  <Panel compact title={row?.label ?? 'File preview'} icon={sounds ? 'Volume2' : 'Layers'}>
    {#if row}
      {#if row.entry}<Note>{row.entry.description} · {row.entry.id}</Note>{/if}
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
          <AssetTile
            label={file}
            large
            {alternate}
            src={imageUrl(artwork!, current.files[artwork!]!)}
            detail={(donor ? 'Donor' : 'Draft') + ' · Click to switch backdrop'}
            onclick={() => (alternate = !alternate)}
          />
          {#if frames.length > 1}<Button
              size="sm"
              variant="secondary"
              onclick={() => (animate = !animate)}
            >
              {animate ? 'Pause animation' : 'Preview ' + frames.length + ' frames'}
            </Button>{/if}
        {:else if isSound(file)}
          <Layout kind="row">
            <Button onclick={() => s.listen(current.files[file!]!, gain, normalize)}>
              <Icon name="Play" />Preview sound
            </Button><Button variant="outline" onclick={() => s.stop()}>Stop</Button>
          </Layout>
          {#if !donor}
            <MediaControl label="Gain" min={0} max={2} bind:value={gain} />
            <Checkbox label="Normalize peaks to −1 dB" bind:checked={normalize} />
            <Checkbox label="Apply to all filtered sounds" bind:checked={batch} />
            <Note>
              Each selected sample becomes a PCM16 WAV. Gain follows peak normalization. Peaks are
              limited to avoid clipping.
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
              delete next[file!];
              s.edit(next);
              s.selected = '';
            }}
          >
            Remove from draft
          </Button>
        {/if}
      {:else if row.entry?.kind === 'hud'}
        {#if row.entry.addable && (!row.entry.modes.length || row.entry.modes.includes(s.mode))}
          <Button onclick={() => s.run(() => s.add(row?.entry))}>Add to HUD</Button>
        {:else}<Note>
            Reference only for this preview mode. Existing native settings are preserved.
          </Note>{/if}
      {:else}<Note>
          Choose a donor or add a file named {row.entry?.id}{row.entry?.kind === 'sound'
            ? '.wav'
            : '.png'} to override this element.
        </Note>{/if}
    {/if}
  </Panel>
</Layout>
