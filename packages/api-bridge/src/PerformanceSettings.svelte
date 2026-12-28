<script lang="ts">
  import {
    Button,
    Checkbox,
    Icon,
    Layout,
    MediaControl,
    Note,
    Panel,
    Select,
    LabelValue,
    compactMetrics,
    detailedMetrics,
    diagnostics as d,
    metrics,
    mib,
  } from '@osu-toolbox/ui';

  const config = $derived(d.settings);
  let customize = $state(false);
  let copied = $state('');
  let index = $state(0);
  const point = $derived(d.report[index]);
  let metric = $state('assets');
  const trends = $derived(
    [
      {
        value: 'assets',
        label: 'Canvas and skin estimates',
        unit: 'MiB',
        values: d.report.map((p) =>
          p.views.length
            ? p.views.reduce((sum, v) => {
                const sizes = v.view.sizes;
                return sum + (sizes ? sizes.canvasBytes + sizes.imageBytes + sizes.soundBytes : 0);
              }, 0) / 1048576
            : null,
        ),
      },
      {
        value: 'commit',
        label: 'App private commit',
        unit: 'MiB',
        values: d.report.map((p) => (p.host?.groupBytes ? p.host.groupBytes / 1048576 : null)),
      },
      {
        value: 'host',
        label: 'Host resident memory',
        unit: 'MiB',
        values: d.report.map((p) => (p.host ? p.host.hostBytes / 1048576 : null)),
      },
      {
        value: 'cpu',
        label: 'Host CPU',
        unit: '%',
        values: d.report.map((p) => p.host?.hostCpu ?? null),
      },
      {
        value: 'frame',
        label: 'Longest frame gap',
        unit: 'ms',
        values: d.report.map((p) => {
          const gaps = p.views.flatMap((v) => (v.view.frameMs ? [v.view.frameMs.max] : []));
          return gaps.length ? Math.max(...gaps) : null;
        }),
      },
      {
        value: 'draw',
        label: 'Slowest draw',
        unit: 'ms',
        values: d.report.map((p) => {
          const draws = p.views.flatMap((v) => (v.view.drawMs ? [v.view.drawMs.max] : []));
          return draws.length ? Math.max(...draws) : null;
        }),
      },
    ].filter((line) => line.values.some((n) => n != null)),
  );
  const trend = $derived(trends.find((line) => line.value === metric) ?? trends[0]);
  const clocks = (values: number[], unit: string) =>
    values.map((n) => ({ value: String(n), label: n + ' ' + unit }));
  const peak = $derived.by(() => {
    const views = d.report.flatMap((row) => row.views);
    return {
      draw: Math.max(0, ...views.map((s) => s.view.drawMs?.max ?? 0)),
      frame: Math.max(0, ...views.map((s) => s.view.frameMs?.max ?? 0)),
      host: Math.max(0, ...d.report.map((s) => s.host?.hostBytes ?? 0)),
      commit: Math.max(0, ...d.report.map((s) => s.host?.groupBytes ?? 0)),
      operations: views.flatMap((s) => s.view.operations).sort((a, b) => b.ms - a.ms),
    };
  });
  async function copy() {
    try {
      await navigator.clipboard.writeText(
        JSON.stringify(
          { schema: 1, units: 'ms, bytes, percent of one core', samples: d.report },
          null,
          2,
        ),
      );
      copied = 'Profile copied as JSON.';
    } catch {
      copied = 'Clipboard unavailable. Check permission and try again.';
    }
  }
</script>

