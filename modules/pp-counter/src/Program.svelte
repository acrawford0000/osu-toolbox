<script lang="ts">
  import { tick, untrack, onMount } from 'svelte';
  import {
    AppShell,
    Badge,
    Button,
    Checkbox,
    Dialog,
    Icon,
    InputLights,
    LabelValue,
    Layout,
    MediaRow,
    Note,
    PageHeader,
    Panel,
    RailGroup,
    RailItem,
    Select,
    StateView,
  } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import Community from './Community.svelte';
  import { Library } from './library.svelte';
  import Gallery from './Gallery.svelte';
  import { counters as initial, thumbnail } from './counters';
  import { follow, recipes, register } from './counter.js';
  import type { Host, Snapshot, Output, Action, Operation, Link, Report } from './host';

  let {
    host,
    editCounter,
    catalogChanged,
    visible = true,
    backToToolbox,
  }: {
    host: Host;
    catalogChanged?: () => void;
    editCounter?: (id: string, favorite: boolean) => void;
    visible?: boolean;
    backToToolbox?: string;
  } = $props();
  let counters = $state.raw([...initial]);
  let presets = $state.raw(recipes.filter((item) => item.style === 'jkps'));
  let catalogStatus = $state('');
  onMount(() => {
    if (!host.native) return;
    let disposed = false;
    async function discover() {
      for (const action of ['local', 'update'] as const) {
        try {
          const next = await host.catalog(action);
          if (disposed) return;
          register(next.items);
          counters = [...initial];
          presets = recipes.filter((item) => item.style === 'jkps');
          catalogStatus = next.status;
          catalogChanged?.();
        } catch {
          catalogStatus = 'Using bundled designs. Library check unavailable.';
        }
      }
    }
    void discover();
    return () => {
      disposed = true;
    };
  });
  async function openCustom() {
    try {
      await host.catalog('open');
    } catch {
      error = 'Could not open the custom counters folder.';
    }
  }
  type Page = 'overlays' | 'tosu' | 'jkps' | 'settings';
  const libraries = untrack(() => ({
    tosu: new Library(host, 'tosu'),
    stream: new Library(host, 'stream'),
  }));
  let source = $state('starters');
  let discovering = $state(false);
  const managing = $derived(libraries.tosu.busy || libraries.stream.busy);
  let collection = $derived(
    source === 'tosu' ? libraries.tosu : source === 'stream' ? libraries.stream : undefined,
  );
  const sources = $derived([
    { value: 'starters', label: 'Toolbox · ' + counters.length },
    { value: 'tosu', label: 'tosu · ' + libraries.tosu.items.length },
    { value: 'stream', label: 'StreamCompanion · ' + libraries.stream.items.length },
  ]);
  $effect(() => {
    if (!visible || page !== 'overlays' || !collection) return;
    const current = collection;
    untrack(() => {
      current.syncStars();
      if (current.chosen || current.provider === 'tosu') void current.manage('refresh');
    });
  });
  const storage = 'osu-toolbox.pp-counter.starters.v1';
  function load(): string[] {
    try {
      const data: unknown = JSON.parse(localStorage.getItem(storage) ?? '[]');
      if (Array.isArray(data))
        return data.filter(
          (id): id is string => typeof id === 'string' && /^[a-z][a-z0-9-]{0,35}$/.test(id),
        );
    } catch {
      /* An invalid catalog never starts a window or a companion. */
    }
    return [];
  }
  let page = $state<Page>('overlays');
  let installed = $state<string[]>(untrack(() => (host.native ? [] : load())));
  let output = $state.raw<Output | null>(null);
  let active = $derived(counters.find((c) => c.id === output?.id));
  let shot = $derived(active ? thumbnail(active) : undefined);
  let report = $state.raw<Snapshot>();
  let ready = $derived(report?.dashboard.ready ?? false);
  let running = $derived(!!(ready || report?.tosu.external || report?.tosu.owned));
  let version = $state('');
  let checking = $state(false);
  let busy = $state(false);
  let notice = $state('');
  let error = $state('');
  let offline = $state('');
  let client = $state('');
  let fresh = $state(false);
  let selection = $state('0');
  let themes = $derived([
    { name: 'Installation folder', color: '#1e1e1e', text: '#ffffff' },
    ...(report?.themes ?? []),
  ]);
  const preset = $derived(presets.find((item) => item.id === selection));
  let theme = $derived(preset ?? themes[Number(selection)] ?? themes[0]!);
  let moving = $state(false);
  let pageTop = 0;
  let query = $state(''),
    statusFilter = $state(''),
    layout = $state(''),
    selected = $state('orbit');
  let request = 0,
    operation = 0,
    release = 0;

  function explain(reason: unknown) {
    return typeof reason === 'string'
      ? reason
      : reason instanceof Error
        ? reason.message
        : 'Could not complete that action. Try again.';
  }
  function status(r: Report) {
    if (r.multiple) return 'Multiple instances';
    if (r.owned) return 'Started here';
    if (r.external) return 'Running externally';
    return r.installed ? 'Stopped' : 'Not found';
  }
  async function scan() {
    if (!host.native || busy) return;
    const serial = ++request;
    try {
      const next = await host.status();
      if (serial !== request) return;
      report = next;
      installed = next.installed;
      offline = '';
    } catch (reason) {
      if (serial === request) {
        offline = explain(reason);
        report = undefined;
      }
    }
  }
  async function reconcile() {
    const serial = operation;
    if (busy) return;
    try {
      const state = await host.output({ kind: 'status' });
      if (serial === operation && !busy) {
        output = state;
        if (!state) moving = false;
      }
    } catch (reason) {
      if (serial === operation) error = explain(reason);
    }
  }

  $effect(() => {
    if (!visible) return;
    untrack(() => {
      void scan();
      void reconcile();
    });
    const scanTimer = window.setInterval(scan, 10000);
    const outputTimer = window.setInterval(reconcile, 1200);
    return () => {
      request++;
      window.clearInterval(scanTimer);
      window.clearInterval(outputTimer);
    };
  });
  $effect(() => {
    if (!visible || !ready) return;
    const stop = follow((data) => {
      client = data?.client ?? '';
      fresh = data?.values?.pp != null;
    });
    return () => {
      stop();
      client = '';
      fresh = false;
    };
  });

  async function navigate(next: Page) {
    if (page === 'overlays') pageTop = window.scrollY;
    page = next;
    error = '';
    notice = '';
    moving = false;
    await tick();
    if (!visible) return;
    document.getElementById('main')?.focus({ preventScroll: true });
    window.scrollTo(0, next === 'overlays' ? pageTop : 0);
  }
  async function browse(provider: 'tosu' | 'stream') {
    discovering = false;
    source = provider;
    await navigate('overlays');
    document.querySelector<HTMLInputElement>('#main input[type="search"]')?.focus();
  }
  function install(id: string, add: boolean) {
    const counter = counters.find((c) => c.id === id);
    if (!counter || output?.id === id || busy) return;
    if (host.native) {
      if (add)
        void run(
          { kind: 'publish', id },
          counter.name + ' installed in tosu. Choose Show to open it in your browser.',
        );
      return;
    }
    const next = installed.filter((value) => value !== id);
    if (add) next.push(id);
    try {
      localStorage.setItem(storage, JSON.stringify(next));
      selected = id;
      if ((add && statusFilter === 'missing') || (!add && statusFilter === 'installed'))
        statusFilter = '';
      installed = next;
      void tick().then(() => {
        if (visible && page === 'overlays')
          document.getElementById('overlay-inspector')?.focus({ preventScroll: true });
      });
      error = '';
      notice =
        counter.name +
        (add
          ? ' installed in Toolbox. Choose Show to open the window.'
          : ' removed from Toolbox. Copies in tosu are unchanged.');
    } catch {
      error = 'Could not save the installed overlays. Allow local storage and try again.';
    }
  }
  async function open(link: Link) {
    error = '';
    try {
      await host.open(link);
    } catch (reason) {
      error = explain(reason);
    }
  }
  async function check() {
    if (checking) return;
    const current = ++release;
    error = '';
    checking = true;
    try {
      const latest = await host.latest();
      if (current === release) {
        version = latest;
        void scan();
      }
    } catch (reason) {
      if (current === release) error = explain(reason);
    } finally {
      if (current === release) checking = false;
    }
  }
  async function run(action: Action, message: string) {
    if (busy) return;
    busy = true;
    request++;
    operation++;
    error = '';
    notice = '';
    try {
      const result = await host.action(action);
      if (result !== null) {
        if (action.kind === 'theme' || action.kind === 'preset') selection = String(result);
        if (action.kind === 'publish') {
          selected = action.id;
          if (statusFilter === 'missing') statusFilter = '';
        }
        notice = message;
      }
    } catch (reason) {
      error = explain(reason);
    } finally {
      busy = false;
      await scan();
      if (
        action.kind === 'publish' &&
        installed.includes(action.id) &&
        visible &&
        page === 'overlays'
      ) {
        await tick();
        document.getElementById('tosu-show')?.focus({ preventScroll: true });
      }
    }
  }
  async function manage(action: Operation) {
    if (busy) return;
    if (action.kind === 'show' && !installed.includes(action.id)) return;
    busy = true;
    operation++;
    request++;
    notice = '';
    error = '';
    try {
      output = await host.output(action);
      if (action.kind === 'move') moving = !!output;
      if (action.kind === 'close' || action.kind === 'show' || !output) moving = false;
      if (action.kind === 'show')
        notice = host.native
          ? ''
          : 'Browser preview shows sample data. Open Toolbox desktop for live PP.';
    } catch (reason) {
      error = explain(reason);
    } finally {
      busy = false;
    }
  }
