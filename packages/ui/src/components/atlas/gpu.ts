const vertex = `#version 300 es
layout(location=0) in vec3 instance;
uniform vec2 size;
uniform float scale;
uniform float radius;
uniform vec4 palette[24];
out vec2 delta;
flat out float r;
flat out vec4 color;
void main(){
  int batch=int(instance.z);
  color=palette[batch];
  r=radius*(0.76+float(batch/8)*0.2);
  vec2 corner=vec2(gl_VertexID & 1, gl_VertexID >> 1)*2.0-1.0;
  delta=corner*(r+0.5);
  vec2 pos=instance.xy*scale+delta;
  gl_Position=vec4((pos/size*2.0-1.0)*vec2(1,-1),0,1);
}`;
const fragment = `#version 300 es
precision highp float;
in vec2 delta;
flat in float r;
flat in vec4 color;
out vec4 pixel;
void main(){
  float alpha=color.a*clamp(r+0.5-length(delta),0.0,1.0);
  pixel=vec4(color.rgb*alpha,alpha);
}`;

function setup(gl: WebGL2RenderingContext) {
  const info = gl.getExtension('WEBGL_debug_renderer_info');
  if (
    !info ||
    /swiftshader|llvmpipe|softpipe|software|basic render|warp|swrast|lavapipe/i.test(
      gl.getParameter(info.UNMASKED_RENDERER_WEBGL),
    )
  )
    return;
  const program = gl.createProgram(),
    buffer = gl.createBuffer();
  if (!program || !buffer) return;
  for (const [kind, source] of [
    [gl.VERTEX_SHADER, vertex],
    [gl.FRAGMENT_SHADER, fragment],
  ] as const) {
    const shader = gl.createShader(kind);
    if (!shader) return;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
    gl.deleteShader(shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return;
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribDivisor(0, 1);
  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  const uniform = (name: string) => gl.getUniformLocation(program, name);
  const size = uniform('size'),
    scale = uniform('scale'),
    radius = uniform('radius'),
    palette = uniform('palette[0]');
  return (
    ctx: CanvasRenderingContext2D,
    w: number,
    h: number,
    r: number,
    instances: Float32Array,
    colors: Float32Array,
  ) => {
    const { a: ratio, e, f } = ctx.getTransform();
    const width = Math.round(w * ratio),
      height = Math.round(h * ratio);
    const canvas = gl.canvas as HTMLCanvasElement;
    if (width * height > 8 * 1024 * 1024) return false;
    if (canvas.width !== width) canvas.width = width;
    if (canvas.height !== height) canvas.height = height;
    if (gl.drawingBufferWidth !== width || gl.drawingBufferHeight !== height) return false;
    gl.viewport(0, 0, width, height);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.uniform2f(size, width, height);
    gl.uniform1f(scale, ratio);
    gl.uniform1f(radius, r * ratio);
    gl.uniform4fv(palette, colors);
    gl.bufferData(gl.ARRAY_BUFFER, instances, gl.STREAM_DRAW);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, instances.length / 3);
    if (gl.getError() !== gl.NO_ERROR || gl.isContextLost()) return false;
    // Copy once into the existing cache. No GL work on a cached drag or label update.
    ctx.save();
    ctx.resetTransform();
    try {
      ctx.drawImage(canvas, e, f);
    } finally {
      ctx.restore();
    }
    return true;
  };
}

export function dotLayer(lost: () => void) {
  let gl: WebGL2RenderingContext | null = null;
  let render: ReturnType<typeof setup>;
  let disabled = false;
  function dispose() {
    disabled = true;
    render = undefined;
    if (gl) {
      gl.canvas.removeEventListener('webglcontextlost', onLoss);
      gl.getExtension('WEBGL_lose_context')?.loseContext();
      gl = null;
    }
  }
  function onLoss() {
    gl = null;
    dispose();
    lost();
  }
  return {
    dispose,
    draw(
      ctx: CanvasRenderingContext2D,
      w: number,
      h: number,
      r: number,
      count: number,
      batches: number[][],
      dots: string[],
      opacity: (batch: number) => number,
    ) {
      // Below this crossover the copy to the software cache can cost more than arcs.
      if (disabled || count < 16000 || !dots.every((c) => /^#[0-9a-f]{6}$/i.test(c))) return false;
      try {
        if (!gl) {
          const canvas = document.createElement('canvas');
          gl = canvas.getContext('webgl2', {
            failIfMajorPerformanceCaveat: true,
            depth: false,
            antialias: false,
          });
          if (gl) render = setup(gl);
          if (!render) {
            dispose();
            return false;
          }
          canvas.addEventListener('webglcontextlost', onLoss);
        }
        const instances = new Float32Array(count * 3),
          colors = new Float32Array(24 * 4);
        let at = 0;
        batches.forEach((coords, j) => {
          const rgb = parseInt(dots[j % 8]!.slice(1), 16);
          colors.set(
            [(rgb >> 16) / 255, ((rgb >> 8) & 255) / 255, (rgb & 255) / 255, opacity(j)],
            4 * j,
          );
          for (let i = 0; i < coords.length; i += 2) {
            instances[at++] = coords[i]!;
            instances[at++] = coords[i + 1]!;
            instances[at++] = j;
          }
        });
        if (render?.(ctx, w, h, r, instances, colors)) return true;
      } catch {
        // A rejected context, shader or allocation must leave the 2D path usable.
      }
      dispose();
      return false;
    },
  };
}
