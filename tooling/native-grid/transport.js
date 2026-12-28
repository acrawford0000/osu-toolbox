// Attach inside the existing linked preview in a test session. The caller
// owns the local child process and passes a write-only clock sink.
export function followPreview(send) {
  if (!location.hash.startsWith('#preview-')) throw Error('Expected linked preview');
  const channel = new BroadcastChannel('osu-toolbox.preview.' + location.hash.slice(9));
  let seq = 0;
  let valid = false;
  channel.onmessage = ({ data }) => {
    if (data?.type !== 'grid') return;
    if (data.setup) {
      valid = data.setup.cells.length === 4 && data.setup.cells.every((c) => c?.shift === 0);
    }
    const clock = data.clock;
    if (
      !valid ||
      document.hidden ||
      !clock ||
      ![clock.time, clock.rate, clock.at, clock.end].every(Number.isFinite)
    )
      return;
    const age = Math.max(0, performance.timeOrigin + performance.now() - clock.at);
    send(++seq, clock.time + age * clock.rate, clock.rate, clock.end);
  };
  return () => channel.close();
}
