import { invoke, isTauri } from '@tauri-apps/api/core';

let pending = Promise.resolve();
async function apply(action: 'read' | 'toggle' | 'exit') {
  const active = await invoke<boolean>('window_fullscreen', { action });
  if (typeof active !== 'boolean') throw Error('Window fullscreen unavailable');
  document.documentElement.toggleAttribute('data-window-fullscreen', active);
  return active;
}

function serialize<T>(operation: () => Promise<T>) {
  const result = pending.then(operation);
  pending = result.then(
    () => {},
    () => {},
  );
  return result;
}

export function nativeFullscreen(action: 'read' | 'toggle' | 'exit') {
  return serialize(() => apply(action));
}

// Keep read + entry together in the same queue as the window shortcuts.
// A stage opened over an already-fullscreen host must leave that host alone.
export function enterReplayFullscreen() {
  return serialize(async () => {
    if (await apply('read')) return async () => {};
    if (!(await apply('toggle'))) throw Error('Could not enter fullscreen');
    return async () => {
      if (await nativeFullscreen('exit')) throw Error('Could not exit fullscreen');
    };
  });
}

/** Install once per host window, before mounting either the app or a detached preview. */
export function installWindowFullscreen() {
  const native = isTauri();
  const root = document.documentElement;
  const attribute = 'data-window-fullscreen';
  const reflect = (active: boolean) => root.toggleAttribute(attribute, active === true);

  // Keep a late read from undoing a newer shortcut. The OS owns the previous
  // bounds and maximized state, including windows on a secondary monitor.
  function nativeAction(action: 'read' | 'toggle' | 'exit') {
    // Keep the last confirmed state if the window is closing or unavailable.
    void nativeFullscreen(action).catch(() => {});
  }

  if (native) {
    nativeAction('read');
    let timer: number;
    window.addEventListener('resize', () => {
      clearTimeout(timer);
      timer = window.setTimeout(() => nativeAction('read'), 120);
    });
  } else {
    document.addEventListener('fullscreenchange', () =>
      reflect(document.fullscreenElement === root),
    );
  }

  window.addEventListener(
    'keydown',
    (event) => {
      if (!event.isTrusted || event.isComposing || event.ctrlKey || event.metaKey || event.shiftKey)
        return;
      const toggle = event.altKey ? event.key === 'Enter' : event.key === 'F11';
      const escape = !event.altKey && event.key === 'Escape' && root.hasAttribute(attribute);
      if (!toggle && !escape) return;
      // ReplayWorkspace owns its element fullscreen. Native editors may use
      // Escape to cancel a change. Browser fullscreen can exit from any field.
      if (
        escape &&
        ((document.fullscreenElement && document.fullscreenElement !== root) ||
          document.querySelector(
            '[data-replay-expanded],dialog[open],:is([role="dialog"],[role="alertdialog"],[role="menu"],[role="listbox"]):not([data-state="closed"])',
          ) ||
          (native &&
            event.target instanceof Element &&
            event.target.closest('input,select,textarea,[contenteditable]')))
      )
        return;
      if (!native && !document.fullscreenEnabled) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      if (event.repeat) return;
      if (native) nativeAction(escape ? 'exit' : 'toggle');
      else {
        const change = document.fullscreenElement
          ? document.exitFullscreen()
          : root.requestFullscreen();
        // A browser can deny fullscreen. Only fullscreenchange updates the UI.
        void change.catch(() => {});
      }
    },
    true,
  );
}
