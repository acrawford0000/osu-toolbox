import type { Board } from './match';
import type { Box, SceneName } from './studio';
import type { Frame } from './output';

export const sessionId = /^[a-f0-9]{8}-[a-f0-9]{4}-4[a-f0-9]{3}-[89ab][a-f0-9]{3}-[a-f0-9]{12}$/;
export function connect(status: (s: string) => void) {
  let id = crypto.randomUUID();
  try {
    const saved = sessionStorage.getItem('tournament.output');
    // A duplicated tab can inherit sessionStorage. Only a reload owns the old output.
    const navigation = performance.getEntriesByType('navigation')[0] as
      PerformanceNavigationTiming | undefined;
    if (navigation?.type === 'reload' && saved && sessionId.test(saved)) id = saved as typeof id;
    sessionStorage.setItem('tournament.output', id);
  } catch {
    // Existing windows can be reopened manually if the host blocks session storage.
  }
  const channel = new BroadcastChannel('scoreboard-' + id);
  let board: Board | null = null;
  // One more frame can cross the WebView boundary while the previous paint
  // is acknowledged. A stalled output cannot accumulate full-size images.
  let broadcast:
    | {
        failed: () => void;
        painted: () => void;
        sent: number;
        pending: Map<number, number>;
      }
    | undefined;
  let sequence = 0;
  function invalidate(hideChat = false) {
    if (!broadcast) return;
    broadcast.sent = ++sequence;
    broadcast.pending.clear();
    if (hideChat) channel.postMessage('hide-chat');
  }
  function stopVideo() {
    if (!broadcast) return;
    broadcast = undefined;
    channel.postMessage('score-only');
  }
  function fail() {
    const current = broadcast;
    stopVideo();
    current?.failed();
  }
  async function picture(canvas: HTMLCanvasElement, scene: SceneName, chat?: Box) {
    const current = broadcast;
    if (!current || current.pending.size >= 2) return;
    const frameId = ++sequence;
    const phase = board?.phase;
    current.pending.set(frameId, Date.now());
    try {
      const image = await createImageBitmap(canvas);
      try {
        if (broadcast !== current || frameId <= current.sent) {
          current.pending.delete(frameId);
          return;
        }
        current.sent = frameId;
        channel.postMessage({
          image,
          sequence: frameId,
          phase,
          scene,
          chat:
            chat && !chat.hidden
              ? { x: chat.x, y: chat.y, width: chat.width, height: chat.height }
              : undefined,
        });
      } finally {
        image.close();
      }
    } catch {
      if (broadcast === current) fail();
    }
  }
  let last = 0;
  function send() {
    const { theme = 'dark', scheme = 'dark' } = document.documentElement.dataset;
    channel.postMessage({ board, theme, scheme } satisfies Frame);
  }
  channel.onmessage = ({ data }) => {
    if (data === 'closed') {
      fail();
      last = 0;
      status('Disconnected');
      return;
    }
    if (broadcast?.pending.delete(data?.painted)) {
      broadcast.painted();
      return;
    }
    if (data !== 'ready') return;
    last = Date.now();
    status('Connected');
    send();
  };
  const observer = new MutationObserver(send);
  observer.observe(document.documentElement, { attributeFilter: ['data-theme', 'data-scheme'] });
  const timer = setInterval(() => {
    if (broadcast && [...broadcast.pending.values()].some((started) => Date.now() - started > 2500))
      fail();
    if (last && Date.now() - last > 10000) {
      fail();
      last = 0;
      status('Disconnected');
    }
  }, 2000);
  return {
    id,
    startVideo(failed: () => void, painted: () => void) {
      broadcast = { failed, painted, sent: 0, pending: new Map() };
    },
    stopVideo,
    invalidate,
    picture,
    opening() {
      last = Date.now();
      status('Opening');
    },
    publish(next: Board | null) {
      board = next;
      send();
    },
    close() {
      stopVideo();
      observer.disconnect();
      clearInterval(timer);
      channel.close();
    },
  };
}
