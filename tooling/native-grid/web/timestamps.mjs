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
    const timer = { d, q, n: 0, variants: 0, frames: [], compute: 0 };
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
      const e = create(...args);
      const frame = { start: timer.n, end: timer.n };
      for (const method of ['beginComputePass', 'beginRenderPass']) {
        const begin = e[method].bind(e);
        e[method] = (desc) => {
          if (frame.start === timer.n) timer.frames.push(frame);
          if (method === 'beginComputePass') timer.compute++;
          if (timer.n >= 2048) throw Error('Unexpected extra pass');
          frame.end = timer.n + 2;
          return begin({
            ...desc,
            timestampWrites: {
              querySet: q,
              beginningOfPassWriteIndex: timer.n++,
              endOfPassWriteIndex: timer.n++,
            },
          });
        };
      }
      return e;
    };
    return d;
  };
}
export async function measure(deviceCount = 5) {
  const n = 512;
  for (let i = 0; i < n; i++) {
    const ms = i < 32 ? 238905 : 236000 + (i - 32) * 8.9;
    for (const p of window.players)
      if ((await p.draw(ms)).backend !== 'webgpu') throw Error('Fallback');
    if (i % 32 === 31) await Promise.all(window.timers.map((t) => t.d.queue.onSubmittedWorkDone()));
  }
  if (window.timers.length !== deviceCount) throw Error('Unexpected device count');
  const totals = Array(n).fill(0);
  let compute = 0,
    render = 0;
  for (const { d, q, n: count, variants, frames, compute: updates } of window.timers) {
    if (frames.length !== n || variants !== 1)
      throw Error('Unexpected frame count ' + frames.length + ' variants ' + variants);
    compute += updates;
    render += count / 2 - updates;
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
    for (let i = 0; i < n; i++) {
      for (let start = frames[i].start; start < frames[i].end; start += 2) {
        totals[i] += Number(data[start + 1] - data[start]) / 1e6;
      }
    }
    dst.unmap();
    dst.destroy();
    res.destroy();
    q.destroy();
  }
  window.players.forEach((p) => p.close());
  const sorted = totals.slice(32).sort((a, b) => a - b);
  return {
    render,
    compute,
    count: sorted.length,
    p50: sorted[239],
    p95: sorted[455],
    p99: sorted[475],
    max: sorted.at(-1),
    mean: sorted.reduce((a, b) => a + b) / sorted.length,
  };
}
