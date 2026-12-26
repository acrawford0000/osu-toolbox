<script lang="ts">
  import { SvelteMap } from 'svelte/reactivity';
  import {
    Button,
    Checkbox,
    Icon,
    Badge,
    Select,
    Panel,
    Note,
    Field,
    Layout,
    Table,
    EventTimeline,
    StateView,
    Modal,
  } from '@osu-toolbox/ui';
  import type { Result, Issue, Difficulty as ReportDifficulty } from './desktop';
  import {
    rules,
    rule,
    levels,
    levelLabel,
    applies,
    cellKey,
    label,
    stamp,
    mode,
    tiers,
    states,
    describe,
  } from './report';
  import type { ReviewState } from './report';
  let {
    result,
    focus = $bindable(),
    inspect,
    override,
    jump,
    showMinor,
    minorCount,
    onMinor,
    busy,
  }: {
    result: Result;
    focus: ReviewState;
    inspect: (id: string) => void;
    override: (file: string, tier: number) => void;
    jump: (i: number) => void;
    showMinor: boolean;
    minorCount: number;
    onMinor: (show: boolean) => void;
    busy: boolean;
  } = $props();
  type Row = Issue & { id: number };
  let r = $derived(result.report);
  let current = $derived(r.maps[focus.scope]);
  let group = $derived(current?.name ?? 'General');
  let rows = $derived(r.issues.map((x, id) => ({ ...x, id })));
  let checks = $derived(states(r));
  let message = $state('');
  let byCategory = $state(false);
  let closed = $state<string[]>([]);
  let showInspector = $state(true);
  let bulk = $state.raw<Row[]>([]);
  let confirm = $state(false);
  let requestedPage = $state(0);
  let matrixFilter = $state('attention');
  let limit = $state(30);
  let filtered = $derived.by(() => {
    const term = focus.search.trim().toLowerCase();
    return rows.filter(
      (i) =>
        (!focus.level || focus.level === i.level) &&
        (!term ||
          [i.message, label(i.check), rule(i.check)?.category ?? '', stamp(i.time), i.check]
            .join(' ')
            .toLowerCase()
            .includes(term)),
    );
  });
  let scopeRows = $derived(filtered.filter((i) => (i.map ?? -1) === focus.scope));
  let groups = $derived.by(() => {
    const index = new SvelteMap<string, Row[]>();
    for (const i of scopeRows) {
      const key = byCategory ? (rule(i.check)?.category ?? i.check) : i.check;
      const list = index.get(key) ?? [];
      list.push(i);
      index.set(key, list);
    }
    return [...index].sort(
      (a, b) => levels.indexOf(a[1][0]!.level) - levels.indexOf(b[1][0]!.level),
    );
  });
  let timed = $derived(scopeRows.filter((i) => i.time !== null).sort((a, b) => a.time! - b.time!));
  let untimed = $derived(scopeRows.filter((i) => i.time === null));
  let bucket = $derived(focus.untimed ? untimed : timed);
  let cells = $derived.by(() => {
    const index = new SvelteMap<string, Row[]>();
    for (const i of filtered) {
      const key = cellKey(i.check, i.map);
      const list = index.get(key) ?? [];
      list.push(i);
      index.set(key, list);
    }
    return index;
  });
  let unfiltered = $derived(new Set(rows.map((i) => cellKey(i.check, i.map))));
  let columns = $derived([-1, ...r.maps.map((_, i) => i)]);
  function reason(check: string, col: number) {
    const k = cellKey(check, col < 0 ? null : col);
    if (unfiltered.has(k) && !cells.has(k)) return 'Hidden by filters';
    return checkStatus(check, col);
  }
  function checkStatus(check: string, col: number) {
    const item = rule(check);
    const status = checks.get(cellKey(check, col < 0 ? null : col));
    // No invocation for an ineligible tier, mode or spread. Only actual
    // incomplete runs can leave applicable cells without a disposition.
    if (status === undefined)
      return r.warnings.length && item && applies(item, r.maps[col]) ? 'No result' : undefined;
    return status ?? (r.warnings.length ? 'Partial input' : null);
  }
  let matrix = $derived.by(() => {
    const inView = new Set(filtered.map((i) => i.check));
    return rules
      .filter((c) => {
        const matches = inView.has(c.id);
        if (focus.level && !matches) return false;
        if (
          focus.search &&
          !matches &&
          ![c.category, c.id, label(c.id)]
            .join(' ')
            .toLowerCase()
            .includes(focus.search.toLowerCase())
        )
          return false;
        if (
          result.run === 0 &&
          !columns.some((col) => checks.has(cellKey(c.id, col < 0 ? null : col)))
        )
          return false;
        if (matrixFilter === 'all') return true;
        const incomplete = columns.some((col) => !!checkStatus(c.id, col));
        if (matrixFilter === 'unavailable') return incomplete;
        return matches || (matrixFilter === 'attention' && incomplete);
      })
      .sort(
        (a, b) =>
          Number(inView.has(b.id)) - Number(inView.has(a.id)) ||
          label(a.id).localeCompare(label(b.id)),
      );
  });
  let matrixPage = $derived(
    Math.min(requestedPage, Math.max(0, Math.ceil(matrix.length / 16) - 1)),
  );
  let activeCell = $derived(
    cells.get(cellKey(focus.check, focus.scope < 0 ? null : focus.scope)) ?? [],
  );
  let list = $derived(
    focus.view === 'Timeline'
      ? bucket
      : focus.view === 'Matrix'
        ? activeCell
        : groups.flatMap((g) => g[1]),
  );
  let selected = $derived(list.find((i) => i.id === focus.id) ?? list[0]);
  let cursor = $derived(selected ? list.indexOf(selected) : -1);
  let tierChoices = $derived([
    { value: '0', label: 'Auto · ' + tiers[current?.inferred ?? 0] },
    ...tiers.slice(1).map((t, i) => ({ value: String(i + 1), label: t })),
  ]);
  function select(i: Row | undefined) {
    if (!i) return;
    focus.scope = i.map ?? -1;
    focus.id = i.id;
    focus.check = i.check;
    focus.untimed = i.time === null;
    showInspector = true;
  }
  function move(n: number) {
    select(list[cursor + n]);
  }
  function changeView(next: ReviewState['view']) {
    if (selected) select(selected);
    if (next === 'Matrix') {
      const n = matrix.findIndex((x) => x.id === focus.check);
      requestedPage = Math.max(0, Math.floor(n / 16));
    }
    focus.view = next;
  }
  function changeScope(col: number) {
    focus.scope = col;
    focus.id = -1;
    focus.check = '';
    closed = [];
    limit = 30;
    select(filtered.find((x) => (x.map ?? -1) === col));
  }
  function clear() {
    focus.search = '';
    focus.level = '';
    requestedPage = 0;
    matrixFilter = 'attention';
  }
  function keyboard(e: KeyboardEvent) {
    if (
      e.altKey ||
      e.ctrlKey ||
      e.metaKey ||
      e.defaultPrevented ||
      document.querySelector('[role="dialog"][data-state="open"]') ||
      (e.target instanceof Element && e.target.closest('input,select,textarea,[contenteditable]'))
    )
      return;
    if (e.key === '[' || e.key === ']') {
      e.preventDefault();
      move(e.key === '[' ? -1 : 1);
    }
  }
  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      message = 'Copied to clipboard.';
    } catch {
      message = 'Clipboard unavailable. Select the text to copy it.';
    }
  }
  function copyRows(items: Row[], approved = false) {
    if (items.length > 25 && !approved) {
      bulk = items;
      confirm = true;
      return;
    }
    confirm = false;
    void copy(items.map((i) => describe(r, i)).join('\n'));
  }
  function at(e: MouseEvent, i: Row) {
    select(i);
    if (e.ctrlKey || e.metaKey || !result.run || i.time! < 0 || i.time! >= 36000000)
      void copy(stamp(i.time));
    else jump(i.id);
  }
  function scrollToCell(c: string, col: number, items: Row[]) {
    focus.check = c;
    focus.scope = col;
    focus.id = -1;
    select(items[0]);
  }
