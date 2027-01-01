<script lang="ts">
  import {
    AssetTile,
    Layout,
    Button,
    FileButton,
    Select,
    Checkbox,
    Icon,
    Note,
    SearchField,
    Pager,
  } from '@osu-toolbox/ui';
  import type { Studio } from './studio.svelte';
  import type { Files } from './desktop';
  import { display, keyOf, slot, groupSlots, replacement } from './mixer';
  import { convertVector } from './vector';
  import { uploaded } from './storage';
  import { isSound } from './draft';
  import { onMount } from 'svelte';
  import SlotComparison from './SlotComparison.svelte';
  import { animationFps } from './animation';
  let { s, target, original }: { s: Studio; target: string; original: string[] } = $props();
  type Option = {
    id: string;
    label: string;
    source: string;
    names: string[];
    kind: 'installed' | 'upload' | 'donor';
    fps?: number;
    bytes: number;
    posterSize?: number;
  };
  let editing = $state('');
  let preferences = $derived(
    (s.page === 'sounds' ? s.soundFilters : s.elementFilters).alternatives,
  );
  let page = $state(0);
  let selected = $state('');
  let size = $state(4);
  const key = (o: Option) => o.id + '|' + o.names[0];
  const starred = (o: Option) =>
    o.kind === 'upload'
      ? s.uploadStars.includes(key(o))
      : s.favorites.some(
          (f) =>
            (o.kind === 'donor' ? f.id === o.id : f.installed?.id === o.id) &&
            (!f.asset || o.names.includes(f.asset)),
        );
  const specific = (o: Option) =>
    o.kind === 'upload'
      ? s.uploadStars.includes(key(o))
      : s.favorites.some(
          (f) =>
            (o.kind === 'donor' ? f.id === o.id : f.installed?.id === o.id) &&
            o.names.includes(f.asset),
        );
  let sound = $derived(target.startsWith('sound:'));
  let options = $derived.by(() => {
    const result: Option[] = [];
    const installed = new Map(s.installed.map((x, i) => [x.id, { ...x, index: i + 1 }]));
    for (const meta of s.sourceIndex) {
      const skin = installed.get(meta.id);
      if (!skin) continue;
      const matches = meta.files.filter((f) => keyOf(f.name) === target);
      if (!matches.length) continue;
      result.push({
        id: skin.id,
        label: skin.name,
        source: 'osu!' + skin.source + ' · #' + skin.index,
        kind: 'installed',
        names: matches.map((f) => f.name),
        bytes: matches.reduce((n, f) => n + f.bytes, 0),
        posterSize: matches[0]?.bytes,
        fps: meta.fps,
      });
    }
    if (s.donor) {
      const names = groupSlots(Object.keys(s.donor.files)).get(target);
      if (names)
        result.push({
          id: s.donor.id,
          label: s.donor.name,
          source: 'Donor · ' + s.donor.client,
          names,
          kind: 'donor',
          bytes: 0,
          fps: animationFps(s.donor.files),
        });
    }
    for (const item of s.shelf)
      for (const [group, names] of groupSlots(item.names)) {
        if (group.startsWith(sound ? 'sound:' : 'image:'))
          result.push({
            id: item.id,
            label: slot(names[0]!),
            source: 'Toolbox upload',
            kind: 'upload',
            names,
            bytes: 0,
          });
      }
    return result
      .filter(
        (o) =>
          (!preferences.filter ||
            (preferences.filter === 'stars' ? starred(o) : o.kind === preferences.filter)) &&
          (o.label + ' ' + o.source).toLowerCase().includes(preferences.term.trim().toLowerCase()),
      )
      .sort(
        (a, b) =>
          (preferences.prioritize ? Number(starred(b)) - Number(starred(a)) : 0) ||
          (preferences.sort === 'count'
            ? b.names.length - a.names.length
            : preferences.sort === 'bytes'
              ? b.bytes - a.bytes
              : preferences.sort === 'source'
                ? a.source.localeCompare(b.source)
                : 0) ||
          a.label.localeCompare(b.label),
      );
  });
  let index = $derived(Math.min(page, Math.max(0, Math.ceil(options.length / size) - 1)));
  let items = $derived(options.slice(index * size, index * size + size));
  let active = $derived(items.find((o) => key(o) === selected) ?? items[0]);
  let loaded = $state.raw<Record<string, Files>>({});
  let error = $state('');
  let mounted = false;
  onMount(() => {
    mounted = true;
    void s.indexSources().catch(() => (s.problem = 'Cannot read source index.'));
    return () => {
      mounted = false;
    };
  });
  function convert(file: File) {
    const draft = s.draft;
    void s.run(async () => {
      const { name, width, height, png } = await convertVector(file);
      if (!mounted || s.draft !== draft) return;
      const id = await s.keep({ [name]: png });
      if (!mounted || s.draft !== draft) return;
      preferences.filter = 'upload';
      preferences.term = '';
      const match = options.findIndex((o) => o.id === id && o.names.includes(name));
      if (match < 0) throw Error('The PNG was saved. Reopen Toolbox uploads to preview it.');
      page = Math.floor(match / size);
      selected = key(options[match]!);
      proposed = undefined;
      s.notice =
        'Saved ' +
        name +
        ' · ' +
        width +
        ' × ' +
        height +
        ' px to Toolbox uploads. Apply replacement replaces all frames and densities in this slot.';
    });
  }
  async function get(o: Option, cancelled: () => boolean) {
    if (o.kind === 'upload') return uploaded(o.id, o.names);
    if (o.kind === 'donor')
      return Object.fromEntries(o.names.map((file) => [file, s.donor!.files[file]!]));
    if (o.bytes > 48 * 1024 * 1024 || o.names.length > 512)
      throw Error('Open this large skin as a donor for a full preview.');
    const files: Files = {};
    for (let i = 0; i < o.names.length; i += 128) {
      if (cancelled()) return {};
      Object.assign(files, await s.bridge!.members(o.id, o.names.slice(i, i + 128)));
    }
    if (o.names.some((n) => !files[n])) throw Error('A source changed. Refresh the skin library.');
    return files;
  }
  $effect(() => {
    const primary = active;
    const batch = primary ? [primary, ...items.filter((o) => o !== primary)] : [];
    const autoplay = s.motion === 'visible';
    let cancelled = false;
    loaded = {};
    const timer = setTimeout(async () => {
      const results: Record<string, Files> = {};
      error = '';
      let spare = 8 * 1024 * 1024;
      for (const o of batch) {
        if (cancelled) return;
        try {
          // At most one full-size selection. Animate other small visible families within
          // one shared page budget, otherwise fetch just their poster.
          const complete =
            primary === o ||
            (autoplay && o.bytes > 0 && o.bytes <= spare && !sound && o.names.length <= 64);
          if (primary !== o && (sound || ((o.posterSize ?? 0) > spare && !complete))) continue;
          const names = complete ? o.names : o.names.slice(0, 1);
          const data = await get({ ...o, names }, () => cancelled);
          const size = Object.values(data).reduce((n, v) => n + v.length * 0.75, 0);
          if (primary !== o) {
            if (size > spare) continue;
            spare -= size;
          }
          results[key(o)] = data;
        } catch (e) {
          if (!cancelled) error = e instanceof Error ? e.message : 'Cannot read candidate.';
        }
        if (!cancelled) loaded = { ...results };
      }
    }, 110);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  });
  async function star(o: Option) {
    if (o.kind === 'upload') {
      const next = specific(o)
        ? s.uploadStars.filter((k) => k !== key(o))
        : [...s.uploadStars, key(o)];
      s.write('uploadStars', next);
      s.uploadStars = next;
    } else if (o.kind === 'donor') {
      s.star(s.donor!, o.names[0]);
    } else
      await s.starInstalled(
        s.installed.find((k) => k.id === o.id)!,
        o.names[0]!,
      );
  }
  let candidate = $derived(
    active && active.names.every((n) => !!loaded[key(active!)]?.[n])
      ? loaded[key(active)]
      : undefined,
  );
  let base = $derived(
    original.length ? display(s.draft!.files, original, animationFps(s.draft!.files)) : undefined,
  );
  let proposed = $state.raw<{ id: string; base: NonNullable<Studio['draft']> }>();
  function choose(o: Option) {
    selected = key(o);
    proposed = { id: selected, base: s.draft! };
  }
  const projecting = $derived(s.links.slots.length > 0);
  $effect(() => {
    if (
      !projecting ||
      !active ||
      !candidate ||
      proposed?.id !== key(active) ||
      proposed.base !== s.draft
    )
      return;
    const label = active.label + ' · ' + active.source;
    let projection;
    try {
      const files = replacement(proposed.base.files, target, candidate, active.names);
      projection = { base: proposed.base, files, label };
      s.proposal = projection;
    } catch {
      return;
    }
    return () => {
      if (s.proposal === projection) s.proposal = undefined;
    };
  });
  function apply() {
    if (!active || !candidate) return;
    const files = replacement(s.draft!.files, target, candidate, active.names);
    proposed = undefined;
    s.edit(files);
    s.selected = Object.keys(files).find((f) => keyOf(f) === target) ?? '';
    s.notice =
      'Applied ' +
      active.label +
      ' · ' +
      active.source +
      ' to ' +
      target.split(':')[1] +
      '. Undo restores the full slot.';
  }
