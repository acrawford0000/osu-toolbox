<script lang="ts">
  import { tick, untrack } from 'svelte';
  import {
    AppShell,
    PageHeader,
    RailGroup,
    RailItem,
    Layout,
    Panel,
    Note,
    Badge,
    Button,
    Icon,
    TextEditor,
    PreviewFrame,
    MediaControl,
    Select,
    Field,
    Dialog,
    Modal,
    screenHistory,
  } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import {
    clock,
    defaults,
    fade,
    parse,
    readProject,
    sourceLimit,
    subtitleCopy,
    SubtitleSelectionError,
    type Project,
    type Cue,
  } from './timing';
  import { archive, download, draw, sprite } from './render';

  let {
    visible = true,
    backToToolbox,
    saveStoryboard,
  }: {
    visible?: boolean;
    backToToolbox?: string;
    saveStoryboard?: (bytes: Uint8Array) => Promise<boolean>;
  } = $props();
  type SaveKind = 'project' | 'ZIP' | 'SRT';
  let saving = $state<SaveKind>();
  let subtitleButton = $state<HTMLButtonElement | null>(null);
  let exporting = $state(false);
  let firstCue = $state('1');
  let lastCue = $state('1');
  let shift = $state('0');
  let revision = 0;
  let settings = $state(false);
  const key = 'lyric-storyboard.draft.v1';
  let warning = $state('');
  let status = $state('');
  let loaded = false;
  let saved = '';
  let readId = 0;
  let editorTop = 0;
  let p = $state({ ...defaults });
  const oversized = $derived(
    p.source.length > sourceLimit || p.offset.length > 32 || p.tail.length > 32,
  );
  let editor = $state<ReturnType<typeof TextEditor>>();
  let source = $state<HTMLTextAreaElement>();
  let canvas = $state<HTMLCanvasElement>();
  let opener = $state<HTMLElement | null>(null);
  let pending = $state.raw<Project>();
  let confirming = $state(false);
  let reading = $state(false);
  let time = $state(0);
  let playing = $state(false);
  let job = $state.raw<AbortController>();
  let ready = $state.raw<Blob>();
  const active = $derived(visible && !settings);
  const data = $derived.by(() => {
    try {
      return { result: parse(p) };
    } catch (error) {
      return { error: (error as Error).message };
    }
  });
  const cues = $derived(data.result?.cues ?? []);
  const subtitles = $derived.by(() => {
    if (!exporting) return;
    try {
      return { copy: subtitleCopy(cues, Number(firstCue), Number(lastCue), shift) };
    } catch (error) {
      if (error instanceof SubtitleSelectionError) return { problem: error.message };
      return { error: (error as Error).message };
    }
  });
  const duration = $derived(data.result?.duration ?? 0);
  const current = $derived(cues.find((c) => time >= c.start && time < c.end));
  const choices = $derived(
    cues.map((c, i) => ({ value: String(i), label: clock(c.start) + ' · ' + c.text.slice(0, 55) })),
  );
  const cueOptions = $derived(
    choices.map(({ label }, i) => ({ value: String(i + 1), label: i + 1 + ' · ' + label })),
  );
  const art = $derived.by(() => {
    if (!current) return {};
    try {
      return { image: sprite(current, p) };
    } catch (error) {
      return { error: (error as Error).message };
    }
  });
  const pop = screenHistory({
    active: () => visible,
    read: () => ({ page: settings ? 'settings' : 'editor' }),
    restore: (entry) => (settings = entry.page === 'settings'),
  });
  async function navigate(value: boolean) {
    settings = value;
    await tick();
    if (visible) {
      document.getElementById('main')?.focus();
      window.scrollTo(0, 0);
    }
  }
  function seek(value: number) {
    playing = false;
    time = Math.min(duration, Math.max(0, value));
  }
  function jump(c?: Cue) {
    if (c) seek(c.start + fade(c, p));
  }
  function cancel() {
    job?.abort();
    job = undefined;
  }
  function restore() {
    loaded = true;
    try {
      const raw = localStorage.getItem(key);
      if (raw) {
        p = readProject(raw);
        status = 'Local draft restored.';
        jump(cues[0]);
      }
    } catch {
      warning = 'Local draft unavailable. Save a project copy before closing.';
    }
    saved = JSON.stringify(p);
  }
  $effect(() => {
    if (active && !loaded) untrack(restore);
    if (!active)
      untrack(() => {
        readId++;
        if (reading || (job && !saving)) status = 'Operation cancelled.';
        reading = false;
        playing = false;
        cancel();
        confirming = false;
        exporting = false;
      });
  });
  $effect(() => {
    revision++;
    if (oversized) {
      saved = '';
      untrack(() => {
        cancel();
        ready = undefined;
        playing = false;
        status = '';
        warning = 'Draft too large to save. Shorten the text or timing values.';
      });
      return;
    }
    const raw = JSON.stringify(p);
    if (!loaded || raw === saved) return;
    saved = raw;
    untrack(() => {
      cancel();
      ready = undefined;
      playing = false;
      status = '';
      if (time > duration || time <= (cues[0]?.start ?? 0)) jump(cues[0]);
      try {
        readProject(raw);
        localStorage.setItem(key, raw);
        warning = '';
      } catch {
        warning = 'Draft could not be saved locally. Save a project copy or shorten your input.';
      }
    });
  });
  $effect(() => {
    if (canvas && active) draw(canvas, art.image, current, time, p);
  });
  $effect(() => {
    if (!active || !playing || !duration) return;
    const start = performance.now() - untrack(() => time);
    let id = requestAnimationFrame(frame);
    function frame(now: number) {
      time = Math.min(duration, Math.max(0, Math.round(now - start)));
      if (time >= duration) playing = false;
      else id = requestAnimationFrame(frame);
    }
    return () => cancelAnimationFrame(id);
  });
  $effect(() => {
    const editorNode = source;
    if (!editorNode) return;
    editorNode.scrollTop = editorTop;
    return () => {
      editorTop = editorNode.scrollTop;
    };
  });
  async function apply(next: Project) {
    confirming = false;
    pending = undefined;
    p = next;
    seek(0);
    jump(cues[0]);
    await tick();
    status = next.source ? 'Opened locally.' : 'Draft cleared.';
    source?.focus();
    if (source) source.scrollTop = 0;
  }
  async function open(file: File) {
    if (reading || job) return;
    playing = false;
    const request = ++readId;
    reading = true;
    status = 'Reading file…';
    try {
      const project = /\.json$/i.test(file.name);
      if (!/\.(json|srt|lrc|txt)$/i.test(file.name))
        throw Error('Choose an LRC, SRT, TXT or project JSON file.');
      if (file.size > (project ? 1048576 : sourceLimit))
        throw Error('Use a text file up to 128 KiB or project up to 1 MiB.');
      const bytes = await file.arrayBuffer();
      if (request !== readId) return;
      let text;
      try {
        text = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
      } catch {
        throw Error('Choose a UTF-8 file.');
      }
      const next = project ? readProject(text) : { ...defaults, source: text };
      if (!project) parse(next);
      if (!active) return;
      status = '';
      if (
        Object.keys(defaults).some((k) => p[k as keyof Project] !== defaults[k as keyof Project])
      ) {
        pending = next;
        confirming = true;
      } else await apply(next);
    } catch (error) {
      if (request === readId)
        status =
          'File not opened. ' + (error as Error).message + ' Paste the text to correct it here.';
    } finally {
      if (request === readId) reading = false;
    }
  }
  async function saveAs(kind: SaveKind, file: Blob) {
    if (!saveStoryboard || saving) return;
    const before = revision;
    playing = false;
    saving = kind;
    status = 'Choose a new ' + kind + ' filename outside osu! folders.';
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      if (before !== revision || !active) {
        if (before === revision) status = 'Save cancelled.';
        return;
      }
      const ok = await saveStoryboard(bytes);
      if (before === revision) {
        status = ok
          ? kind === 'project'
            ? 'Project saved. Reopen the JSON with Open file.'
            : kind === 'SRT'
              ? 'SRT saved.'
              : 'Storyboard ZIP saved.'
          : 'Save cancelled.';
        if (ok && kind === 'SRT') exporting = false;
      }
    } catch (error) {
      if (before === revision)
        status =
          error === 'File already exists. Choose a new name.'
            ? error
            : 'Save failed. Choose a new .' +
              (kind === 'project' ? 'json' : kind.toLowerCase()) +
              ' filename in a writable folder outside osu! and Toolbox, then try again.';
    } finally {
      saving = undefined;
    }
  }
  function exportSubtitles() {
    if (!subtitles?.copy || saving || reading || job) return;
    const { text, packet } = subtitles.copy;
    if (saveStoryboard) return saveAs('SRT', new Blob([packet]));
    try {
      download(
        new Blob([text], { type: 'application/x-subrip;charset=utf-8' }),
        'lyric-storyboard.srt',
      );
      status = 'SRT download requested. Check Downloads or try again.';
      exporting = false;
    } catch {
      status = 'Cannot download the SRT. Check download permissions and try again.';
    }
  }
  function save() {
    if (saving || job || reading || oversized) return;
    try {
      const raw = JSON.stringify(p);
      readProject(raw);
      const file = new Blob([raw], { type: 'application/json' });
      if (saveStoryboard) return saveAs('project', file);
      download(file, 'lyric-storyboard.json');
      status = 'Project download requested. Reopen the JSON with Open file.';
    } catch {
      status = 'Cannot save this project. Check the input size and download permissions.';
    }
  }
  async function output() {
    if (!data.result || job || saving || reading) return;
    playing = false;
    const controller = new AbortController();
    job = controller;
    try {
      const file =
        ready ??
        (await archive(
          cues,
          { ...p },
          controller.signal,
          (n) => (status = 'Rendering cue ' + n + ' of ' + cues.length + '…'),
          !!saveStoryboard,
        ));
      if (controller.signal.aborted) return;
      ready = file;
      if (saveStoryboard) {
        job = undefined;
        await saveAs('ZIP', file);
        return;
      }
      download(file, 'lyric-storyboard.zip');
      status = 'ZIP download requested. Check Downloads or try again.';
    } catch (error) {
      if (!controller.signal.aborted) status = 'Export failed. ' + (error as Error).message;
    } finally {
      if (job === controller) job = undefined;
    }
  }
