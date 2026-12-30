<script lang="ts">
  import { onMount } from 'svelte';
  import { diagnostics as d, mib } from '../diagnostics.svelte';
  onMount(() => d.start());
  const config = $derived(d.settings);
  const sample = $derived(d.current);
  const sizes = $derived(sample?.sizes);
  const foreground = $derived(config.color ?? 'white');
  const background = $derived.by(() => {
    if (!config.color) return 'black';
    const [r = 0, g = 0, b = 0] = (config.color.slice(1).match(/../g) ?? []).map((hex) => {
      const channel = parseInt(hex, 16) / 255;
      return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.179 ? 'black' : 'white';
  });
  const rows = $derived.by(() => {
    const lines: string[] = [];
    const shown = config.metrics;
    if (shown.includes('fps')) lines.push((sample?.fps?.toFixed(0) ?? '…') + ' FPS · rAF');
    if (shown.includes('fps') && sample?.monitorHz)
      lines.push(
        sample.monitorHz.toFixed(2) +
          ' Hz · display' +
          (sample.pacedFps ? ' · ' + sample.pacedFps.toFixed(0) + ' FPS paced' : ''),
      );
    if (shown.includes('fps') && sample?.renderFps)
      lines.push(
        sample.renderFps.toFixed(0) +
          (sample.sampleWidth! > 1 ? ' FPS · grid complete' : ' FPS · render complete'),
      );
    if (shown.includes('pacing'))
      lines.push('Frame p95  ' + (sample?.frameMs ? sample.frameMs.p95 + ' ms' : '…'));
    if (shown.includes('draws'))
      lines.push(sample ? sample.draws.toFixed(0) + ' draws/s' : '… draws/s');
    if (shown.includes('draws') && sample?.renderer) lines.push('Renderer · ' + sample.renderer);
    if (shown.includes('paint'))
      lines.push('Draw p95  ' + (sample?.drawMs ? sample.drawMs.p95 + ' ms' : 'idle'));
    if (shown.includes('pixels'))
      lines.push(sizes?.width ? sizes.width + ' × ' + sizes.height + ' px' : 'No canvas');
    if (shown.includes('surfaces') && sizes) {
      lines.push('Canvas ≈ ' + mib(sizes.canvasBytes));
      if (sizes.imageBytes || sizes.soundBytes)
        lines.push('Skin ≈ ' + mib(sizes.imageBytes + sizes.soundBytes));
    }
    if (!d.child) {
      if (shown.includes('host')) lines.push('Host RAM  ' + (d.host ? mib(d.host.hostBytes) : '—'));
      if (shown.includes('cpu'))
        lines.push(
          'Host CPU  ' + (d.host?.hostCpu != null ? d.host.hostCpu.toFixed(1) + '%' : '—'),
        );
      if (shown.includes('group'))
        lines.push('App commit ≈ ' + (d.host?.groupBytes ? mib(d.host.groupBytes) : '—'));
      if (shown.includes('windows')) lines.push('Previews  ' + d.previews);
    }
    if (d.remaining) lines.push('Recording · ' + d.remaining + ' s');
    return lines;
  });
</script>

{#if (config.enabled || d.remaining) && rows.length}
  <aside
    aria-label="Performance overlay"
    class="pointer-events-none fixed z-[100] grid max-w-[95vw] select-none rounded-lg px-2.5 py-1.5 font-mono leading-snug tabular-nums shadow-lg"
    style:color={foreground}
    style:background-color={background}
    style:font-size={config.size + 'px'}
    style:top={config.corner.startsWith('t') ? '0.5rem' : undefined}
    style:bottom={config.corner.startsWith('b') ? '0.5rem' : undefined}
    style:left={config.corner.endsWith('l') ? '0.5rem' : undefined}
    style:right={config.corner.endsWith('r') ? '0.5rem' : undefined}
  >
    {#each rows as row (row)}<span>{row}</span>{/each}
  </aside>
{/if}
