export function stamp(time: number | undefined) {
  if (time === undefined) return 'Unavailable';
  // Round before splitting so a carry across the second also updates the clock.
  const [whole, fraction] = time.toFixed(6).split('.');
  const millis = Number(whole);
  const minutes = Math.floor(millis / 60000);
  const seconds = Math.floor(millis / 1000) % 60;
  const digits = fraction?.replace(/0+$/, '');
  return (
    String(minutes).padStart(2, '0') +
    ':' +
    String(seconds).padStart(2, '0') +
    ':' +
    String(millis % 1000).padStart(3, '0') +
    (digits ? '.' + digits : '')
  );
}
