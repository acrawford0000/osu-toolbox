import type { ScanReport } from '@osu-toolbox/module-score-explorer/desktop';

// Coalesce focus and visibility events, including a return while a check is
// still running. The native profile owns the cross-process writer lease.
export function watchScores(update: (maintenance: boolean) => Promise<ScanReport>) {
  let disposed = false;
  let checking = false;
  let pending = false;
  let wake: ReturnType<typeof setTimeout> | undefined;
  let inventory: ReturnType<typeof setTimeout> | undefined;
  let lastInventory = -Infinity;

  async function check(maintenance: boolean) {
    if (disposed) return;
    if (checking) {
      if (!maintenance) pending = true;
      return;
    }
    checking = true;
    try {
      const result = await update(maintenance);
      if (disposed || !result || result.cancelled) return;
      if (!result.skipped || result.errors.length) {
        window.dispatchEvent(new Event('toolbox-scores-updated'));
      }
      if (maintenance) lastInventory = performance.now();
      else if (performance.now() - lastInventory >= 300_000) {
        clearTimeout(inventory);
        inventory = setTimeout(() => void check(true), 15_000);
      }
    } catch {
      // A peer may own the job or a history choice may still be pending.
      // Retry on the next return. Folder failures are saved by the importer.
    } finally {
      checking = false;
      if (pending && !disposed) {
        pending = false;
        resume();
      }
    }
  }

  function resume() {
    if (document.hidden) return;
    clearTimeout(wake);
    wake = setTimeout(() => void check(false), 700);
  }

  window.addEventListener('toolbox-check-scores', resume);
  window.addEventListener('focus', resume);
  document.addEventListener('visibilitychange', resume);
  resume();
  return () => {
    disposed = true;
    clearTimeout(wake);
    clearTimeout(inventory);
    window.removeEventListener('toolbox-check-scores', resume);
    window.removeEventListener('focus', resume);
    document.removeEventListener('visibilitychange', resume);
  };
}
