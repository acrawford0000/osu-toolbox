// Only the raster budget changes. PreviewFrame owns CSS size and pointer coordinates.
export function observeSurface(elements: HTMLCanvasElement[], quality: number, redraw: () => void) {
  let initial = true;
  const resize = () => {
    const scale = Math.min(2, window.devicePixelRatio || 1) * quality;
    let changed = false;
    for (const canvas of elements) {
      const width = Math.max(1, Math.round(canvas.clientWidth * scale));
      const height = Math.max(1, Math.round(canvas.clientHeight * scale));
      if (canvas.width === width && canvas.height === height) continue;
      canvas.width = width;
      canvas.height = height;
      changed = true;
    }
    if (initial || changed) redraw();
    initial = false;
  };
  const observer = new ResizeObserver(resize);
  for (const canvas of elements) observer.observe(canvas);
  // Moving between screens can change the pixel ratio without changing CSS dimensions.
  let monitor: MediaQueryList;
  function watch() {
    monitor = window.matchMedia('(resolution: ' + window.devicePixelRatio + 'dppx)');
    monitor.addEventListener('change', watch, { once: true });
    if (!initial) resize();
  }
  watch();
  return () => {
    monitor.removeEventListener('change', watch);
    observer.disconnect();
  };
}
