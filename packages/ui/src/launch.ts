// Only the bundled thumbnail is animated. Never capture the user's window.
export async function animateLaunch(
  id: string,
  returning: boolean,
  signal: AbortSignal,
  swap: () => Promise<void>,
) {
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)');
  if (returning) await swap();
  const source = document.querySelector<HTMLImageElement>('[data-app-preview]');
  if (!source || source.dataset.appPreview !== id || reduced.matches || !source.animate) {
    if (!returning) await swap();
    return;
  }
  const layer = new Image();
  layer.src = source.src;
  layer.alt = '';
  layer.setAttribute('aria-hidden', 'true');
  layer.dataset.launchMotion = returning ? 'return' : 'open';
  const rect = source.getBoundingClientRect();
  const full = { transform: 'none', borderRadius: '0', opacity: 1 };
  const small = {
    transform:
      'translate(' +
      rect.left +
      'px,' +
      rect.top +
      'px) scale(' +
      rect.width / innerWidth +
      ',' +
      rect.height / innerHeight +
      ')',
    borderRadius: '2rem',
    opacity: 1,
  };
  Object.assign(layer.style, {
    position: 'fixed',
    inset: '0',
    width: '100vw',
    height: '100dvh',
    maxWidth: 'none',
    pointerEvents: 'none',
    transformOrigin: 'top left',
    zIndex: '100',
    background: 'var(--background)',
  });
  let motion: Animation | undefined;
  const cancel = () => {
    motion?.cancel();
    layer.remove();
  };
  signal.addEventListener('abort', cancel, { once: true });
  reduced.addEventListener('change', cancel);
  try {
    if (signal.aborted) return;
    document.body.append(layer);
    motion = layer.animate(returning ? [full, small] : [small, full], {
      duration: returning ? 340 : 390,
      easing: 'cubic-bezier(.22,.76,.23,1)',
      fill: 'both',
    });
    await motion.finished;
    if (!returning && !signal.aborted) {
      await swap();
      if (signal.aborted) return;
      motion = layer.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 155, fill: 'forwards' });
      await motion.finished;
    }
  } catch {
    // A new route supersedes this one. Motion support must never gate navigation.
    if (!signal.aborted && !returning) await swap();
  } finally {
    signal.removeEventListener('abort', cancel);
    reduced.removeEventListener('change', cancel);
    cancel();
  }
}
