<script lang="ts">
  import { PreviewFrame } from '@osu-toolbox/ui';
  import { stamp } from './time';

  let {
    current,
    preview,
    version,
    start,
    selected,
    select,
  }: {
    current: number[];
    preview?: number[];
    version: number;
    start: number;
    selected: number;
    select: (index: number) => void;
  } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let width = $state(900);
  const height = 136;
  const left = $derived(width < 440 ? 84 : 134);
  const right = $derived(width < 440 ? width - 20 : width - 44);
  const first = $derived(Math.min(...current, ...(preview ?? [])));
  const last = $derived(Math.max(...current, ...(preview ?? [])));
  const currentLane = $derived({ label: 'Current', times: current, y: preview ? 30 : 60 });
  const proposedLane = $derived(preview && { label: 'Preview', times: preview, y: 85 });
  const lanes = $derived(proposedLane ? [currentLane, proposedLane] : [currentLane]);

  function position(time: number) {
    return first === last
      ? (left + right) / 2
      : left + ((time - first) / (last - first)) * (right - left);
  }

  function inspect(x: number, y: number) {
    // Keyboard activation of PreviewFrame sends a click without pointer coordinates.
    if (x <= 0 && y <= 0) {
      select(start + ((selected - start + 1) % current.length));
      return;
    }
    const lane = lanes.find((row) => Math.abs(row.y - y * height) <= 20);
    if (!lane) return;
    let distance = 18;
    let nearest = -1;
    lane.times.forEach((time, index) => {
      const delta = Math.abs(position(time) - x * width);
      if (delta < distance) {
        nearest = index;
        distance = delta;
      }
    });
    if (nearest >= 0) select(start + nearest);
  }

  function draw(surface: HTMLCanvasElement) {
    const ctx = surface.getContext('2d');
    if (!ctx) return;
    const scale = window.devicePixelRatio;
    surface.width = Math.round(width * scale);
    surface.height = Math.round(height * scale);
    ctx.scale(scale, scale);
    const style = getComputedStyle(surface);
    const color = (name: string) => style.getPropertyValue('--' + name);
    ctx.fillStyle = color('chart-background');
    ctx.fillRect(0, 0, width, height);
    ctx.textBaseline = 'middle';
    ctx.textAlign = 'center';
    ctx.lineWidth = 1.5;
    if (proposedLane) {
      ctx.strokeStyle = color('chart-axis');
      ctx.setLineDash([3, 4]);
      current.forEach((time, i) => {
        const proposed = proposedLane.times[i];
        if (proposed === undefined) return;
        ctx.beginPath();
        ctx.moveTo(position(time), currentLane.y);
        ctx.lineTo(position(proposed), proposedLane.y);
        ctx.stroke();
      });
      ctx.setLineDash([]);
    }

    for (const { label, times, y } of lanes) {
      const shifted = label === 'Preview';
      ctx.fillStyle = color(shifted ? 'primary' : 'foreground');
      ctx.font = '600 13px ' + style.fontFamily;
      ctx.fillText(
        label + (shifted || width < 440 ? '' : ' (v' + version + ')'),
        (left - 28) / 2,
        y,
        left - 28,
      );
      ctx.strokeStyle = color('chart-axis');
      ctx.beginPath();
      ctx.moveTo(left - 18, y);
      ctx.lineTo(right + 18, y);
      ctx.stroke();

      // Dense or simultaneous hits share a position. Draw the inspected marker on top.
      const ordered = times.map((time, index) => ({ x: position(time), id: start + index }));
      ordered.sort((a, b) => Number(a.id === selected) - Number(b.id === selected));
      for (const { x, id } of ordered) {
        const radius = width < 440 ? 11 : 15;
        ctx.fillStyle = color(shifted ? 'primary' : 'chart-background');
        ctx.strokeStyle = color(shifted ? 'primary' : 'chart-axis');
        ctx.beginPath();
        ctx.arc(x, y, radius, 0, Math.PI * 2);
        ctx.fill();
        ctx.stroke();
        if (id === selected) {
          ctx.strokeStyle = color('primary');
          ctx.lineWidth = 2;
          ctx.beginPath();
          ctx.arc(x, y, radius + 5, 0, Math.PI * 2);
          ctx.stroke();
          ctx.lineWidth = 1.5;
        }
        ctx.fillStyle = color(shifted ? 'primary-foreground' : 'foreground');
        if (id < 1000 || id === selected) ctx.fillText(String(id + 1), x, y, radius * 1.65);
      }
    }

    ctx.font = '13px ' + style.fontFamily;
    ctx.fillStyle = color('chart-axis');
    let edge = 0;
    for (const time of [...current].sort((a, b) => a - b)) {
      const label = stamp(time);
      const half = ctx.measureText(label).width / 2;
      const x = Math.min(width - half - 4, position(time));
      if (x - half < edge) continue;
      ctx.fillText(label, x, 121);
      edge = x + half + 12;
    }
  }

  $effect(() => {
    const surface = canvas;
    if (!surface) return;
    const resize = new ResizeObserver(([entry]) => {
      if (entry?.contentRect.width) width = entry.contentRect.width;
    });
    resize.observe(surface);
    const theme = new MutationObserver(() => draw(surface));
    theme.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
    return () => {
      resize.disconnect();
      theme.disconnect();
    };
  });

  $effect(() => {
    if (canvas) draw(canvas);
  });
</script>

<PreviewFrame
  label={`Start times in milliseconds for hit objects ${start + 1}–${start + current.length}. Use the hit objects table for exact times and selection.`}
  ratio={width / height}
  bind:canvas
  hit={inspect}
/>
