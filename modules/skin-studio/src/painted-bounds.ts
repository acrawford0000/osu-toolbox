export function paintedBounds(ctx: CanvasRenderingContext2D) {
  const { width, height } = ctx.canvas;
  const pixels = new Uint32Array(ctx.getImageData(0, 0, width, height).data.buffer);
  let left = width,
    top = height,
    right = 0,
    bottom = 0;
  for (let i = 0; i < pixels.length; i++) {
    if (!pixels[i]) continue;
    const column = i % width,
      row = Math.floor(i / width);
    left = Math.min(left, column);
    right = Math.max(right, column + 1);
    top = Math.min(top, row);
    bottom = row + 1;
  }

  if (right) return { x: left, y: top, width: right - left, height: bottom - top };
}

const images = new WeakMap<HTMLImageElement, ReturnType<typeof paintedBounds>>();

// Keep the original texture rectangle for rendering and child attachment.
// Only the editor target excludes transparent margins. Bound one-time reads.
export function spriteBounds(image: HTMLImageElement) {
  if (!images.has(image)) {
    const canvas = document.createElement('canvas');
    const scale = Math.min(1, 1024 / Math.max(image.naturalWidth, image.naturalHeight));
    canvas.width = Math.max(1, Math.round(image.naturalWidth * scale));
    canvas.height = Math.max(1, Math.round(image.naturalHeight * scale));
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
    const bounds = paintedBounds(ctx);
    images.set(
      image,
      bounds && {
        x: bounds.x / canvas.width,
        y: bounds.y / canvas.height,
        width: bounds.width / canvas.width,
        height: bounds.height / canvas.height,
      },
    );
  }
  return images.get(image);
}
