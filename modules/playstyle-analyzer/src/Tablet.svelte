<script module lang="ts">
  import type { Period, Area } from './aim';
  export type Draft = {
    setup: string;
    client: string;
    start: string;
    end: string;
    width: string;
    height: string;
    x: string;
    y: string;
    rotation: string;
    slot: string;
    readAt: number;
    profiles: (Area | null)[];
    editing: Period | null;
  };
</script>

<script lang="ts">
  import { untrack, onDestroy } from 'svelte';
  import {
    Button,
    Checkbox,
    Dialog,
    Field,
    Layout,
    Note,
    Panel,
    Select,
    LabelValue,
  } from '@osu-toolbox/ui';
  import type { Desktop } from './desktop';
  import { belongs, validate, type Evidence } from './aim';
  let {
    desktop,
    player,
    drafts,
    periods,
    save,
    inspect,
    rows,
  }: {
    desktop: Desktop;
    player: string;
    drafts: Map<string, Draft>;
    periods: Period[];
    save: (next: Period[]) => boolean;
    inspect: (id: string) => void;
    rows: Evidence[];
  } = $props();
  let setup = $state(''),
    client = $state('stable'),
    start = $state(''),
    end = $state('');
  let width = $state(''),
    height = $state(''),
    x = $state(''),
    y = $state(''),
    rotation = $state('');
  let profiles = $state.raw<(Area | null)[]>([]),
    slot = $state(''),
    readAt = $state(0),
    busy = $state(false);
  let editing = $state.raw<Period | null>(null),
    confirmed = $state(false),
    message = $state('');
  const owner = untrack(() => player);
  const prior = untrack(() => drafts.get(owner));
  untrack(() => {
    if (prior) {
      ({ setup, client, start, end, width, height, x, y, rotation, slot, readAt, profiles } =
        prior);
      editing =
        periods.find(
          (p) => p.start === prior.editing?.start && p.client === prior.editing?.client,
        ) ?? null;
      if (prior.editing && !editing) edit(null);
    }
  });
  onDestroy(() => {
    if (setup || start || end || width || height || x || y || rotation || editing)
      drafts.set(owner, {
        setup,
        client,
        start,
        end,
        width,
        height,
        x,
        y,
        rotation,
        slot,
        readAt,
        profiles,
        editing,
      });
    else drafts.delete(owner);
  });
  const iso = (t: number) => new Date(t).toISOString().slice(0, -1);
  const active = $derived(editing?.observed ?? (slot ? readAt : null));
  function fill(area?: Area) {
    width = area ? String(area.width) : '';
    height = area ? String(area.height) : '';
    x = area ? String(area.x) : '';
    y = area ? String(area.y) : '';
    rotation = area ? String(area.rotation) : '';
    confirmed = false;
  }
  function edit(p: Period | null) {
    editing = p;
    profiles = [];
    slot = '';
    message = '';
    setup = p?.setup ?? '';
    client = p?.client ?? 'stable';
    start = p ? iso(p.start) : '';
    end = p?.end ? iso(p.end) : '';
    fill(p ?? undefined);
  }
  function select(value: string) {
    slot = value;
    fill(profiles[Number(slot) - 1] ?? undefined);
    start = slot ? iso(readAt) : '';
    end = '';
    message = slot
      ? 'Verify the saved area and active profile in OpenTabletDriver. Recording starts at observation.'
      : '';
  }
  async function read() {
    busy = true;
    edit(null);
    try {
      profiles = await desktop.areas();
      readAt = Date.now();
      if (!profiles.some(Boolean)) throw Error();
      if (profiles.length === 1) select('1');
      else
        message =
          'Multiple profiles. Confirm the matching profile by its position and dimensions or enter manually.';
    } catch {
      message = 'No supported absolute profile found. Enter a verified absolute setup manually.';
    } finally {
      busy = false;
    }
  }
  function timestamp(value: string) {
    if (!/^\d{4}-\d\d-\d\d(?:T\d\d:\d\d(?::\d\d(?:\.\d{3})?)?)?$/.test(value)) return NaN;
    const n = Date.parse(value + 'Z');
    return Number.isFinite(n) && iso(n).startsWith(value) ? n : NaN;
  }
  function submit() {
    if (
      !confirmed ||
      !setup.trim() ||
      [width, height, x, y, rotation].some((v) => !/^[-+]?(?:\d+\.?\d*|\.\d+)$/.test(v.trim()))
    ) {
      message = 'Enter the complete area and setup, then confirm absolute input.';
      return;
    }
    const p: Period = {
      start: active ?? timestamp(start),
      end: end ? timestamp(end) : null,
      client: client === 'lazer' ? 'lazer' : 'stable',
      setup: setup.trim(),
      width: Number(width),
      height: Number(height),
      x: Number(x),
      y: Number(y),
      rotation: Number(rotation),
      profile: editing?.profile ?? (slot ? Number(slot) : null),
      observed: active,
    };
    const next = [...periods.filter((q) => q !== editing), p].sort((a, b) => b.start - a.start);
    if (!validate(next)) {
      message =
        'Check dimensions and UTC dates. Use a past start, a later end or blank, no overlapping periods for this client, and up to 100 periods.';
      return;
    }
    if (save(next)) {
      edit(null);
      message = 'Period saved locally.';
    }
  }