</script>

<Layout kind="between">
  <strong>Alternatives</strong>
  {#if !sound}
    <FileButton label="Convert SVG to PNG" accept=".svg" disabled={s.busy} select={convert} />
  {/if}
  <Button
    size="sm"
    variant="outline"
    disabled={s.busy || !s.bridge}
    onclick={() =>
      s.run(async () => {
        await s.keep(await s.bridge!.assets());
        preferences.filter = 'upload';
        page = 0;
      })}
  >
    <Icon name="Plus" />Upload {sound ? 'sounds' : 'artwork'}
  </Button>
</Layout>
<Layout kind="search">
  <SearchField
    label="Search sources"
    placeholder="Skins and uploads…"
    bind:value={
      () => preferences.term,
      (v) => {
        preferences.term = v;
        page = 0;
      }
    }
  />
  <Select
    label="Sources"
    bind:value={
      () => preferences.filter,
      (v) => {
        preferences.filter = v;
        page = 0;
      }
    }
    options={[
      { label: 'All sources', value: '' },
      { label: 'Installed skins', value: 'installed' },
      { label: 'Toolbox uploads', value: 'upload' },
      { label: 'Favorites', value: 'stars' },
    ]}
  />
</Layout>
<Layout kind="row">
  <Select
    compact
    label="Sort sources"
    bind:value={preferences.sort}
    options={[
      { label: 'Skin name', value: 'name' },
      { label: 'Source', value: 'source' },
      { label: 'File count', value: 'count' },
      { label: 'Installed size', value: 'bytes' },
    ]}
  />
  <Checkbox label="Favorites first" bind:checked={preferences.prioritize} />
  {#if s.indexing}<Note live>Reading skin index…</Note>{:else if s.skipped}<Note>
      {s.skipped} unavailable sources
    </Note>{/if}
</Layout>
<Layout kind="tiles">
  {#each items as o (key(o))}
    {@const data = loaded[key(o)]}
    {@const media = data ? display(data, o.names, o.fps, o.bytes) : undefined}
    <Layout kind="tight">
      <AssetTile
        label={o.label}
        detail={o.source}
        info={o.label + ' · ' + (media?.info ?? 'Loading…')}
        kind={sound ? 'sound' : 'image'}
        src={media?.src}
        frames={media?.frames}
        fps={media?.fps}
        play={s.motion === 'visible' || (s.motion === 'selected' && o === active)}
        active={o === active}
        onclick={() => choose(o)}
        oninspect={!sound
          ? () => {
              choose(o);
              editing = key(o);
            }
          : undefined}
      />
      <Layout kind="between">
        <Button
          size="icon-sm"
          variant={specific(o) ? 'secondary' : 'ghost'}
          aria-label={'Favorite from ' + o.label}
          aria-pressed={specific(o)}
          onclick={() => s.run(() => star(o))}
        >
          <Icon name="Star" />
        </Button>
        {#if sound}<Button
            size="sm"
            variant="outline"
            onclick={() =>
              s.run(async () => {
                selected = key(o);
                const sample =
                  data ?? (await get({ ...o, names: o.names.slice(0, 1) }, () => false));
                await s.listen(sample[o.names[0]!]!, o.names[0]!);
              })}
          >
            Listen
          </Button>{:else if media}<Note>
            {media.count ? media.count + ' frames' : media.info.split(' · ')[0]}
          </Note>{/if}
      </Layout>
    </Layout>
  {:else}<Note>
      No matches for this slot. Drop a file into Studio or choose another source.
    </Note>{/each}
</Layout>
{#if error}<Note live>{error}</Note>{/if}
{#if options.length}<Pager
    page={index}
    {size}
    pageSize={{
      choices: [4, 8, 16, 32],
      label: 'Alternatives per page',
      change: (n) => {
        size = n;
        page = 0;
      },
    }}
    total={options.length}
    noun="alternatives"
    change={async (v) => {
      page = v;
      selected = '';
    }}
  />{/if}
{#if active && candidate}
  {@const preview = display(candidate, active.names, active.fps)}
  {#if !sound}
    {#key key(active)}
      <SlotComparison
        {s}
        target={target.slice(6)}
        {base}
        {preview}
        name={active.label + ' · ' + active.source}
      />
    {/key}
    {#if editing === key(active)}
      <Note>
        Apply this replacement, then use Resize & edit frames to change your working copy. Source
        files stay untouched.
      </Note>
    {/if}
    {#if preview.count && preview.fps !== (animationFps(s.draft!.files) ?? preview.count)}
      <Note>
        The source uses {preview.fps} FPS. After applying, this animation follows the destination skin’s
        timing.
      </Note>
    {/if}
  {:else}<Note>{active.label} · {active.source} · {preview.info}</Note>{/if}
  {#if projecting}
    <Layout kind="between">
      {#if proposed && s.proposal}<Note live>Previewing {s.proposal.label} · Draft unchanged</Note>
        <Button size="sm" variant="outline" onclick={() => (proposed = undefined)}>
          Show working copy
        </Button>
      {:else}<Button size="sm" variant="outline" onclick={() => choose(active!)}>
          Preview in linked windows
        </Button>{/if}
    </Layout>
  {/if}
  <Layout kind="between">
    <Note>
      Replace {original.length} files in {target.slice(target.indexOf(':') + 1)} with {active.names
        .length} · {active.label} · {active.source} · {preview.info}
    </Note>
    <Button disabled={s.busy} onclick={() => s.run(apply)}>Apply replacement</Button>
  </Layout>
{/if}
