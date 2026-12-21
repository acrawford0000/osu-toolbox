import { buildBeatmapAtlas } from '@osu-toolbox/score-queries';

// The worker owns the snapshot until layout completes. Return the same buffer
// along with geometry, without cloning all labels or blocking the main thread.
self.onmessage = ({
  data: { buffer, estimated },
}: MessageEvent<{ buffer: ArrayBuffer; estimated: boolean }>) => {
  const n = new DataView(buffer).getUint32(0, true);
  const header = JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, 4, n)));
  const rows = new DataView(buffer, 4 + n);
  const empty: string[] = [];
  const data = buildBeatmapAtlas(
    rows.byteLength / 20,
    (i) => rows.getUint8(i * 20 + 16),
    (i) =>
      !estimated && rows.getUint8(i * 20 + 17) === 2
        ? empty
        : (header.tags[rows.getUint16(i * 20 + 18, true)] ?? empty),
  );
  self.postMessage(
    { data, buffer },
    { transfer: [buffer, data.x.buffer, data.y.buffer, data.group.buffer, data.tone.buffer] },
  );
};
