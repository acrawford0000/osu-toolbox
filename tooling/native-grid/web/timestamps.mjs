// Diagnostic hooks live only in an isolated benchmark page. No readback during drawing.
export function instrument(scalar) {
  window.timers = [];
  const request = GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice = async function (desc = {}) {
    if (!this.features.has('timestamp-query')) throw Error('Timestamp queries unavailable');
    const d = await request.call(this, {
      ...desc,
      requiredFeatures: [...new Set([...(desc.requiredFeatures || []), 'timestamp-query'])],
    });
    const q = d.createQuerySet({ type: 'timestamp', count: 2048 });
    const timer = { d, q, n: 0, variants: 0 };
    window.timers.push(timer);
    const create = d.createCommandEncoder.bind(d);
    const shader = d.createShaderModule.bind(d);
    d.createShaderModule = (desc) => {
      if (desc.code.includes('fn distance_squared(')) {
        if (!desc.code.includes('i + 8u <= end')) throw Error('Missing batch loop');
        timer.variants++;
        if (scalar)
          desc = {
            ...desc,
            code: desc.code.replace(
              /var i = first;[\s\S]*?for \(; i < end;/,
              'var i = first; for (; i < end;',
            ),
          };
        if (scalar && desc.code.includes('i + 8u <= end'))
          throw Error('Scalar reference unavailable');
      }
      return shader(desc);
    };
    d.createCommandEncoder = (...args) => {
      const e = create(...args),
        begin = e.beginRenderPass.bind(e);
      let first = true;
      e.beginRenderPass = (pass) => {
        if (!first) return begin(pass);
        first = false;
        return begin({
          ...pass,
          timestampWrites: {
            querySet: q,
            beginningOfPassWriteIndex: timer.n++,
            endOfPassWriteIndex: timer.n++,
          },
        });
      };
      return e;
    };
    return d;
  };
}
export async function measure() {
  const n = 512;
  for (let i = 0; i < n; i++) {
    const ms = i < 32 ? 238905 : 236000 + (i - 32) * 8.9;
    for (const p of window.players)
      if ((await p.draw(ms)).backend !== 'webgpu') throw Error('Fallback');
    if (i % 32 === 31) await Promise.all(window.timers.map((t) => t.d.queue.onSubmittedWorkDone()));
  }
  if (window.timers.length !== 5) throw Error('Unexpected device count');
  const totals = Array(n).fill(0);
  for (const { d, q, n: count, variants } of window.timers) {
    if (count !== 2 * n || variants !== 1)
      throw Error('Unexpected pass count ' + count + ' variants ' + variants);
    const size = count * 8;
    const res = d.createBuffer({
      size,
      usage: GPUBufferUsage.QUERY_RESOLVE | GPUBufferUsage.COPY_SRC,
    });
    const dst = d.createBuffer({ size, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
    const e = d.createCommandEncoder();
    e.resolveQuerySet(q, 0, count, res, 0);
    e.copyBufferToBuffer(res, 0, dst, 0, size);
    d.queue.submit([e.finish()]);
    await dst.mapAsync(GPUMapMode.READ);
    const data = new BigUint64Array(dst.getMappedRange());
    for (let i = 0; i < n; i++) totals[i] += Number(data[i * 2 + 1] - data[i * 2]) / 1e6;
    dst.unmap();
    dst.destroy();
    res.destroy();
    q.destroy();
  }
  window.players.forEach((p) => p.close());
  const sorted = totals.slice(32).sort((a, b) => a - b);
  return {
    count: sorted.length,
    p50: sorted[239],
    p99: sorted[475],
    max: sorted.at(-1),
    mean: sorted.reduce((a, b) => a + b) / sorted.length,
  };
}
