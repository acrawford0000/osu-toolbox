<script lang="ts">
  import { tick } from 'svelte';
  import {
    AppShell,
    Badge,
    Button,
    Checkbox,
    Field,
    Icon,
    Layout,
    MediaCover,
    Note,
    PageHeader,
    Panel,
    RailGroup,
    RailItem,
    screenHistory,
    StateView,
    Table,
  } from '@osu-toolbox/ui';
  import type { Request, Result, Selection, Verifier } from './desktop';
  import type { ReviewState } from './report';
  import { choose, comparable, delta, describe, key, label, mode, rules, tiers } from './report';
  import { sample } from './example';
  import Picker from './Picker.svelte';
  import { createPickerState } from './picker-state.svelte';
  import Review from './Review.svelte';
  import {
    loadVisibility,
    minorCounts,
    saveVisibility,
    visibleResult,
    type Visibility,
  } from './visibility';

  let {
    visible = true,
    backToToolbox,
    verifier,
  }: { visible?: boolean; backToToolbox?: string; verifier?: Verifier } = $props();
  type Page = 'open' | 'report' | 'overview' | 'checks' | 'snapshots' | 'settings';
  type Destination = {
    selection: Selection;
    example: boolean;
    choices: Record<string, number>;
    review: ReviewState;
  };
  let pending = $state.raw<Destination | null>(null);
  let navigation = 0;
  const picker = createPickerState();
  let page = $state<Page>('open');
  let saved = $state.raw<Result | null>(null);
  let visibility = $state.raw(loadVisibility());
  let result = $derived(saved && visibleResult(saved, visibility));
  let minorChecks = $derived(minorCounts(saved));
  let minorCount = $derived(
    [...minorChecks].reduce(
      (total, [id, count]) => (visibility.hidden.includes(id) ? total : total + count),
      0,
    ),
  );
  let history = $state.raw<Result[]>([]);
  let pinned = $state.raw<Result | null>(null);
  let compare = $state.raw<Result | null>(null);
  let overrides = $state.raw<Record<string, number>>({});
  let busy = $state(false);
  let error = $state(''),
    notice = $state(''),
    find = $state(''),
    resourceFilter = $state('');
  let onlySkipped = $state(false);
  let onlyMinor = $state(false);
  let focus = $state<ReviewState>({
    view: 'Findings',
    id: -1,
    scope: -1,
    check: '',
    level: '',
    search: '',
    untimed: false,
  });
  let r = $derived(result?.report);
  let current = $derived(r?.maps[focus.scope]);
  let skipped = $derived(r?.states.filter(([, , reason]) => !!reason) ?? []);
  let previous = $derived(compare ?? history[0]);
  let changes = $derived(
    result && previous ? delta(visibleResult(previous, visibility), result) : null,
  );
  let checks = $derived(
    rules.filter(
      (c) =>
        (!onlySkipped || skipped.some(([id]) => id === c.id)) &&
        (!onlyMinor || c.canBeNegligible || minorChecks.has(c.id)) &&
        [c.id, c.category, label(c.id), ...c.criteria]
          .join(' ')
          .toLowerCase()
          .includes(find.toLowerCase()),
    ),
  );
  const restoreScreen = screenHistory({
    active: () => visible,
    // Keep only selection IDs, search metadata and controls in history.
    // A different set must be read again so its editor links use a live run.
    read: () => ({
      page: page === 'report' ? focus.view : page,
      search: picker.snapshot(),
      destination:
        pending ??
        (saved && {
          selection: saved.selection,
          example: !saved.run,
          choices: overrides,
          review: { ...focus },
        }),
    }),
    restore: ({ page: next, search, destination }) => {
      navigation++;
      notice = '';
      error = '';
      picker.restore(search);
      if (next === 'Findings' || next === 'Timeline' || next === 'Matrix') {
        focus.view = next;
        page = 'report';
      } else page = next;
      pending = null;
      if (
        next !== 'open' &&
        destination &&
        (destination.selection.id !== saved?.selection.id ||
          destination.selection.installation !== saved.selection.installation)
      ) {
        pending = destination;
        saved = null;
        history = [];
        compare = pinned = null;
        reopen();
      }
    },
    focus: () => (page === 'open' ? document.getElementById('set-' + picker.selected) : null),
  });
  async function visit(p: Page) {
    navigation++;
    pending = null;
    page = p;
    notice = '';
    await tick();
    if (visible) {
      document.getElementById('main')?.focus({ preventScroll: true });
      window.scrollTo(0, 0);
    }
  }
  function inspect(id = '', negligible = false) {
    find = id;
    onlyMinor = negligible;
    onlySkipped = false;
    void visit('checks');
  }
  async function source(id: string) {
    notice = '';
    try {
      await verifier?.criterion(id);
    } catch (e) {
      notice = String(e);
    }
  }
  function changeVisibility(next: Visibility) {
    const selected = r?.issues[focus.id];
    visibility = next;
    if (!saveVisibility(next))
      notice = 'This preference is available for the current session only.';
    if (!r) return;
    if (!next.showMinor && focus.level === 'Minor') focus.level = '';
    let id = selected ? r.issues.indexOf(selected) : -1;
    if (id < 0) id = r.issues.findIndex((i) => (i.map ?? -1) === focus.scope);
    focus.id = id;
    focus.check = r.issues[id]?.check ?? '';
    focus.untimed = r.issues[id]?.time === null;
  }
  function showMinor(show: boolean) {
    changeVisibility({ ...visibility, showMinor: show });
  }
  function includeMinor(id: string, include: boolean) {
    const hidden = visibility.hidden.filter((x) => x !== id);
    if (!include) hidden.push(id);
    changeVisibility({ ...visibility, hidden });
  }
  function commit(incoming: Result, choices: Record<string, number>, goToReport = true) {
    const next = visibleResult(incoming, visibility);
    const prior = result;
    const same = prior && comparable(prior, next);
    const old = prior?.report.issues[focus.id];
    const match =
      old && same
        ? next.report.issues.findIndex((i) => key(next.report, i) === key(prior.report, old))
        : -1;
    const id = match >= 0 ? match : choose(next.report);
    const item = next.report.issues[id];
    focus = {
      view: same ? focus.view : 'Findings',
      id,
      scope: item ? (item.map ?? -1) : 0,
      check: item?.check ?? '',
      level: same ? focus.level : '',
      search: same ? focus.search : '',
      untimed: item?.time === null,
    };
    history =
      same && next.run && saved ? [{ ...saved, artwork: null }, ...history].slice(0, 5) : [];
    if (!same) pinned = null;
    compare = null;
    saved = incoming;
    overrides = choices;
    error = '';
    if (goToReport) void visit('report');
  }
  function reopen() {
    if (!pending || busy) return;
    const {
      selection: { installation, id },
      choices,
      example,
    } = pending;
    if (example) {
      commit(sample(), choices, false);
      focus = { ...pending.review };
      pending = null;
    } else {
      void check({ kind: 'set', installation, id }, choices, pending);
    }
  }
  function example() {
    commit(sample(), {});
  }
  async function check(
    request: Request,
    choices: Record<string, number> = {},
    returning?: Destination,
  ) {
    if (!verifier || busy) return;
    const start = navigation;
    busy = true;
    error = '';
    notice = '';
    try {
      const next = await verifier.check(request, choices);
      if (pending && pending !== returning) return;
      if (next) {
        const view = focus.view;
        commit(next, choices, !returning && start === navigation);
        if (returning && pending === returning) {
          const prior = returning.review;
          const issue = r?.issues[prior.id];
          if (issue?.check === prior.check && (issue.map ?? -1) === prior.scope)
            focus = { ...prior };
          else focus.view = prior.view;
          if (!visibility.showMinor && focus.level === 'Minor') focus.level = '';
        } else if (start !== navigation) focus.view = view;
      } else notice = 'Folder selection cancelled.';
    } catch (e) {
      if (start === navigation) {
        error = String(e);
        if (returning) page = 'open';
      }
    } finally {
      busy = false;
      if (pending === returning) pending = null;
      if (pending) reopen();
    }
  }
  function recheck(choices = overrides) {
    if (!result || busy) return;
    if (!result.run) {
      example();
      notice = 'Example restored. Open a saved mapset in Toolbox to check your changes.';
      return;
    }
    void check({ kind: 'recheck', run: result.run }, choices);
  }
  function override(file: string, tier: number) {
    const next = { ...overrides };
    if (tier) next[file] = tier;
    else delete next[file];
    recheck(next);
  }
  async function jump(issue: number) {
    const target = r?.issues[issue];
    if (!saved?.run || !target || !verifier || busy) return;
    const index = saved.report.issues.indexOf(target);
    if (index < 0) return;
    try {
      await verifier.jump(saved.run, index);
      notice =
        'Sent the time to the system osu! handler. If the editor didn’t move, copy the time.';
    } catch (e) {
      notice = String(e);
    }
  }
  function keyboard(e: KeyboardEvent) {
    if (
      !visible ||
      page !== 'report' ||
      e.key !== 'F5' ||
      e.ctrlKey ||
      e.metaKey ||
      e.altKey ||
      document.querySelector('[role="dialog"]') ||
      (e.target instanceof Element && e.target.closest('input,select,textarea,[contenteditable]'))
    )
      return;
    e.preventDefault();
    recheck();
  }
  function viewScope(index: number) {
    const i = r?.issues.findIndex((x) => (x.map ?? -1) === index) ?? -1;
    focus = {
      view: 'Findings',
      scope: index,
      id: i,
      check: r?.issues[i]?.check ?? '',
      search: '',
      level: '',
      untimed: r?.issues[i]?.time === null,
    };
    void visit('report');
  }
