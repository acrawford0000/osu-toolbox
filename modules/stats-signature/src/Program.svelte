<script lang="ts">
  import { on } from 'svelte/events';
  import { MediaQuery } from 'svelte/reactivity';
  import {
    AppShell,
    AudioPlayer,
    Button,
    Checkbox,
    Field,
    FilterPanel,
    Icon,
    LabelValue,
    Layout,
    MediaControl,
    Note,
    PageHeader,
    Panel,
    RangeField,
    Select,
    playback,
  } from '@osu-toolbox/ui';
  import {
    defaults,
    dimensions,
    formats,
    layouts,
    modes,
    playerError,
    presets,
    resize,
    sides,
    signature,
    sizeKey,
  } from './signature';
  import { sample } from './sample';

  let {
    visible,
    backToToolbox,
    openSvg,
  }: { visible: boolean; backToToolbox: string; openSvg: (url: string) => Promise<void> } =
    $props();
  const wide = new MediaQuery('min-width: 64rem');
  let showPlayer = $state(false);
  let lastControl = -1;

  // The host focuses main on route changes. Restore the last editor control
  // only if the user has not already moved focus elsewhere.
  function rememberFocus(editor: HTMLElement) {
    const controls = () => Array.from(editor.querySelectorAll<HTMLElement>('input,select,button'));
    const frame = requestAnimationFrame(() => {
      if (document.activeElement?.id === 'main')
        controls()[lastControl]?.focus({ preventScroll: true });
    });
    const stop = on(editor, 'focusin', (event) => {
      if (event.target instanceof HTMLElement) lastControl = controls().indexOf(event.target);
    });
    return () => {
      cancelAnimationFrame(frame);
      stop();
    };
  }

  let player = $state('');
  let input = $state<HTMLInputElement | null>(null);
  let mode = $state('std');
  let style = $state(defaults());
  let extra = $state(false);
  let markup = $state('Markdown');
  let linked = $state(true);
  let format = $derived(markup !== 'URL' && linked ? 'Linked ' + markup : markup);
  let submitted = $state(false);
  let generated = $state('');
  let opening = $state(false);
  let feedback = $state({ url: '', format: '', message: '' });
  let output = $state<HTMLElement>();
  let draft = $derived(signature(player, mode, style));
  let current = $derived(draft && generated === draft.url ? draft : undefined);
  let code = $derived(current?.outputs[format]);
  let error = $derived(submitted ? playerError(player) : '');
  let key = $derived(sizeKey(style.layout));
  let size = $derived(style.sizes[key]);
  let bounds = $derived(dimensions[key]);
  let example = $derived(sample(style, mode));
  let preset = $derived(presets.find((p) => Number(p.value) === style.hue)?.value ?? 'custom');
  let choices = $derived(
    mode === 'std' ? layouts : layouts.filter((l) => !l.value.includes('skills')),
  );
  let message = $derived(
    current && feedback.url === current.url && (!feedback.format || feedback.format === format)
      ? feedback.message
      : '',
  );

  function changeMode(value: string) {
    mode = value;
    if (mode !== 'std' && style.layout.includes('skills')) style.layout = 'full_stats';
  }

  function generate() {
    submitted = true;
    if (!draft) {
      input?.focus();
      return;
    }
    generated = draft.url;
    feedback = { url: generated, format: '', message: 'Links ready for ' + player.trim() + '.' };
    return generated;
  }

  async function open() {
    const url = generate();
    if (!url || opening) return;
    opening = true;
    try {
      await openSvg(url);
    } catch {
      feedback = {
        url,
        format: '',
        message: 'Could not open the browser. Retry Open SVG or copy the URL.',
      };
    } finally {
      opening = false;
    }
  }

  function selectCode() {
    if (!output) return;
    const range = document.createRange();
    range.selectNodeContents(output);
    const selection = window.getSelection();
    selection?.removeAllRanges();
    selection?.addRange(range);
  }

  async function copy() {
    if (!code) return;
    const source = { url: generated, format };
    try {
      await navigator.clipboard.writeText(code);
      feedback = { ...source, message: source.format + ' copied.' };
    } catch {
      if (current?.url === source.url && format === source.format) selectCode();
      feedback = { ...source, message: 'Clipboard unavailable. Copy the selected text manually.' };
    }
  }
