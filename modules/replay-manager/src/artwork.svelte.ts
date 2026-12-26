import type { Manager } from './desktop';

/** A cover belongs to one mounted result. Discard late responses on paging or hiding. */
export function artwork(read: () => Manager['cover'], checksum: () => string) {
  let image = $state.raw<{ hash: string; url: string }>();
  $effect(() => {
    const hash = checksum();
    const local = read();
    if (!hash || !local) return;
    let disposed = false;
    let url: string | undefined;
    local(hash)
      .then((bytes) => {
        if (disposed || !bytes.byteLength) return;
        url = URL.createObjectURL(new Blob([bytes]));
        image = { hash, url };
      })
      .catch(() => {
        /* Missing local art uses the built-in fallback. */
      });
    return () => {
      disposed = true;
      if (url) URL.revokeObjectURL(url);
    };
  });
  return () => (image?.hash === checksum() ? image?.url : undefined);
}