</script>

<svelte:window onpopstate={pop} />
{#snippet rail()}
  <RailGroup label="Workspace">
    <RailItem icon="TextCursorInput" current={!settings} onclick={() => navigate(false)}>
      Storyboard
    </RailItem>
  </RailGroup>
{/snippet}
{#if visible}
  <AppShell
    name="Lyric Storyboard"
    {rail}
    {backToToolbox}
    settings={{ current: settings, onclick: () => navigate(true) }}
  >
    {#if settings}
      <PageHeader title="Settings" /><GlobalSettings />
    {:else}
      <PageHeader title="Lyrics to Storyboard Generator">
        {#snippet actions()}
          <Layout kind="row">
            <Button
              variant="outline"
              bind:ref={opener}
              disabled={reading || !!job || !!saving}
              onclick={() => editor?.openFile()}
            >
              Open file
            </Button>
            <Button
              variant="outline"
              onclick={save}
              disabled={!p.source || oversized || reading || !!job}
              aria-disabled={!!saving}
            >
              {saving === 'project' ? 'Saving project…' : 'Save project'}
            </Button>
            <Button
              variant="outline"
              bind:ref={subtitleButton}
              disabled={!data.result || reading || !!job || !!saving}
              onclick={() => {
                playing = false;
                firstCue = '1';
                lastCue = String(cues.length);
                shift = '0';
                status = '';
                exporting = true;
              }}
            >
              Export SRT…
            </Button>
            <Button
              disabled={!data.result || !!art.error || reading}
              aria-disabled={!!saving}
              variant={job ? 'secondary' : 'default'}
              onclick={() => {
                if (job) {
                  cancel();
                  status = 'Export cancelled.';
                } else void output();
              }}
            >
              {#if saving === 'ZIP'}Saving ZIP…{:else if job}Cancel export{:else}<Icon
                  name="Download"
                />{saveStoryboard ? 'Save ZIP' : 'Download ZIP'}{/if}
            </Button>
          </Layout>
        {/snippet}
      </PageHeader>
      {#if !exporting && (status || warning)}<Note live>{status} {warning}</Note>{/if}
      <Layout kind="duo">
        <Panel compact title="Timed text" icon="TextCursorInput">
          {#snippet action()}
            <Layout kind="row">
              {#if data.result}<Badge variant="secondary">
                  {data.result.format} · {cues.length}
                  {cues.length === 1 ? 'cue' : 'cues'}
                </Badge>{/if}
              <Dialog
                trigger="Clear"
                variant="ghost"
                disabled={!p.source || !!saving}
                title="Clear this draft?"
                description="This removes the local text and resets all settings. Save a project first to keep a copy."
                confirm="Clear draft"
                destructive
                onconfirm={() => void apply({ ...defaults })}
              />
            </Layout>
          {/snippet}
          <TextEditor
            bind:this={editor}
            bind:ref={source}
            file={{ accept: '.lrc,.srt,.txt,.json', select: open }}
            disabled={!!saving}
            label="Paste LRC or SRT"
            bind:value={p.source}
          />
          <Note live>
            {!p.source
              ? 'Open a project JSON or enter your own text using [mm:ss.xx] before each line.'
              : (data.error ?? art.error ?? 'Timing valid. Positive offsets move text later.')}
          </Note>
          <Layout kind="small-grid">
            <Select
              label="Style"
              bind:value={p.style}
              options={[
                { label: 'Fade', value: 'fade' },
                { label: 'Bold fade', value: 'bold' },
                { label: 'Cut', value: 'cut' },
              ]}
            />
            <Select
              label="Position"
              bind:value={p.position}
              options={[
                { label: 'Bottom', value: 'bottom' },
                { label: 'Centre', value: 'center' },
                { label: 'Top', value: 'top' },
              ]}
            />
            <Field label="Offset (ms)" bind:value={p.offset} />
            <Field
              label="Last LRC cue (ms)"
              disabled={data.result?.format === 'SRT'}
              bind:value={p.tail}
            />
          </Layout>
          <Layout kind="between">
            <MediaControl
              label="Text colour"
              compactColor
              bind:value={() => p.color, (v) => (p.color = String(v))}
            />
            <Button
              size="sm"
              variant="ghost"
              onclick={() => (p = { ...defaults, source: p.source })}
            >
              Reset settings
            </Button>
          </Layout>
        </Panel>
        <Panel compact title="Silent preview" icon="CirclePlay">
          {#snippet action()}<Badge variant="outline">
              {current ? 'Cue ' + (cues.indexOf(current) + 1) + ' of ' + cues.length : '640 × 480'}
            </Badge>{/snippet}
          {#if data.result}
            <PreviewFrame label="Storyboard preview" ratio={4 / 3} bind:canvas />
            <MediaControl
              label={'Time of ' + clock(duration)}
              unit="time"
              max={duration}
              step={1}
              bind:value={() => time, (v) => seek(Number(v))}
            />
            <Layout kind="row">
              {@const previous = cues.filter((c) => c.start < (current?.start ?? time)).at(-1)}
              {@const next = cues.find((c) => c.start > time)}
              <Button variant="outline" disabled={!previous} onclick={() => jump(previous)}>
                <Icon name="SkipBack" />Previous
              </Button>
              <Button
                onclick={() => {
                  if (time >= duration) time = 0;
                  playing = !playing;
                }}
              >
                <Icon name={playing ? 'Pause' : 'Play'} />{playing ? 'Pause' : 'Play'}
              </Button>
              <Button variant="outline" disabled={!next} onclick={() => jump(next)}>
                Next<Icon name="SkipForward" />
              </Button>
            </Layout>
            <Select
              label="Jump to cue"
              options={[{ value: '', label: 'Between cues' }, ...choices]}
              bind:value={
                () => (current ? String(cues.indexOf(current)) : ''),
                (v) => {
                  if (v !== '') jump(cues[Number(v)]);
                }
              }
            />
            <Layout kind="item">
              <Note>
                {current
                  ? clock(current.start) + ' – ' + clock(current.end) + ' · ' + current.text
                  : 'No text at this time.'}
              </Note>
            </Layout>
          {:else}
            <Note>
              {p.source
                ? 'Correct the timing to enable preview and export.'
                : 'Add timed text to play, scrub and check each line.'}
            </Note>
          {/if}
          <Note>
            Save outside osu! folders. Extract the ZIP and keep sb/lyrics beside storyboard.osb.
            Rename it to Artist - Title (Creator).osb. Merge events into any existing storyboard and
            check for image name conflicts before copying.
          </Note>
          <Note>
            This app saves one local draft when storage is available. Save project {saveStoryboard
              ? 'saves'
              : 'downloads'} an editable copy.
          </Note>
        </Panel>
      </Layout>
      <Modal
        bind:open={
          () => exporting,
          (value) => {
            if (!saving) exporting = value;
          }
        }
        title="Export SRT"
        description="Save a corrected subtitle copy without changing the draft."
        returnFocus={() => subtitleButton}
      >
        <Layout kind="inset">
          <Note>
            Export all cues with the current timing. An extra shift applies only to the selected
            cues in this SRT. Positive values move them later.
          </Note>
          <Layout kind="filter-grid">
            <Select
              label="First cue"
              options={cueOptions}
              bind:value={firstCue}
              disabled={!!saving}
            />
            <Select
              label="Last cue"
              options={cueOptions}
              bind:value={lastCue}
              disabled={!!saving}
            />
            <Field
              label="Shift (ms)"
              bind:value={shift}
              disabled={!!saving}
              error={subtitles?.error}
            />
          </Layout>
          <Note live>
            {#if subtitles?.copy}
              Selected range {subtitles.copy.before} → {subtitles.copy.after}
            {:else if subtitles?.problem}
              {subtitles.problem}
            {/if}
          </Note>
          {#if exporting && status}<Note live>{status}</Note>{/if}
          <Layout kind="row">
            <Button variant="outline" disabled={!!saving} onclick={() => (exporting = false)}>
              Cancel
            </Button>
            <Button disabled={!subtitles?.copy} aria-disabled={!!saving} onclick={exportSubtitles}>
              {saving ? 'Saving SRT…' : saveStoryboard ? 'Save SRT' : 'Download SRT'}
            </Button>
          </Layout>
        </Layout>
      </Modal>
      <Modal
        bind:open={confirming}
        title="Replace current draft?"
        description="Opening the file replaces your text and settings."
        returnFocus={() => (pending ? opener : (source ?? null))}
      >
        <Layout kind="inset">
          <Note>
            Opening this file replaces your text and settings. Cancel to save a project copy first.
          </Note>
          <Layout kind="row">
            <Button variant="outline" onclick={() => (confirming = false)}>Cancel</Button>
            <Button onclick={() => pending && apply(pending)}>Replace draft</Button>
          </Layout>
        </Layout>
      </Modal>
    {/if}
  </AppShell>
{/if}