</script>

<svelte:window onkeydown={keyboard} onpopstate={restoreScreen} />
{#snippet rail()}
  <RailGroup label="Mapset">
    <RailItem
      icon="Layers"
      current={page === 'report' || page === 'open'}
      count={r ? String(r.issues.length) : undefined}
      onclick={() => visit(r ? 'report' : 'open')}
    >
      Findings
    </RailItem>
    {#if r}
      <RailItem icon="ChartLine" current={page === 'overview'} onclick={() => visit('overview')}>
        Overview
      </RailItem>
      <RailItem icon="History" current={page === 'snapshots'} onclick={() => visit('snapshots')}>
        Snapshots
      </RailItem>
    {/if}
  </RailGroup>
  <RailGroup label="Reference">
    <RailItem icon="BookOpen" current={page === 'checks'} onclick={() => inspect()}>
      Checks & criteria
    </RailItem>
  </RailGroup>
{/snippet}
{#snippet back()}
  <Button variant="outline" onclick={() => visit(result ? 'report' : 'open')}>
    <Icon name="ArrowLeft" />{result ? 'Back to findings' : 'Choose set'}
  </Button>
{/snippet}
{#if visible}
  <AppShell
    name="Mapset Verifier"
    {rail}
    {backToToolbox}
    settings={{ current: page === 'settings', onclick: () => visit('settings') }}
  >
    {#if busy}
      <Layout kind="review">
        <Note live>
          Reading the saved files and checking all difficulties… {result
            ? 'Showing the previous report until the new run finishes.'
            : ''}
        </Note>
        <Button variant="outline" onclick={() => verifier?.cancel()}>Cancel</Button>
      </Layout>
    {/if}
    {#if error}<StateView
        kind="error"
        title={result ? 'Check failed · previous results retained' : 'Couldn’t check this set'}
        description={error}
      >
        {#snippet action()}<Button variant="outline" onclick={() => (error = '')}>
            Dismiss
          </Button>{/snippet}
      </StateView>{/if}
    {#if notice}<Note live>{notice}</Note>{/if}
    {#if page === 'open'}
      <PageHeader
        title="Mapset Verifier"
        description="Review saved maps without changing the originals."
      >
        {#snippet actions()}{#if result}{@render back()}{/if}{/snippet}
      </PageHeader>
      <Picker state={picker} {verifier} {busy} open={check} demo={example} />
    {:else if page === 'settings'}
      <PageHeader title="Verifier settings">
        {#snippet actions()}{@render back()}{/snippet}
      </PageHeader>
      <Picker settings state={picker} {verifier} {busy} open={check} demo={example} />
      <Panel icon="Layers" title="Findings">
        <Checkbox
          label="Show negligible issues"
          description="Include small discrepancies in findings, timelines, the matrix and comparisons. All checks still run."
          bind:checked={() => visibility.showMinor, showMinor}
        />
        <Layout kind="row">
          <Button variant="outline" onclick={() => inspect('', true)}>
            Choose negligible checks
          </Button>
          {#if visibility.hidden.length}
            <Button variant="ghost" onclick={() => changeVisibility({ ...visibility, hidden: [] })}>
              Restore {visibility.hidden.length} excluded
            </Button>
          {/if}
        </Layout>
        <Note>Star ratings use lazer calculations for both stable and lazer mapsets.</Note>
      </Panel>
      <Panel icon="ExternalLink" title="Editor links">
        <Note>
          Open the matching difficulty in osu! first. Timestamps use the system osu! handler. Ctrl
          or Cmd click a time to copy it. Use [ and ] to move through findings and F5 to check
          again.
        </Note>
        <Note>
          Reports, pinned snapshots and difficulty overrides last for this session. No map files are
          changed.
        </Note>
      </Panel>
    {:else if page === 'checks'}
      <PageHeader title="Checks & criteria">
        {#snippet actions()}{@render back()}{/snippet}
      </PageHeader>
      <Panel title="Mapset Verifier 2.2 reference" icon="BookOpen">
        <Note>
          116 reference checks across four modes. Two taiko barline checks use the timing fixes from
          2.3 beta 1. Coverage varies by map and available files. Review attribution, artist
          permissions and mapping intent manually. A report cannot establish rankability.
        </Note>
        <Layout kind="field-action">
          <Field type="search" label="Search checks or criteria" bind:value={find} /><Button
            variant="outline"
            onclick={() => {
              find = '';
              onlySkipped = false;
              onlyMinor = false;
            }}
          >
            Show all
          </Button>
        </Layout>
        {#if r}<Layout kind="row">
            <Button
              aria-pressed={onlySkipped}
              variant={onlySkipped ? 'secondary' : 'outline'}
              onclick={() => (onlySkipped = !onlySkipped)}
            >
              Skipped or partial ({skipped.length})
            </Button>
          </Layout>{/if}
        {#if onlyMinor}<Note>
            Choose which negligible issues to include when “Show negligible issues” is on. Higher
            severities always stay available.
          </Note>{/if}
        {#each checks as c (c.id)}
          <Layout kind="item">
            <Layout kind="between">
              <strong>{label(c.id)}</strong><Badge>{c.category} · {c.scope}</Badge>
            </Layout>
            <Note>{c.id} · {c.modes}</Note>
            {#if c.canBeNegligible || minorChecks.has(c.id)}
              <Checkbox
                label={'Include negligible issues for ' + label(c.id)}
                bind:checked={
                  () => !visibility.hidden.includes(c.id), (checked) => includeMinor(c.id, checked)
                }
              />
            {/if}
            {#each skipped.filter(([id]) => id === c.id) as [, col, reason] (col)}
              <Note>{r?.maps[col ?? -1]?.name ?? 'General'} · {reason}</Note>
            {/each}
            {#each c.criteria as criterion (criterion)}
              <Layout kind="row">
                <Button
                  size="auto"
                  variant="link"
                  onclick={() => {
                    find = criterion;
                    onlySkipped = false;
                  }}
                >
                  {criterion.replaceAll('-', ' ')}
                </Button>
                {#if verifier}
                  <Button
                    size="sm"
                    variant="ghost"
                    aria-label={'Read wiki source for ' + criterion}
                    onclick={() => source(criterion)}
                  >
                    <Icon name="ExternalLink" />Wiki source
                  </Button>
                {/if}
              </Layout>
            {:else}<Note>Manual guidance · no direct criterion link in the reference.</Note>{/each}
          </Layout>
        {:else}<Note>No checks match this selection.</Note>{/each}
      </Panel>
    {:else if result && r}
      {#if page === 'report'}
        <MediaCover
          size="banner"
          src={result.artwork ?? undefined}
          heading={r.title || result.selection.title}
          byline={(r.artist || 'Unknown artist') +
            ' · Mapped by ' +
            (current?.creator || r.maps[0]?.creator || 'Unknown mapper')}
          detail={(result.run ? '' : 'Example · ') +
            'osu!' +
            result.selection.client +
            ' · ' +
            (current ? mode(current) : 'General') +
            ' · ' +
            r.maps.length +
            ' difficulties'}
        >
          {#snippet actions()}
            <Button variant="secondary" disabled={busy} onclick={() => visit('open')}>
              <Icon name="FolderOpen" />Change set
            </Button>
            <Button disabled={busy} onclick={() => recheck()}>
              <Icon name="RefreshCw" />Recheck <kbd>F5</kbd>
            </Button>
          {/snippet}
        </MediaCover>
        {#if r.warnings.length}
          <Layout kind="review">
            <Badge variant="warning">Partial report</Badge><Note>{r.warnings[0]}</Note><Button
              size="sm"
              variant="outline"
              onclick={() => visit('overview')}
            >
              Review inputs ({r.warnings.length})
            </Button>
          </Layout>
        {/if}
        <Review
          {result}
          {busy}
          bind:focus
          {inspect}
          {override}
          {jump}
          {minorCount}
          showMinor={visibility.showMinor}
          onMinor={showMinor}
        />
        <Layout kind="review">
          <Button size="sm" variant="ghost" onclick={() => visit('snapshots')}>
            <Icon name="History" />{changes
              ? changes.resolved.length + ' resolved · Compare last check'
              : 'Check history'}
          </Button>
          <Button
            size="sm"
            variant="ghost"
            onclick={() => {
              inspect();
              onlySkipped = true;
            }}
          >
            <Icon name="CircleDashed" />{skipped.length} skipped or partial
          </Button>
          <Button size="sm" variant="ghost" onclick={() => inspect()}>
            <Icon name="BookOpen" />Manual review · Checks & criteria
          </Button>
        </Layout>
      {:else if page === 'overview'}
        <PageHeader title="Overview" description={r.artist + ' · ' + r.title}>
          {#snippet actions()}{@render back()}{/snippet}
        </PageHeader>
        {#each r.warnings as warning, i (i)}<Note>{warning}</Note>{/each}
        <Panel title="Difficulty spread" icon="Layers">
          <Table.Root aria-label="Difficulty spread">
            <Table.Header>
              <Table.Row>
                {#each ['Difficulty', 'Mode', 'Tier', 'Stars', 'CS', 'AR', 'OD', 'HP', 'Objects', 'Timing points'] as title (title)}<Table.Head
                    scope="col"
                  >
                    {title}
                  </Table.Head>{/each}
              </Table.Row>
            </Table.Header>
            <Table.Body>
              {#each r.maps as d, i (d.file)}
                <Table.Row>
                  <Table.Cell>
                    <Button variant="link" size="auto" onclick={() => viewScope(i)}>
                      {d.name}
                    </Button>
                  </Table.Cell><Table.Cell>{mode(d)}</Table.Cell><Table.Cell>
                    {tiers[d.tier]}
                  </Table.Cell>
                  {#each [d.stars?.toFixed(2) ?? '—', d.cs.toFixed(1), d.ar.toFixed(1), d.od.toFixed(1), d.hp.toFixed(1), d.objects, d.timing] as n, k (k)}<Table.Cell
                      numeric
                    >
                      {n}
                    </Table.Cell>{/each}
                </Table.Row>
              {/each}
            </Table.Body>
          </Table.Root>
        </Panel>
        <Panel title={'Resources · ' + r.files.length} icon="FolderOpen">
          <Field type="search" label="Search filenames" bind:value={resourceFilter} />
          {@const matches = r.files.filter((f) =>
            f.name.toLowerCase().includes(resourceFilter.toLowerCase()),
          )}
          {#each matches.slice(0, 200) as f, i (i)}<Layout kind="between">
              <strong>{f.name}</strong><Note>
                {f.size.toLocaleString()} bytes · {f.detail ??
                  (f.available ? 'Read' : 'Metadata only')}
              </Note>
            </Layout>{/each}
          {#if matches.length > 200}<Note>
              Showing the first 200 matches. Refine the filename to see more.
            </Note>{/if}
        </Panel>
      {:else}
        <PageHeader
          title="Snapshots"
          description="Compare reports and saved file revisions in this session."
        >
          {#snippet actions()}{@render back()}{/snippet}
        </PageHeader>
        <Layout kind="review">
          <Note>Last five checks for this mapset plus one pinned result.</Note>
          <Button variant="outline" onclick={() => (pinned = saved)}>
            <Icon name="Pin" />Pin current check
          </Button>
          {#if pinned}<Button
              variant="ghost"
              onclick={() => {
                pinned = null;
                compare = null;
              }}
            >
              Unpin check {pinned.run}
            </Button>{/if}
        </Layout>
        <Layout kind="row">
          {#each history as snapshot (snapshot.run)}<Button
              variant={previous === snapshot ? 'secondary' : 'outline'}
              onclick={() => (compare = snapshot)}
            >
              Check {snapshot.run || 'example'}
            </Button>{/each}
          {#if pinned && pinned.run !== result.run}<Button
              variant="outline"
              onclick={() => (compare = pinned)}
            >
              Pinned · {pinned.run}
            </Button>{/if}
        </Layout>
        {#if previous && changes}
          <Panel title="Since the selected check">
            <Note>
              {changes.unchanged} unchanged · {changes.unverified.length} could not be compared reliably.
              Missing data and skipped checks never count as fixes.
            </Note>
            {#each [{ name: 'New', list: changes.added }, { name: 'Resolved', list: changes.resolved }, { name: 'Changed evidence', list: changes.changed }, { name: 'Improved', list: changes.improved }, { name: 'Worsened', list: changes.worse }] as block (block.name)}
              <strong>{block.name} · {block.list.length}</strong>
              {#each block.list.slice(0, 80) as item, i (i)}<Note>
                  {describe(block.name === 'Resolved' ? previous.report : r, item)}
                </Note>{/each}
            {/each}
          </Panel>
          <Panel title="Saved difficulties">
            {#each r.maps as d (d.file)}
              {@const old = previous.report.maps.find((x) => x.file === d.file)}
              <Layout kind="between">
                <strong>{d.name}</strong><Note>
                  {!old
                    ? 'Added'
                    : old.revision === d.revision
                      ? 'Unchanged'
                      : 'Changed · ' +
                        old.objects +
                        ' → ' +
                        d.objects +
                        ' objects · ' +
                        old.timing +
                        ' → ' +
                        d.timing +
                        ' points'}
                </Note>
              </Layout>
            {/each}
            {#each previous.report.maps.filter((d) => !r?.maps.some((x) => x.file === d.file)) as d (d.file)}<Note>
                Removed · {d.file}
              </Note>{/each}
          </Panel>
        {:else}
          <StateView
            title="No earlier check yet"
            description="Save your changes in osu! and recheck this mapset to compare results."
          />
        {/if}
      {/if}
    {/if}
  </AppShell>
{/if}