</script>

{#snippet rail()}
  <RailGroup label="Workspace">
    <RailItem icon="LayoutGrid" current={page === 'overlays'} onclick={() => navigate('overlays')}>
      Overlays
    </RailItem>
    <RailItem icon="Monitor" current={page === 'tosu'} onclick={() => navigate('tosu')}>
      tosu
    </RailItem>
    <RailItem icon="KeyRound" current={page === 'jkps'} onclick={() => navigate('jkps')}>
      JKPS
    </RailItem>
  </RailGroup>
{/snippet}
{#snippet refresh()}
  <Button size="sm" variant="outline" disabled={busy} onclick={() => scan()}>
    <Icon name="RefreshCw" />Refresh status
  </Button>
{/snippet}
{#snippet links()}
  <Dialog
    trigger="Discover more"
    bind:open={discovering}
    icon="LayoutGrid"
    variant="link"
    title="Discover overlays"
    description="Browse and star layouts here. Use desktop Toolbox to download them into your companion."
  >
    <Layout kind="stack">
      <Button disabled={managing} onclick={() => browse('tosu')}>Browse tosu overlays</Button>
      <Button disabled={managing} onclick={() => browse('stream')}>
        Browse StreamCompanion overlays
      </Button>
      {#if host.native}
        <Button variant="outline" onclick={openCustom}>
          <Icon name="FolderOpen" />Open custom folder
        </Button>
        <Note>{catalogStatus} Add designs under tosu or jkps, then restart Toolbox.</Note>
      {/if}
      <Note>Visit the providers for their latest additions and creator terms.</Note>
      <Button variant="outline" onclick={() => open('tosuGallery')}>
        tosu gallery<Icon name="ExternalLink" />
      </Button>
      <Button variant="outline" onclick={() => open('streamGallery')}>
        StreamCompanion gallery<Icon name="ExternalLink" />
      </Button>
      <Note>Choose Toolbox under Source to show a counter or add it to Skin Studio.</Note>
    </Layout>
  </Dialog>
{/snippet}
{#snippet service()}
  <Layout kind="review">
    <Layout kind="row">
      <strong>
        Desktop overlay service · tosu{report?.dashboard.version
          ? ' ' + report.dashboard.version
          : ''}
      </strong>
      {#if !host.native}
        <Badge variant="secondary">Browser preview</Badge><Note>
          Desktop Toolbox connects to live play.
        </Note>
      {:else if report}
        <Badge variant={running ? 'success' : 'secondary'}>
          {ready && !report.tosu.owned && !report.tosu.external
            ? 'Dashboard ready'
            : status(report.tosu)}
        </Badge>
        <LabelValue tone="muted" size="small">127.0.0.1:24050</LabelValue>
        {#if client}<strong>osu!{client}</strong>{/if}
        <LabelValue size="small" tone={fresh ? 'positive' : 'muted'}>
          {report.dashboard.conflict
            ? 'Port in use'
            : fresh
              ? 'Receiving data'
              : client
                ? 'Waiting for play'
                : ready
                  ? 'Waiting for osu!'
                  : running
                    ? 'Dashboard unavailable'
                    : 'No feed'}
        </LabelValue>
      {:else}<Note>{offline ? 'Status unavailable' : 'Checking local companion…'}</Note>{/if}
    </Layout>
    <Layout kind="row">
      {#if host.native}
        {#if checking}
          <Button
            size="sm"
            variant="secondary"
            onclick={() => {
              release++;
              checking = false;
            }}
          >
            Cancel check
          </Button>
        {:else}
          <Button size="sm" variant="secondary" onclick={check}>
            <Icon name="RefreshCw" />Check releases
          </Button>
        {/if}
        {#if ready}<Button size="sm" variant="outline" onclick={() => open('dashboard')}>
            Open dashboard<Icon name="ExternalLink" />
          </Button>
        {:else if page === 'overlays'}<Button
            size="sm"
            variant="outline"
            onclick={() => navigate('tosu')}
          >
            Set up tosu
          </Button>{:else}{@render refresh()}{/if}
      {:else}<Button size="sm" variant="outline" onclick={() => open('releases')}>
          Get tosu<Icon name="ExternalLink" />
        </Button>{/if}
    </Layout>
  </Layout>
  {#if report?.dashboard.offered || version || checking}
    <Layout kind="between">
      <Note live>
        {checking
          ? 'Checking GitHub releases…'
          : version
            ? 'Latest stable release · ' + version
            : ''}
        {report?.dashboard.offered
          ? ' Dashboard offers ' +
            report.dashboard.offered +
            '. Open it to review and apply the update.'
          : version && !report?.dashboard.version
            ? ' Installed version not reported. Compare in tosu before updating.'
            : ''}
      </Note>
      <Button size="sm" variant="link" onclick={() => open('releases')}>
        Release notes and downloads<Icon name="ExternalLink" />
      </Button>
    </Layout>
  {/if}
{/snippet}
{#snippet activeWindow()}
  {#if active}
    <MediaRow
      compact
      src={shot}
      heading={active.name}
      tag="Visible"
      byline={host.native ? 'Desktop overlay · Right-click to pin or unpin' : 'Sample window'}
    >
      {#snippet actions()}
        <Layout kind="row">
          {#if host.native}<Checkbox
              label="Always on top"
              disabled={busy}
              bind:checked={
                () => output?.pinned ?? false, (value) => void manage({ kind: 'pin', value })
              }
            />{/if}
          <Button
            variant="outline"
            size="sm"
            disabled={busy}
            onclick={() => manage({ kind: 'move' })}
          >
            <Icon name="MousePointer2" />Move
          </Button>
          <Button
            variant="outline"
            size="sm"
            disabled={busy}
            onclick={() => manage({ kind: 'reset' })}
          >
            <Icon name="RotateCcw" />Reset position
          </Button>
          <Button
            variant="outline"
            size="sm"
            disabled={busy}
            onclick={() => manage({ kind: 'close' })}
          >
            <Icon name="X" />Close
          </Button>
        </Layout>
      {/snippet}
    </MediaRow>
    {#if moving}
      <Layout kind="row">
        <Note>Drag the overlay or use its arrow keys.</Note>
        {#each [['Left', -1, 0], ['Right', 1, 0], ['Up', 0, -1], ['Down', 0, 1]] as direction (direction[0])}
          <Button
            size="sm"
            variant="secondary"
            onclick={() =>
              manage({ kind: 'step', x: Number(direction[1]), y: Number(direction[2]) })}
          >
            {direction[0]}
          </Button>
        {/each}
        <Button size="sm" onclick={() => (moving = false)}>Done moving</Button>
      </Layout>
    {/if}
  {/if}
{/snippet}

{#if visible}
  <AppShell
    name="PP Counter"
    {rail}
    {backToToolbox}
    settings={{ current: page === 'settings', onclick: () => navigate('settings') }}
  >
    {#if page === 'settings'}
      <PageHeader title="Settings" /><GlobalSettings />
    {:else}
      <PageHeader
        title={page === 'overlays' ? 'Overlays' : page === 'jkps' ? 'JKPS' : 'tosu'}
        actions={page === 'overlays' ? links : undefined}
      />
      {#if page !== 'jkps'}{@render service()}{/if}
      {#if error || offline}
        <Layout kind="review">
          <Note live>{error || offline}</Note><Layout kind="row">
            {#if host.native}{@render refresh()}{/if}
            {#if error}<Button size="sm" variant="ghost" onclick={() => (error = '')}>
                Dismiss
              </Button>{/if}
          </Layout>
        </Layout>
      {:else if notice || busy}<Note live>{busy ? 'Working…' : notice}</Note>{/if}
      {#if page === 'overlays'}
        {@render activeWindow()}
        <Layout kind="between">
          <Layout kind="row">
            <LabelValue tone="muted" size="small">Source</LabelValue>
            <Select
              label="Source"
              options={sources}
              bind:value={source}
              disabled={managing}
              compact
            />
          </Layout>
          <Note>
            {collection
              ? 'Community overlays run in the companion.'
              : 'Toolbox overlays also work as Skin Studio groups.'}
          </Note>
        </Layout>
        {#if collection}
          {#key collection.provider}<Community library={collection} folderChanged={scan} />{/key}
        {:else}
          <Gallery
            {counters}
            {editCounter}
            bind:query
            bind:status={statusFilter}
            bind:layout
            bind:selected
            active={active?.id ?? null}
            {installed}
            {busy}
            native={host.native}
            {install}
            show={(id) => manage({ kind: 'show', id })}
            openTosu={(id) =>
              run({ kind: 'show', id }, 'Opened in your browser. Start playing for live PP.')}
          />
        {/if}
      {:else if page === 'tosu'}
        <Panel title="Local companion" icon="Monitor">
          {#if host.native}
            <Note>
              Toolbox looks for tosu in common installation folders and checks the local dashboard.
              If your copy is elsewhere, locate the executable. Only start a copy you trust.
            </Note>
            {#if report?.dashboard.conflict}
              <Note live>
                Another service may be using port 24050. Check the port in tosu before retrying.
              </Note>
            {:else if report?.tosu.multiple}
              <Note>
                More than one tosu process is running. The overlay follows the dashboard on port
                24050. Close duplicates in tosu before starting another session.
              </Note>
            {:else if running && !ready}
              <Note>
                Allow time for startup. Check that the server in tosu uses port 24050. Custom ports
                are unsupported here.
              </Note>
            {:else if ready && !client}
              <Note>
                Start osu!stable or osu!lazer. If the feed stays blank, check that tosu allows the
                exact Toolbox host {location.hostname} in its allowed IPs. Leave other restrictions in
                place.
              </Note>
            {/if}
            <Layout kind="row">
              <Button
                variant="outline"
                disabled={busy}
                onclick={() => run({ kind: 'locate', program: 'tosu' }, 'Saved the tosu location.')}
              >
                <Icon name="FolderOpen" />Locate tosu
              </Button>
              {#if !running}<Button
                  disabled={busy || !report?.tosu.installed || report.dashboard.conflict}
                  onclick={() =>
                    run(
                      { kind: 'launch', program: 'tosu', theme: 0 },
                      'Launch requested. Waiting for the tosu dashboard.',
                    )}
                >
                  <Icon name="Play" />Start tosu
                </Button>{/if}
              {#if ready}{@render refresh()}{/if}
            </Layout>
            <Note>
              {report?.customStatic
                ? 'Using your custom static folder.'
                : 'Counters install in the static folder beside tosu.'}
            </Note>
            <Layout kind="row">
              <Button
                variant="link"
                size="sm"
                disabled={busy}
                onclick={() => run({ kind: 'staticFolder' }, 'Saved the custom static folder.')}
              >
                {report?.customStatic ? 'Change static folder' : 'Static folder somewhere else?'}
              </Button>
              {#if report?.customStatic}
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={busy}
                  onclick={() => run({ kind: 'defaultStatic' }, 'Using static beside tosu.')}
                >
                  Use default folder
                </Button>
              {/if}
            </Layout>
          {:else}<Note>
              Use the desktop app to locate or start tosu. You can still preview and install Toolbox
              designs here.
            </Note>{/if}
        </Panel>
        <Panel title="Installation and updates" icon="Download">
          <Note>
            Download the archive for your operating system and extract it into a dedicated folder
            outside osu!. Keep your configuration and static folder backed up.
          </Note>
          <Note>
            tosu manages its own updates and may apply them at startup. Check releases shows the
            latest version from GitHub. Review the update in the tosu dashboard or download it from
            GitHub. Refresh status after restarting tosu.
          </Note>
          <Layout kind="row">
            <Button variant="outline" onclick={() => open('releases')}>
              Get or update tosu<Icon name="ExternalLink" />
            </Button>{@render links()}
          </Layout>
        </Panel>
      {:else}
        <Panel title="Keys per second" icon="KeyRound">
          <Layout kind="row">
            <Badge variant={report?.jkps.owned ? 'success' : 'secondary'}>
              {!host.native ? 'Desktop only' : report ? status(report.jkps) : 'Checking…'}
            </Badge>
            {#if report?.activeTheme != null}
              <LabelValue>
                Running theme · {themes[report.activeTheme]?.name ?? 'Unknown'}
              </LabelValue>
            {:else if report?.jkps.external}<Note>
                Close this external instance in JKPS itself.
              </Note>{/if}
          </Layout>
          <Note>
            JKPS monitors key presses when launched. Previewing a theme here uses sample keys only.
            JKPS runs on Windows.
          </Note>
          <Layout kind="row">
            {#if report?.windows}
              <Button
                variant="outline"
                disabled={busy}
                onclick={() => run({ kind: 'locate', program: 'jkps' }, 'Saved the JKPS location.')}
              >
                Locate JKPS
              </Button>
              {#if report.jkps.owned}
                <Button disabled={busy} onclick={() => run({ kind: 'closeJkps' }, 'JKPS closed.')}>
                  <Icon name="X" />Close JKPS
                </Button>
              {:else}
                <Button
                  disabled={busy || !!preset || report.jkps.external || !report.jkps.installed}
                  onclick={() =>
                    run(
                      { kind: 'launch', program: 'jkps', theme: Number(selection) },
                      'JKPS launch requested.',
                    )}
                >
                  <Icon name="Play" />Launch JKPS
                </Button>
              {/if}
              {@render refresh()}
            {/if}
            <Button variant="link" onclick={() => open('jkps')}>
              Get JKPS<Icon name="ExternalLink" />
            </Button>
          </Layout>
        </Panel>
        <Panel title="Theme preview" icon="Palette">
          <Layout kind="duo">
            <Layout kind="stack">
              <Select
                label="Theme for next launch"
                options={[
                  ...themes.map((t, i) => ({ value: String(i), label: t.name })),
                  ...presets.map((t) => ({ value: t.id, label: t.name + ' · Color preset' })),
                ]}
                bind:value={selection}
              />
              <Layout kind="row">
                {#if preset && report?.windows}
                  <Button
                    disabled={busy}
                    onclick={() =>
                      run({ kind: 'preset', id: selection }, 'Saved and selected for next launch.')}
                  >
                    Save and select preset
                  </Button>
                {/if}
                {#if report?.windows}
                  <Button
                    variant="outline"
                    disabled={busy}
                    onclick={() =>
                      run({ kind: 'theme' }, 'Preview loaded. The running theme is unchanged.')}
                  >
                    Add local theme
                  </Button>
                {/if}
                <Button variant="link" onclick={() => open('themes')}>
                  Find themes<Icon name="ExternalLink" />
                </Button>
              </Layout>
            </Layout>
            <Layout kind="compact">
              <strong>{theme.name} · Sample</strong>
              <InputLights
                items={['Z', 'X', 'C', 'V'].map((label, i) => ({
                  label,
                  active: i !== 1,
                  color: theme.color,
                }))}
              />
              <Note>Button {theme.color} · Text {theme.text} · 8 keys/s</Note>
            </Layout>
          </Layout>
          <Note>
            Color presets save a new JKPS.cfg with button and text colors. Other settings use JKPS
            defaults. Choose JKPS.cfg in a trusted theme folder to sample its colors. The
            installation folder uses an illustrative default. Fonts, textures and individual key
            overrides may differ. JKPS saves settings in the selected working folder.
          </Note>
          {#if report?.jkps.owned && String(report.activeTheme) !== selection}<Note live>
              Close JKPS, then launch it again to use this theme.
            </Note>{/if}
        </Panel>
      {/if}
    {/if}
  </AppShell>
{/if}