</script>

<Panel title={editing ? 'Edit period' : 'Record a tablet area'} compact>
  {#snippet action()}
    {#if !editing}<Button variant="outline" disabled={busy} onclick={read}>
        {busy ? 'Reading…' : 'Read current area'}
      </Button>{/if}
  {/snippet}
  <Note>
    Windows reads saved absolute areas only. Check the enabled device and profile yourself. For
    mouse, relative input, lazer’s own driver or uncertain periods, leave the plays unassigned. No
    settings are changed.
  </Note>
  {#if profiles.some(Boolean)}
    <Select
      label="OpenTabletDriver profile"
      options={[
        { value: '', label: 'Manual entry' },
        ...profiles.flatMap((a, i) =>
          a
            ? [
                {
                  value: String(i + 1),
                  label:
                    'Profile ' +
                    (i + 1) +
                    ' · ' +
                    a.width +
                    ' × ' +
                    a.height +
                    ' mm · ' +
                    a.x +
                    ', ' +
                    a.y +
                    ' · ' +
                    a.rotation +
                    '°',
                },
              ]
            : [],
        ),
      ]}
      bind:value={() => slot, select}
    />
  {/if}
  <Layout kind="duo">
    <Field
      label="Device, profile and display"
      placeholder="Identify this setup consistently"
      bind:value={setup}
    />
    <Select
      label="Game client"
      options={[
        { value: 'stable', label: 'osu!stable' },
        { value: 'lazer', label: 'osu!lazer with external driver' },
      ]}
      bind:value={client}
    />
    <Field
      label={active ? 'Observed from (UTC)' : 'From (UTC, inclusive)'}
      disabled={!!active}
      placeholder="YYYY-MM-DD or YYYY-MM-DDTHH:mm"
      bind:value={start}
    />
    <Field label="Until (UTC, exclusive)" placeholder="Blank while active" bind:value={end} />
  </Layout>
  <Layout kind="filters">
    <Field label="Width (mm)" disabled={!!active} bind:value={width} />
    <Field label="Height (mm)" disabled={!!active} bind:value={height} />
    <Field label="Centre X (mm)" disabled={!!active} bind:value={x} />
    <Field label="Centre Y (mm)" disabled={!!active} bind:value={y} />
    <Field label="Rotation (°)" disabled={!!active} bind:value={rotation} />
  </Layout>
  <Checkbox
    label="I used this absolute setup for these plays"
    description="End the period when you switch. A blank end also matches future saved plays until you close it."
    bind:checked={confirmed}
  />
  <Layout kind="row">
    <Button disabled={busy} onclick={submit}>
      {editing ? 'Save changes' : 'Save period'}
    </Button><Button variant="outline" onclick={() => edit(null)}>
      {editing ? 'Cancel' : 'Reset form'}
    </Button>
    {#if message}<Note live>{message}</Note>{/if}
  </Layout>
</Panel>
<Panel title="Confirmed periods" compact>
  {#snippet action()}
    {#if periods.length}<Dialog
        trigger="Clear history"
        title="Clear tablet history?"
        description="Remove all saved periods for this player in this window’s app. Scores and driver settings stay unchanged."
        confirm="Clear history"
        destructive
        onconfirm={() => {
          if (save([])) edit(null);
        }}
      />{/if}
  {/snippet}
  {#each periods as p (p.start + p.client)}
    <Layout kind="list-row">
      <Layout kind="tight">
        <LabelValue>
          {p.setup} · {p.client} · {p.width} × {p.height} mm · {p.profile
            ? 'Profile ' + p.profile
            : 'Manual'}
        </LabelValue>
        <Note>
          {iso(p.start)} → {p.end ? iso(p.end) : 'active'} UTC · {rows.filter((r) =>
            belongs(r.score, p),
          ).length} recordings
        </Note>
      </Layout>
      <Layout kind="row">
        <Button variant="outline" onclick={() => inspect(String(p.start) + p.client)}>
          Review aim
        </Button>
        <Button variant="secondary" onclick={() => edit(p)}>Edit</Button>
        <Dialog
          trigger="Remove"
          title="Remove period?"
          description="The plays will no longer be associated with this area."
          confirm="Remove"
          destructive
          onconfirm={() => {
            if (save(periods.filter((q) => q !== p))) edit(null);
          }}
        />
      </Layout>
    </Layout>
  {:else}<Note>
      No confirmed periods for this player. History stays in this app on this device.
    </Note>{/each}
</Panel>
