export function sourceSize(bytes: number) {
  if (bytes < 10_000) return bytes.toLocaleString() + (bytes === 1 ? ' byte' : ' bytes');
  return (bytes / 1_000_000).toLocaleString(undefined, { maximumFractionDigits: 2 }) + ' MB';
}