<Panel compact title="Performance" icon="ChartLine">
  <Layout kind="between">
    <Checkbox
      label="Show performance overlay"
      description="In the app and each linked preview. The overlay ignores clicks."
      bind:checked={() => config.enabled, (enabled) => d.change({ enabled })}
    />
    <Button variant="outline" aria-expanded={customize} onclick={() => (customize = !customize)}>
      <Icon name="Settings2" />Customize overlay<Icon
        name={customize ? 'ChevronUp' : 'ChevronDown'}
      />
    </Button>
  </Layout>
  {#if customize}
    <Layout kind="compact">
      <Layout kind="between">
        <strong>Visible metrics</strong>
        <Layout kind="row">
          <Button size="sm" variant="outline" onclick={() => d.change({ metrics: compactMetrics })}>
            Compact
          </Button>
          <Button
            size="sm"
            variant="outline"
            onclick={() => d.change({ metrics: detailedMetrics })}
          >
            Detailed
          </Button>
        </Layout>
      </Layout>
      <Layout kind="duo">
        {#each detailedMetrics as key (key)}
          <Checkbox
            label={metrics[key]}
            disabled={config.metrics.includes(key) && config.metrics.length === 1}
            bind:checked={
              () => config.metrics.includes(key),
              (v) =>
                d.change({
                  metrics: v ? [...config.metrics, key] : config.metrics.filter((m) => m !== key),
                })
            }
          />
        {/each}
      </Layout>
      <Layout kind="options">
        <Select
          label="Corner"
          options={[
            { value: 'br', label: 'Bottom right' },
            { value: 'bl', label: 'Bottom left' },
            { value: 'tr', label: 'Top right' },
            { value: 'tl', label: 'Top left' },
          ]}
          bind:value={() => config.corner, (corner) => d.change({ corner })}
        />
        <Select
          label="Text size"
          options={clocks([11, 13, 16, 20], 'px')}
          bind:value={() => String(config.size), (v) => d.change({ size: Number(v) })}
        />
        <Select
          label="Refresh every"
          options={clocks([500, 1000, 2000], 'ms')}
          bind:value={() => String(config.interval), (v) => d.change({ interval: Number(v) })}
        />
      </Layout>
      <Layout kind="row">
        <Checkbox
          label="Automatic high contrast"
          bind:checked={() => !config.color, (v) => d.change({ color: v ? null : '#ffffff' })}
        />
        {#if config.color}
          <MediaControl
            compactColor
            commitColor
            label="Overlay text"
            bind:value={() => config.color!, (v) => d.change({ color: String(v) })}
          />
        {/if}
      </Layout>
      <Note>
        FPS measures browser frame callbacks. A still scene can have zero draws. Draw time measures
        app work on replay, Studio and atlas canvases. It excludes GPU completion. 95% of samples
        finish within the p95 time.
      </Note>
      <Note>
        Each preview measures its own view. The main window also reports process readings every two
        seconds. Windows app commit estimates private memory committed to the host and its WebView2
        children. Host RAM measures resident memory. These numbers overlap.
      </Note>
    </Layout>
  {/if}
  {#if d.warning}<Note live>{d.warning}</Note>{/if}
  <Layout kind="between">
    <strong>Performance profiler</strong>
    <Layout kind="row">
      <Select
        label="Recording duration"
        compact
        disabled={!!d.remaining}
        options={clocks([10, 30, 60, 120], 'seconds')}
        bind:value={() => String(config.seconds), (v) => d.change({ seconds: Number(v) })}
      />
      {#if d.remaining}
        <Button onclick={() => d.stop()}>Stop recording · {d.remaining} s</Button>
      {:else}
        <Button
          variant="outline"
          onclick={() => {
            index = 0;
            copied = '';
            d.record();
          }}
        >
          Start recording
        </Button>
      {/if}
    </Layout>
  </Layout>
  <Note>
    Record here, then use any app or preview. Return here to inspect one-second samples. The latest
    capture stays in this session until cleared or replaced. No audio, images, names or paths are
    recorded.
  </Note>
  {#if point}
    <Layout kind="compact">
      <Layout kind="between">
        <strong>
          Last capture · {d.report.length}
          {d.report.length === 1 ? 'sample' : 'samples'}
        </strong>
        <Layout kind="row">
          <Button size="sm" variant="outline" onclick={copy}>
            <Icon name="Copy" />Copy profile
          </Button>
          <Button size="sm" variant="ghost" onclick={() => (d.report = [])}>Clear profile</Button>
        </Layout>
      </Layout>
      {#if copied}<Note live>{copied}</Note>{/if}
      <Layout kind="row">
        <LabelValue>Longest frame gap · {peak.frame || '—'} ms</LabelValue>
        <LabelValue>Slowest draw · {peak.draw || '—'} ms</LabelValue>
        {#if peak.host}<LabelValue>Peak host RAM · {mib(peak.host)}</LabelValue>{/if}
        {#if peak.commit}<LabelValue>Peak app commit ≈ {mib(peak.commit)}</LabelValue>{/if}
      </Layout>
      {#if peak.operations.length}
        <Note>
          Longest operations · {peak.operations
            .slice(0, 4)
            .map((o) => o.name + ' ' + o.ms + ' ms')
            .join(' · ')}
        </Note>
      {/if}
      {#if d.report.length > 1}
        {#if trend}
          {@const numbers = trend.values.filter((n): n is number => n !== null)}
          <Layout kind="between">
            <Select
              label="Profile metric"
              compact
              options={trends}
              bind:value={() => trend!.value, (v) => (metric = v)}
            />
            <LabelValue>
              Range · {Math.min(...numbers).toFixed(1)}–{Math.max(...numbers).toFixed(1)}
              {trend.unit}
            </LabelValue>
            <LabelValue tone="accent">
              Selected · {trend.values[index]?.toFixed(1) ?? '—'}
              {trend.unit}
            </LabelValue>
          </Layout>
        {/if}
        <MediaControl
          label="Profile sample"
          trend={trend?.values}
          min={1}
          max={d.report.length}
          step={1}
          unit="frame"
          bind:value={() => index + 1, (v) => (index = Number(v) - 1)}
        />
      {/if}
      <strong>At {(point.ms / 1000).toFixed(1)} s</strong>
      {#if point.host}
        <Note>
          Host RAM · {mib(point.host.hostBytes)} · Host CPU · {point.host.hostCpu == null
            ? 'Collecting'
            : point.host.hostCpu.toFixed(1) + '%'}
          {#if point.host.groupBytes}
            · App commit ≈ {mib(point.host.groupBytes)} with {point.host.runtimeProcesses} WebView2 processes{/if}
        </Note>
      {/if}
      {#each point.views as { label, view } (view)}
        <Layout kind="item">
          <Layout kind="row">
            <strong>{label}</strong>
            <LabelValue>{view.fps ?? '—'} FPS · rAF</LabelValue>
            <LabelValue>{view.draws} draws/s</LabelValue>
            {#if view.renderer}<LabelValue>Renderer · {view.renderer}</LabelValue>{/if}
            {#if view.frameMs}<LabelValue>Frame p95 · {view.frameMs.p95} ms</LabelValue>{/if}
            {#if view.drawMs}<LabelValue>Draw p95 · {view.drawMs.p95} ms</LabelValue>{/if}
          </Layout>
          {#if view.sizes}
            <Note>
              Canvas ≈ {mib(view.sizes.canvasBytes)} · Skin images ≈ {mib(view.sizes.imageBytes)} · Skin
              sounds ≈ {mib(view.sizes.soundBytes)}
              {#if view.sizes.width}
                · Largest canvas {view.sizes.width} × {view.sizes.height} px{/if}
            </Note>
          {/if}
          {#each view.operations as op (op)}<Note>{op.name} · {op.ms} ms</Note>{/each}
        </Layout>
      {:else}
        <Note>No visible window sample at this time.</Note>
      {/each}
      <Note>
        Canvas and skin estimates count attached canvas pixels and the last drawn skin’s decoded
        images and audio. They exclude caches, browser overhead and GPU copies.
      </Note>
    </Layout>
  {/if}
</Panel>
