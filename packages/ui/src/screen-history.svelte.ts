import { tick } from 'svelte';

type Screen = { page: string; overlay?: boolean };
type Entry<T> = { screen: T; top: number };

// Keep application data in this window. Only opaque entry IDs belong in WebView history.
export function screenHistory<T extends Screen>({
  active,
  read,
  restore,
  focus,
  replace,
}: {
  active: () => boolean;
  read: () => T;
  restore: (screen: T) => void;
  focus?: () => HTMLElement | null;
  replace?: (from: T, to: T) => boolean;
}) {
  const entries = new Map<string, Entry<T>>();
  let current: Entry<T> | undefined;
  let closing = false;
  history.scrollRestoration = 'manual';

  $effect.pre(() => {
    if (!active()) {
      current = undefined;
      return;
    }
    const next = read();
    if (current?.screen.page === next.page) {
      current.screen = next;
      return;
    }
    // Escape and Close should consume the detail entry, just like browser Back.
    if (current?.screen.overlay) {
      if (closing) return;
      closing = true;
      history.back();
      return;
    }
    // A launcher link already added its own hash entry. Annotate it once.
    const push = current && !replace?.(current.screen, next);
    if (current) current.top = window.scrollY;
    current = { screen: next, top: 0 };
    const screenId = crypto.getRandomValues(new Uint32Array(4)).join('-');
    entries.set(screenId, current);
    if (push) history.pushState({ screenId }, '');
    else history.replaceState({ screenId }, '');
    // Release old searches and details when a branch is replaced or evicted.
    window.navigation?.currentEntry?.addEventListener('dispose', () => entries.delete(screenId), {
      once: true,
    });
  });

  return async (event: PopStateEvent) => {
    closing = false;
    const target = entries.get(event.state?.screenId);
    if (!target) return;
    const previous = current;
    if (previous) previous.top = window.scrollY;
    current = target;
    restore(target.screen);
    // A closed library may no longer have the requested section.
    target.screen = read();
    // The launcher handles focus when navigating between apps. Dialogs restore
    // their own trigger and focus the close button on Forward.
    if (!previous || previous.screen.overlay || target.screen.overlay) return;
    await tick();
    if (current !== target || !active()) return;
    (focus?.() ?? document.getElementById('main'))?.focus({ preventScroll: true });
    window.scrollTo(0, target.top);
  };
}