</script>

{#if visible}
  <AppShell name="Stats Signature">
    {#snippet actions()}
      <Button href={backToToolbox} variant="outline" size="sm">
        <Icon name="ArrowLeft" />Back to Toolbox
      </Button>
      <Button
        href="#api"
        variant="ghost"
        size="icon-sm"
        title="Global Settings"
        aria-label="Global Settings"
      >
        <Icon name="Settings" />
      </Button>
      {#if playback.library && !playback.track && !playback.floating}
        <Button
          variant="ghost"
          size="icon-sm"
          title="Music player"
          aria-label="Music player"
          aria-expanded={showPlayer}
          onclick={() => (showPlayer = !showPlayer)}
        >
          <Icon name="Music" />
        </Button>
      {/if}
    {/snippet}
    {#if playback.track || playback.floating || showPlayer}
      <AudioPlayer horizontal={wide.current && !playback.floating} />
    {/if}
    <div {@attach rememberFocus}>
      <Layout>
        <PageHeader title="Stats Signature">
          {#snippet actions()}
            <Note live>
              {error
                ? 'Check the player name.'
                : (!feedback.format && message) ||
                  (current
                    ? 'Links ready.'
                    : generated
                      ? 'Settings changed. Generate links again.'
                      : 'Create a shareable osu! profile card.')}
            </Note>
          {/snippet}
        </PageHeader>
        <form
          onsubmit={(event) => {
            event.preventDefault();
            generate();
          }}
        >
          <Layout kind="frame">
            <Layout kind="heading">
              <Layout kind={wide.current ? 'atlas-controls' : 'filter-grid'}>
                <Field
                  label="Username or UID"
                  placeholder="Enter a player"
                  bind:value={player}
                  bind:ref={input}
                  {error}
                />
                <Select label="Mode" options={modes} bind:value={() => mode, changeMode} />
                <Select label="Layout" options={choices} bind:value={style.layout} />
                <Layout kind="row">
                  <Button type="submit">Generate links</Button>
                  <Button variant="outline" onclick={open} disabled={opening}>
                    Open SVG <Icon name="ExternalLink" />
                  </Button>
                </Layout>
              </Layout>
              <Note>
                Generate and copy offline. Opening the SVG or viewing an embed sends the player and
                settings to osu-sig.s23.moe.
              </Note>
            </Layout>
          </Layout>
        </form>

        <Layout kind="inspector">
          <Panel title="Layout example" icon="Eye" compact>
            {#snippet action()}
              <LabelValue size="small" tone="muted">
                Sample stats · {size.width} × {size.height} px
              </LabelValue>
            {/snippet}
            <Layout kind="center">
              <img
                src={example}
                width={bounds.width}
                height={bounds.height}
                alt={`Fictional KiriLoop profile, ${layouts.find((l) => l.value === style.layout)?.label} layout, sample stats`}
              />
            </Layout>
          </Panel>
          <Panel title="Signature settings" icon="SlidersHorizontal" compact>
            <Layout>
              <Layout kind="small-grid">
                <Select
                  label="Language"
                  options={[
                    { value: 'en', label: 'English' },
                    { value: 'cn', label: '中文' },
                  ]}
                  bind:value={style.language}
                />
                <Select
                  label="Hue preset"
                  options={preset === 'custom'
                    ? [...presets, { value: 'custom', label: 'Custom' }]
                    : presets}
                  bind:value={
                    () => preset,
                    (value) => {
                      if (value !== 'custom') style.hue = Number(value);
                    }
                  }
                />
                <RangeField
                  label="Width (px)"
                  min={Math.min(size.width, 20)}
                  max={Math.max(9999, size.width)}
                  step="1"
                  value={size.width}
                  change={(value) => resize(style, 'width', value ?? bounds.width)}
                />
                <RangeField
                  label="Height (px)"
                  min={Math.min(bounds.min, size.height)}
                  max={Math.max(bounds.max, size.height)}
                  step="1"
                  value={size.height}
                  change={(value) => resize(style, 'height', value ?? bounds.height)}
                />
              </Layout>
              <MediaControl
                label="Hue (°)"
                unit="frame"
                max={360}
                step={1}
                bind:value={style.hue}
              />
              <Layout kind="row">
                <Checkbox label="Animation" bind:checked={style.animation} />
                <Checkbox label="Blur" bind:checked={style.blur} />
                <Checkbox label="Round avatar" bind:checked={style.round} />
              </Layout>
              {#if style.blur}
                <RangeField
                  label="Blur strength (px)"
                  max={100}
                  step="1"
                  value={style.strength}
                  change={(value) => (style.strength = value ?? 6)}
                />
              {/if}
              {#if style.layout === 'skills'}
                <Select
                  label="Skills ranking"
                  options={[
                    { value: 'global', label: 'Global' },
                    { value: 'country', label: 'Country' },
                    { value: 'cycle', label: 'Cycle global and country' },
                  ]}
                  bind:value={style.rank}
                />
              {/if}
              <FilterPanel bind:open={extra} label="More options" expandedLabel="Fewer options">
                {#snippet toolbar(toggle)}{@render toggle()}{/snippet}
                <Layout>
                  {#if style.layout === 'full_skills'}
                    <Checkbox label="Cycle skills and stats" bind:checked={style.cycle} />
                    <Checkbox label="Show chart numbers" bind:checked={style.figures} />
                    <Checkbox label="Show skill tags" bind:checked={style.tags} />
                  {/if}
                  {#if style.layout.includes('skills')}
                    <Checkbox label="Replace Reaction with Memory" bind:checked={style.memory} />
                  {/if}
                  <Checkbox label="Mirror cover" bind:checked={style.mirror} />
                  <Layout kind="small-grid">
                    {#each sides as side (side)}
                      <RangeField
                        label={side + ' margin (px)'}
                        max={999}
                        step="1"
                        value={style.margins[side]}
                        change={(value) => (style.margins[side] = value ?? 0)}
                      />
                    {/each}
                  </Layout>
                  <Note>
                    The example uses fictional data. Animation, cycling and margins apply to the
                    hosted SVG.
                  </Note>
                  <Button variant="secondary" onclick={() => (style = defaults())}>
                    <Icon name="RotateCcw" />Reset signature settings
                  </Button>
                </Layout>
              </FilterPanel>
            </Layout>
          </Panel>
        </Layout>

        <Layout kind="frame">
          <Layout kind="heading">
            <Layout kind={wide.current ? 'pair' : 'stack'}>
              <Layout kind={wide.current ? 'line' : 'stack'}>
                <div>
                  <Layout kind="row">
                    <strong>Embed</strong>
                    <Select label="Output format" compact options={formats} bind:value={markup} />
                    {#if markup !== 'URL'}<Checkbox
                        label="Link to profile"
                        bind:checked={linked}
                      />{/if}
                  </Layout>
                </div>
                {#if code}
                  <Layout kind="item">
                    <LabelValue size="small"><code bind:this={output}>{code}</code></LabelValue>
                  </Layout>
                {:else}
                  <Note>
                    {generated
                      ? 'Generate again to use your edits.'
                      : 'Generate links to get the URL or embed code.'}
                  </Note>
                {/if}
              </Layout>
              <Button variant="outline" onclick={copy} disabled={!code}>
                <Icon name="Copy" />Copy
              </Button>
            </Layout>
            {#if feedback.format && message}<Note live>{message}</Note>{/if}
          </Layout>
        </Layout>
      </Layout>
    </div>
  </AppShell>
{/if}
