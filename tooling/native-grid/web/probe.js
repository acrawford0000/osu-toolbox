// Test entry point loaded only by a local harness. No remote asset fetches.
import init, { Player } from './web_grid_probe.js';

export async function start(bytes, width, height, requested = 'auto', material) {
  await init();
  const choices = ['webgpu', 'webgl2', 'software'];
  const first = requested === 'auto' ? 0 : choices.indexOf(requested);
  if (first < 0) throw Error('Unknown backend');
  const errors = [];
  let index = first - 1;
  let player, canvas, context, lost;
  async function select(time) {
    while (++index < choices.length) {
      lost = false;
      const next = document.createElement('canvas');
      next.width = width;
      next.height = height;
      try {
        player?.free();
        player = new Player(bytes, width, height);
        if (material) player.load(material.recording, material.skin);
        if (index === 0 && !navigator.gpu) throw Error('No WebGPU');
        if (index === 1) {
          if (!next.getContext('webgl2', { antialias: false, alpha: false }))
            throw Error('No WebGL2');
          next.addEventListener('webglcontextlost', () => {
            if (canvas === next) lost = true;
          });
        }
        if (index === 2) context = next.getContext('2d', { willReadFrequently: true });
        else await player.connect(next, index === 1);
        paint(time);
        if (canvas) canvas.replaceWith(next);
        else document.body.append(next);
        canvas = next;
        return;
      } catch (e) {
        errors.push([choices[index], String(e)]);
      }
    }
    throw Error(JSON.stringify(errors));
  }
  function paint(time) {
    if (lost) throw Error('Context lost');
    if (index !== 2) player.draw(time);
    else {
      const pixels = new Uint8ClampedArray(player.raster(time));
      context.putImageData(new ImageData(pixels, width, height), 0, 0);
    }
  }
  return {
    async draw(time) {
      if (!canvas) await select(time);
      else
        try {
          paint(time);
        } catch (e) {
          errors.push([choices[index], String(e)]);
          await select(time);
        }
      return { backend: choices[index], errors: [...errors] };
    },
    lose() {
      if (index === 0) player.destroy_device();
      if (index === 1)
        canvas.getContext('webgl2').getExtension('WEBGL_lose_context')?.loseContext();
    },
    close() {
      player?.free();
      canvas?.remove();
    },
  };
}
