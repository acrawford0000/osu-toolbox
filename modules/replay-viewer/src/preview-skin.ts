import type { Skin } from './model';
import type { Visual } from './linked.svelte';
export type Batch = Map<string, Promise<HTMLImageElement | undefined>>;
export async function decodeVisual(srcSkin: Visual, batch: Batch = new Map(), prior?: Batch) {
  const { images: src, animations, ...rest } = srcSkin;
  for (const [name, url] of Object.entries(src)) {
    if (!url) {
      const cached = prior?.get(name);
      if (cached) batch.set(name, cached);
    } else if (url.startsWith('data:image/')) {
      const img = new Image();
      img.src = url;
      batch.set(
        name,
        img.decode().then(
          () => img,
          () => undefined,
        ),
      );
    }
  }
  const images: Skin['images'] = {};
  await Promise.all(
    Array.from(batch, async ([name, work]) => {
      const image = await work;
      if (image) images[name] = image;
    }),
  );

  const next: Skin = {
    ...rest,
    images,
    sounds: {},
    animations: Object.fromEntries(
      Object.entries(animations).map(([k, frames]) => [
        k,
        frames.flatMap((f) => (images[f] ? [images[f]!] : [])),
      ]),
    ),
  };

  return next;
}
