import type { ScanReport } from '@osu-toolbox/module-score-explorer/desktop';

// A peer may commit even while our own scan is skipped or refused. Only read
// the committed token here. Never consume Score Explorer's progress stream.
export function watchMusic(read: () => Promise<string | null>, changed: () => void) {
  let previous: string | null | undefined;
  let checking = false;
  let again = false;
  let disposed = false;

  async function check() {
    if (disposed || document.hidden) return;
    if (checking) {
      again = true;
      return;
    }
    checking = true;
    try {
      const next = await read();
      if (disposed) return;
      const notify = previous !== undefined && next !== previous;
      previous = next;
      if (notify) changed();
    } catch {
      // A temporarily unavailable catalog is not an empty library.
      if (previous === undefined) previous = null;
    } finally {
      checking = false;
      if (again) {
        again = false;
        void check();
      }
    }
  }

  void check();
  const poll = setInterval(check, 5_000);
  return {
    check,
    stop() {
      disposed = true;
      clearInterval(poll);
    },
  };
}

// Coalesce focus and visibility events, including a return while a check is
// still running. The native profile owns the cross-process writer lease.
export function watchScores(
  update: (maintenance: boolean) => Promise<ScanReport | null>,
  checkMusic?: () => void,
) {
  let disposed = false;
  let checking = false;
  let pending = false;
  let inventoryDue = false;
  let wake: ReturnType<typeof setTimeout> | undefined;
  let inventory: ReturnType<typeof setTimeout> | undefined;
  let retry: ReturnType<typeof setTimeout> | undefined;
  let lastInventory = -Infinity;

  async function check(maintenance: boolean, canRetry = true) {
    if (disposed) return;
    if (checking) {
      if (maintenance) inventoryDue = true;
      else pending = true;
      return;
    }
    clearTimeout(retry);
    checking = true;
    try {
      const result = await update(maintenance);
      if (disposed) return;
      if (result?.cancelled) {
        clearTimeout(inventory);
        inventory = undefined;
        inventoryDue = false;
        return;
      }
      if (result && (!result.skipped || result.errors.length)) {
        window.dispatchEvent(new Event('toolbox-scores-updated'));
      }
      if (maintenance) lastInventory = performance.now();
      else if (
        !inventoryDue &&
        inventory === undefined &&
        performance.now() - lastInventory >= 300_000
      ) {
        inventory = setTimeout(() => {
          inventory = undefined;
          void check(true);
        }, 15_000);
      }
    } catch {
      // A peer can win the startup race, then exit without publishing. Retry
      // once with the same guarded mode. Never resume a saved checkpoint.
      if (canRetry && !disposed && !pending && !inventoryDue) {
        retry = setTimeout(() => void check(maintenance, false), 5_000);
      }
    } finally {
      checking = false;
      if (disposed) return;
      checkMusic?.();
      if (inventoryDue) {
        inventoryDue = false;
        void check(true);
      } else if (pending) {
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
    clearTimeout(retry);
    window.removeEventListener('toolbox-check-scores', resume);
    window.removeEventListener('focus', resume);
    document.removeEventListener('visibilitychange', resume);
  };
}
