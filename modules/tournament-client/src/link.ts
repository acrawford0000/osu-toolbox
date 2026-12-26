import type { Board } from './match';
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
  let last = 0;
  function send() {
    const { theme = 'dark', scheme = 'dark' } = document.documentElement.dataset;
    channel.postMessage({ board, theme, scheme } satisfies Frame);
  }
  channel.onmessage = ({ data }) => {
    if (data !== 'ready') return;
    last = Date.now();
    status('Connected');
    send();
  };
  const observer = new MutationObserver(send);
  observer.observe(document.documentElement, { attributeFilter: ['data-theme', 'data-scheme'] });
  const timer = setInterval(() => {
    if (last && Date.now() - last > 10000) {
      last = 0;
      status('Disconnected');
    }
  }, 2000);
  return {
    id,
    opening() {
      last = Date.now();
      status('Opening');
    },
    publish(next: Board | null) {
      board = next;
      send();
    },
    close() {
      observer.disconnect();
      clearInterval(timer);
      channel.close();
    },
  };
}
