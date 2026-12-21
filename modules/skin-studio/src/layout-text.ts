export type SkinAssets = Record<string, string>;

export function skinPath(files: SkinAssets, filename: string): string | undefined {
  const key = filename.toLowerCase();
  return Object.keys(files).find((candidate) => candidate.toLowerCase() === key);
}

function toBase64(bytes: Uint8Array, prefix = ''): string {
  const chunks = [prefix];
  for (let offset = 0; offset < bytes.length; offset += 8192)
    chunks.push(String.fromCharCode(...bytes.subarray(offset, offset + 8192)));
  return btoa(chunks.join(''));
}

type Encoding = 'utf-8' | 'utf-16le' | 'utf-16be';

function bomEncoding(first: number, second: number, third: number): Encoding | undefined {
  if (first === 0xff && second === 0xfe) return 'utf-16le';
  if (first === 0xfe && second === 0xff) return 'utf-16be';
  if (first === 0xef && second === 0xbb && third === 0xbf) return 'utf-8';
}

/** Write edited text using the BOM and Unicode encoding of its original asset. */
export function encodeSkinText(text: string, original?: string): string {
  // The complete BOM fits in the first three bytes of the base64 asset.
  const prefix = original ? atob(original.slice(0, 4)) : '';
  const encoding = bomEncoding(prefix.charCodeAt(0), prefix.charCodeAt(1), prefix.charCodeAt(2));
  if (encoding === undefined || encoding === 'utf-8')
    return toBase64(new TextEncoder().encode(text), encoding === 'utf-8' ? prefix : '');
  const bytes = new Uint8Array(text.length * 2 + 2);
  const view = new DataView(bytes.buffer);
  const littleEndian = encoding === 'utf-16le';
  view.setUint16(0, 0xfeff, littleEndian);
  for (let i = 0; i < text.length; i++) view.setUint16(i * 2 + 2, text.charCodeAt(i), littleEndian);
  return toBase64(bytes);
}

/** Native layouts and metadata accept UTF-8 or BOM-marked Unicode. */
export function decodeSkinText(content: string, maximum = 8 * 1024 * 1024): string {
  if (content.length > Math.ceil(maximum / 3) * 4)
    throw Error('This text asset is too large to edit.');
  const bytes = Uint8Array.from(atob(content), (character) => character.charCodeAt(0));
  const encoding = bomEncoding(bytes[0] ?? 0, bytes[1] ?? 0, bytes[2] ?? 0) ?? 'utf-8';
  return new TextDecoder(encoding, { fatal: true }).decode(bytes);
}
