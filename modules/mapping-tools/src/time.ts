export function stamp(time: number | undefined) {
  if (time === undefined) return 'Unavailable';
  const minutes = Math.floor(time / 60000);
  const seconds = Math.floor(time / 1000) % 60;
  return (
    String(minutes).padStart(2, '0') +
    ':' +
    String(seconds).padStart(2, '0') +
    ':' +
    String(time % 1000).padStart(3, '0')
  );
}