</script>

<svelte:window onkeydown={keyboard} />

{#snippet totals(items: Row[])}
  <Layout kind="row">
    {#each levels as level (level)}
      {@const count = items.filter((i) => i.level === level).length}
      {#if count}<Badge
          variant={level === 'Problem' || level === 'Error'
            ? 'destructive'
            : level === 'Warning'
              ? 'warning'
              : 'info'}
        >
          {count}
          {levelLabel(level).toLowerCase()}{count > 1 && level !== 'Minor' ? 's' : ''}
        </Badge>{/if}
    {/each}
  </Layout>
{/snippet}
{#snippet severity(i: Row)}
  <Badge
    variant={i.level === 'Problem' || i.level === 'Error'
      ? 'destructive'
      : i.level === 'Warning'
        ? 'warning'
        : 'info'}
  >
    {levelLabel(i.level)}
  </Badge>
{/snippet}
{#snippet steps()}
  <Layout kind="row">
    <Button
      aria-label="Previous finding"
      title="Previous finding ["
      variant="outline"
      size="icon-sm"
      disabled={cursor <= 0}
      onclick={() => move(-1)}
    >
      <Icon name="ChevronLeft" />
    </Button>
    <Note>{cursor + 1} of {list.length}</Note>
    <Button
      aria-label="Next finding"
      title="Next finding ]"
      variant="outline"
      size="icon-sm"
      disabled={cursor < 0 || cursor >= list.length - 1}
      onclick={() => move(1)}
    >
      <Icon name="ChevronRight" />
    </Button>
  </Layout>
{/snippet}
{#snippet titleRow()}
  <Layout kind="review">
    <Layout kind="row">
      {#each ['Findings', 'Timeline', 'Matrix'] as view (view)}
        <Button
          variant={view === focus.view ? 'secondary' : 'ghost'}
          aria-pressed={view === focus.view}
          onclick={() => changeView(view as ReviewState['view'])}
        >
          <Icon
            name={view === 'Findings' ? 'Layers' : view === 'Timeline' ? 'ChartLine' : 'Table2'}
          />{view}
        </Button>
      {/each}
    </Layout>
    <Layout kind="row">
      <Checkbox
        label={'Show negligible (' + minorCount + ')'}
        bind:checked={
          () => showMinor,
          (checked) => {
            requestedPage = 0;
            onMinor(checked);
          }
        }
      />
      <Field
        label="Filter findings"
        compact
        type="search"
        placeholder="Filter findings"
        bind:value={
          () => focus.search,
          (v) => {
            focus.search = v;
            requestedPage = 0;
          }
        }
      />
      <Select
        label="Severity"
        compact
        options={[
          { label: 'All levels', value: '' },
          ...levels
            .filter((x) => showMinor || x !== 'Minor')
            .map((x) => ({ value: x, label: levelLabel(x) })),
        ]}
        bind:value={
          () => focus.level,
          (v) => {
            focus.level = v;
            requestedPage = 0;
          }
        }
      />
      {#if focus.search || focus.level}<Button variant="ghost" size="sm" onclick={clear}>
          Reset
        </Button>{/if}
    </Layout>
  </Layout>
{/snippet}
{#snippet diffSelect()}
  <Layout kind="review">
    <Layout kind="row">
      {#each columns as col (col)}
        {@const map = r.maps[col]}
        {@const findings = rows.filter((i) => (i.map ?? -1) === col)}
        {@const partial =
          r.warnings.length > 0 || r.states.some(([, k, why]) => (k ?? -1) === col && why)}
        <Button
          title={map ? mode(map) + ' · ' + map.file : 'Shared files and metadata'}
          variant={focus.scope === col ? 'secondary' : 'ghost'}
          aria-pressed={focus.scope === col}
          onclick={() => changeScope(col)}
        >
          <Icon
            name={findings.length ? 'CircleAlert' : partial ? 'CircleDashed' : 'CircleCheck'}
          />{map?.name ?? 'General'}
          {#if map && r.maps.some((x) => x.name === map.name && x.file !== map.file)}{mode(map)} · {map.creator}{/if}
          {#if findings.length}<Badge
              variant={findings.some((x) => x.level === 'Problem' || x.level === 'Error')
                ? 'destructive'
                : findings.some((x) => x.level === 'Warning')
                  ? 'warning'
                  : 'info'}
            >
              {findings.length}
            </Badge>{/if}
        </Button>
      {/each}
    </Layout>
    {#if current}{@render tier(current)}{/if}
  </Layout>
{/snippet}
{#snippet tier(d: ReportDifficulty)}
  <Layout kind="line">
    {#if d.stars != null}<Badge><Icon name="Star" />{d.stars.toFixed(2)}</Badge>{/if}<Note>
      Interpreted as
    </Note>
    <Select
      label="Interpreted as"
      compact
      disabled={!result.run || busy}
      options={tierChoices}
      bind:value={
        () => (d.tier === d.inferred ? '0' : String(d.tier)), (v) => override(d.file, Number(v))
      }
    />
  </Layout>
{/snippet}
{#snippet evidence(i: Row)}
  {#if i.evidence.length}
    <Table.Root aria-label="Timing evidence">
      <Table.Header>
        <Table.Row>
          {#each ['Point', 'BPM / SV', 'Volume & samples'] as h (h)}<Table.Head scope="col">
              {h}
            </Table.Head>{/each}
        </Table.Row>
      </Table.Header>
      <Table.Body>
        {#each i.evidence as fields (fields[0])}<Table.Row>
            {#each fields as text, n (n)}<Table.Cell wrap={n === 2}>{text}</Table.Cell>{/each}
          </Table.Row>{/each}
      </Table.Body>
    </Table.Root>
  {:else}
    <Layout kind="tight">
      <strong>{rule(i.check)?.category ?? 'Review'}</strong><Note>
        {i.file ?? current?.file ?? 'Entire set · shared resources'}
      </Note>
      {#if i.check === 'CheckConcurrent'}<Note>
          Compare the end of the earlier object with the start of the next one.
        </Note>{/if}
    </Layout>
  {/if}
{/snippet}
{#snippet details(i: Row)}
  <Layout kind="stack">
    <Layout kind="row">
      {@render severity(i)}<strong>{group}</strong>
      {#if i.time !== null}<Button
          size="auto"
          variant="link"
          title="Jump in editor · Ctrl or Cmd click to copy time"
          onclick={(e) => at(e, i)}
        >
          {stamp(i.time)}<Icon name="ExternalLink" />
        </Button>{/if}
    </Layout>
    <p>{i.message}</p>
    <Layout kind="row">
      <Button size="auto" variant="link" onclick={() => inspect(i.check)}>
        <Icon name="BookOpen" />Checks & criteria<Icon name="ArrowUpRight" />
      </Button>
    </Layout>
  </Layout>
{/snippet}
{#snippet actions(i: Row)}
  <Layout kind="stack">
    <Layout kind="row">
      {#if i.time !== null}
        <Button
          disabled={!result.run || busy || i.time < 0 || i.time >= 36000000}
          onclick={() => jump(i.id)}
        >
          <Icon name="ExternalLink" />Jump in editor
        </Button>
        <Button variant="outline" onclick={() => copy(stamp(i.time))}>
          <Icon name="Copy" />Copy time
        </Button>
      {/if}
      <Button size="sm" variant="ghost" onclick={() => copyRows([i])}>Copy finding</Button>
    </Layout>
    {#if i.time !== null}
      <Note>
        {result.run
          ? 'Open ' +
            (current?.name ?? 'the matching difficulty') +
            ' in the osu!' +
            result.selection.client +
            ' editor first. The system osu! handler receives the timestamp.'
          : 'Example only. Copy time is available without opening osu!.'}
      </Note>
    {/if}
  </Layout>
{/snippet}
{#snippet inspectRow(wide: boolean)}
  {#if selected}
    {@const i = selected}
    <Panel compact={wide} title={label(i.check)}>
      {#snippet action()}
        {#if !wide}<Button
            variant="ghost"
            size="icon-sm"
            aria-label="Close details"
            onclick={() => (showInspector = false)}
          >
            <Icon name="X" />
          </Button>
        {:else if focus.view === 'Matrix'}{@render steps()}{#if current}{@render tier(
              current,
            )}{/if}{/if}
      {/snippet}
      <Layout kind={wide ? 'details' : 'stack'}>
        {@render details(i)}{@render evidence(i)}{@render actions(i)}
      </Layout>
    </Panel>
  {:else if focus.view === 'Matrix' && focus.check}
    <Panel title={label(focus.check)}>
      <Note>{group} · {reason(focus.check, focus.scope) ?? 'No findings from this check.'}</Note>
      <Layout kind="row">
        <Button variant="outline" onclick={() => inspect(focus.check)}>Checks & criteria</Button>
      </Layout>
    </Panel>
  {/if}
{/snippet}
{#snippet occurrence(i: Row, withLevel = false)}
  <Layout kind="row">
    {#if i.time !== null}<Button
        size="auto"
        variant="link"
        aria-label={'Time ' + stamp(i.time)}
        onclick={(e) => at(e, i)}
      >
        {stamp(i.time)}
      </Button>{/if}
    {#if withLevel}{@render severity(i)}{/if}
    <Button
      variant="inline"
      size="auto"
      aria-pressed={i.id === selected?.id}
      onclick={() => select(i)}
    >
      {i.message}<Icon name="ChevronRight" />
    </Button>
  </Layout>
{/snippet}
{#snippet copyAll(items: Row[], text: string)}
  <Button size="sm" variant="outline" disabled={!items.length} onclick={() => copyRows(items)}>
    <Icon name="Copy" />{text} ({items.length})
  </Button>
{/snippet}

{@render titleRow()}
{#if focus.view !== 'Matrix'}{@render diffSelect()}{/if}
{#if message}<Note live>{message}</Note>{/if}
{#if focus.view === 'Findings'}
  <Layout kind={showInspector && selected ? 'inspector' : 'stack'}>
    <Panel
      title={group + ' · ' + scopeRows.length + (scopeRows.length === 1 ? ' finding' : ' findings')}
    >
      {#snippet action()}{@render steps()}{@render copyAll(scopeRows, 'Copy findings')}{/snippet}
      {#if groups.length}
        {@render totals(scopeRows)}
        <Layout kind="tight">
          {#each groups.slice(0, limit) as [id, items] (id)}
            <Layout kind={items.some((x) => x.id === selected?.id) ? 'selected' : 'item'}>
              <Layout kind="between">
                <Button
                  variant="inline"
                  size="auto"
                  aria-expanded={!closed.includes(id)}
                  onclick={() =>
                    (closed = closed.includes(id)
                      ? closed.filter((x) => x !== id)
                      : [...closed, id])}
                >
                  <Icon name={closed.includes(id) ? 'ChevronRight' : 'ChevronDown'} />{byCategory
                    ? id
                    : label(id)}
                  {@render severity(items[0]!)}
                </Button>
                {@render copyAll(items, 'Copy all')}
              </Layout>
              {#if !closed.includes(id)}{#each items.slice(0, limit) as i (i.id)}{@render occurrence(
                    i,
                    byCategory || items[0]?.level !== i.level,
                  )}{/each}{/if}
            </Layout>
          {/each}
        </Layout>
        {#if groups.length > limit || groups.some((g) => g[1].length > limit)}<Button
            variant="outline"
            onclick={() => (limit += 30)}
          >
            Show more findings
          </Button>{/if}
        <Layout kind="between">
          <Note>
            {scopeRows.length} of {rows.filter((i) => (i.map ?? -1) === focus.scope).length} in {group}
          </Note><Button
            variant="ghost"
            size="sm"
            onclick={() => {
              byCategory = !byCategory;
              closed = [];
            }}
          >
            Group by {byCategory ? 'check' : 'category'}
          </Button>
        </Layout>
      {:else}
        <StateView
          title={focus.level || focus.search ? 'No matching findings' : 'No findings reported'}
          description="Review skipped checks and manual criteria before submission."
        />
      {/if}
    </Panel>
    {#if showInspector}{@render inspectRow(false)}{/if}
  </Layout>
{:else if focus.view === 'Timeline'}
  <Panel compact title={group + ' · Timing review'}>
    {#snippet action()}{@render steps()}{/snippet}
    {#if timed.length}
      <EventTimeline
        items={timed.map((i) => ({
          id: i.id,
          time: i.time!,
          urgent: i.level === 'Problem' || i.level === 'Error',
          label:
            (
              {
                CheckBeforeLine: 'Slider',
                CheckConcurrentLines: 'Conflict',
                CheckKiaiUnsnap: 'Kiai',
              } as Record<string, string>
            )[i.check] ?? label(i.check),
        }))}
        current={selected?.id ?? -1}
        duration={current?.duration ?? 0}
        select={(id) => select(rows[id])}
      />
    {:else}<Note>No timed findings for this selection.</Note>{/if}
  </Panel>
  {@render inspectRow(true)}
  <Panel compact title="In time order">
    {#snippet action()}
      <Layout kind="row">
        <Button
          variant={!focus.untimed ? 'secondary' : 'ghost'}
          aria-pressed={!focus.untimed}
          onclick={() => {
            focus.untimed = false;
            select(timed[0]);
          }}
        >
          Timed findings ({timed.length})
        </Button>
        <Button
          variant={focus.untimed ? 'secondary' : 'ghost'}
          aria-pressed={focus.untimed}
          onclick={() => {
            focus.untimed = true;
            select(untimed[0]);
          }}
        >
          Without a time ({untimed.length})
        </Button>
        {@render copyAll(bucket, 'Copy all')}
      </Layout>
    {/snippet}
    <Layout kind="tight">
      {#each bucket.slice(Math.max(0, cursor - 12), Math.max(0, cursor - 12) + 30) as i (i.id)}
        {@render occurrence(i, true)}
      {:else}<Note>No findings in this list.</Note>{/each}
    </Layout>
  </Panel>
{:else}
  <Panel compact title="Across difficulties" icon="Table2">
    {#snippet action()}
      <Select
        label="Checks to show"
        compact
        options={[
          { value: 'attention', label: 'Needs attention' },
          { value: 'open', label: 'Open findings' },
          { value: 'all', label: 'All checks' },
          { value: 'unavailable', label: 'Skipped or partial' },
        ]}
        bind:value={
          () => matrixFilter,
          (v) => {
            matrixFilter = v;
            requestedPage = 0;
          }
        }
      />
      {@render copyAll(filtered, 'Copy report')}
    {/snippet}
    <Layout kind="between">
      <Note>
        Compare the entire mapset. Scroll across to see more difficulties.
      </Note>{@render totals(filtered)}
    </Layout>
    <Table.Root aria-label="Difficulty matrix">
      <Table.Header>
        <Table.Row>
          <Table.Head scope="col" pinned>Check</Table.Head>
          {#each columns as col (col)}{@const d = r.maps[col]}<Table.Head
              scope="col"
              title={d?.file}
            >
              {d?.name ?? 'General'}{#if d}<Note>{mode(d)}</Note>{/if}
            </Table.Head>{/each}
        </Table.Row>
      </Table.Header>
      <Table.Body>
        {#each matrix.slice(matrixPage * 16, matrixPage * 16 + 16) as check (check.id)}
          <Table.Row>
            <Table.Head pinned scope="row">
              <Button variant="row" size="auto" onclick={() => inspect(check.id)}>
                {label(check.id)}
              </Button>
            </Table.Head>
            {#each columns as col (col)}
              {@const items = cells.get(cellKey(check.id, col === -1 ? null : col)) ?? []}
              {@const status = reason(check.id, col)}
              {@const top = items[0]}
              <Table.Cell>
                {#if status === undefined && !top}<span aria-label="Not applicable">—</span>
                {:else}
                  <Button
                    size="sm"
                    variant={focus.check === check.id && focus.scope === col
                      ? 'secondary'
                      : 'ghost'}
                    aria-pressed={focus.check === check.id && focus.scope === col}
                    title={status ?? top?.message ?? 'No findings'}
                    aria-label={label(check.id) +
                      ' · ' +
                      (r.maps[col]?.file ?? 'General') +
                      ' · ' +
                      (top
                        ? items.length +
                          (items.length === 1 ? ' finding · ' : ' findings · ') +
                          levelLabel(top.level) +
                          (status ? ' · partial' : '')
                        : (status ?? '0 findings'))}
                    onclick={() => scrollToCell(check.id, col, items)}
                  >
                    {#if top}<Badge
                        variant={top.level === 'Problem' || top.level === 'Error'
                          ? 'destructive'
                          : top.level === 'Warning'
                            ? 'warning'
                            : 'info'}
                      >
                        {items.length}
                        {items.some((i) => i.level !== top.level)
                          ? 'findings'
                          : levelLabel(top.level) +
                            (items.length > 1 && top.level !== 'Minor' ? 's' : '')}
                      </Badge>{/if}
                    {#if status === 'Hidden by filters'}Hidden{:else if status}<Icon
                        name="CircleDashed"
                      />{top || status.startsWith('Partial')
                        ? 'Partial'
                        : 'Skipped'}{:else if !top}<Icon name="Check" />0{/if}
                  </Button>
                {/if}
              </Table.Cell>
            {/each}
          </Table.Row>
        {/each}
      </Table.Body>
    </Table.Root>
    <Layout kind="between">
      <Note>0 found · — not applicable · Hidden by filters · Review skipped or partial checks</Note>
      <Layout kind="row">
        <Button
          size="sm"
          variant="ghost"
          disabled={!matrixPage}
          onclick={() => (requestedPage = matrixPage - 1)}
        >
          Previous
        </Button>
        <Note>
          {matrix.length} checks · Page {matrixPage + 1} of {Math.max(
            1,
            Math.ceil(matrix.length / 16),
          )}
        </Note>
        <Button
          size="sm"
          variant="ghost"
          disabled={(matrixPage + 1) * 16 >= matrix.length}
          onclick={() => (requestedPage = matrixPage + 1)}
        >
          Next
        </Button>
      </Layout>
    </Layout>
  </Panel>
  {@render inspectRow(true)}
{/if}
<Modal
  bind:open={confirm}
  title="Copy findings"
  description={'Copy ' + bulk.length + ' findings to the clipboard?'}
>
  <Layout kind="inset">
    <Layout kind="between">
      <Note>Copy {bulk.length} findings to the clipboard?</Note>
      <Layout kind="actions">
        <Button variant="outline" onclick={() => (confirm = false)}>Cancel</Button>
        <Button onclick={() => copyRows(bulk, true)}>Copy all</Button>
      </Layout>
    </Layout>
  </Layout>
</Modal>
