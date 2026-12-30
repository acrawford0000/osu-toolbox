import { invoke, isTauri } from '@tauri-apps/api/core';
import { recordPacedFrame, setMonitorRefresh } from '@osu-toolbox/ui';
import { FramePacer } from './frame-pacer';

// One module instance per webview. Never send a display rate through the
// linked replay clock: different windows can be on different monitors.
let hz = 0;
export function watchMonitor() {
  if (!isTauri()) return;
  let disposed = false;
  let pending = false;
  let x = NaN,
    y = NaN,
    checked = -Infinity;
  async function check(force = false) {
    if (pending || document.hidden || disposed) return;
    const now = performance.now();
    if (!force && x === window.screenX && y === window.screenY && now - checked < 15000) return;
    x = window.screenX;
    y = window.screenY;
    checked = now;
    pending = true;
    const rate = await invoke<number | null>('monitor_refresh').catch(() => null);
    pending = false;
    if (disposed) return;
    hz = typeof rate === 'number' && rate >= 10 && rate <= 1000 ? rate : 0;
    setMonitorRefresh(hz);
  }
  const refresh = () => void check(true);
  refresh();
  const timer = setInterval(() => void check(), 500);
  document.addEventListener('visibilitychange', refresh);
  window.addEventListener('focus', refresh);
  return () => {
    disposed = true;
    clearInterval(timer);
    document.removeEventListener('visibilitychange', refresh);
    window.removeEventListener('focus', refresh);
    hz = 0;
    setMonitorRefresh(0);
  };
}

export function displayPacer() {
  const pacer = new FramePacer();
  return (at: number, playing: boolean, epoch?: number) => {
    const due = pacer.due(at, playing ? hz : 0, epoch);
    if (due && playing && hz) recordPacedFrame();
    return due;
  };
}
