# Native replay renderer

Add a path dependency on this crate in the toolbox workspace. Use the re-exported
`replay_renderer::wgpu` (30.0.2). The host owns adapter selection, presentation,
window events, background composition, audio, HUD and transport.

1. Parse the chart with `osu_replay::beatmap` and check `ReplayRenderer::new(map)`
   for rejection. Load `skin::snapshot(path)`, `skin::stable(folder)` or
   `skin::lazer(root, key)` off the rendering thread. Keep one immutable chart.
2. Create `gpu::GpuRenderer::new(&device, &queue)`, then `set_skin(&skin)`.
   Use `sibling()` for the same skin or `sibling_with_skin(Some(&other))`
   for another. Each view has isolated writable resources. Configure every view
   with `set_options(cursor_scale, trails, mania_speed)`, `set_stable_field(bool)`
   and `set_transparent(has_background)`.
   For NM comparison, call `set_recorded_input` on the chart after changing
   each recording, including empty slots. Select the corresponding slot on the
   renderer after setting options. These visual events do not affect scoring.
3. Sample one chart clock. For each view call
   `encode(&mut encoder, &chart, chart_ms + offset_ms, frames, width, height)`.
   Frames are ordered `&[(f64, f32, f32, u32)]` (milliseconds, x, y, keys).
   An empty slice selects Auto. The result is an optional sampleable RGBA8Unorm
   texture handle reused until resize. Composite before reuse. Encode each view
   once per batch, then submit once on the same queue. A cold dense slider can
   submit an extra compute fill before returning from encode. The fill survives
   an abandoned frame. Warm frames reuse the cached tile distances.
   Never copy pixels to the
   CPU in the display loop. `draw` submits immediately for a single view.
4. If a device or any texture is unavailable, discard the incomplete batch and
   render all views via mutable `chart.render_skinned(time_ms, frames,
Strategy::Cached, (width, height), &mut rgba, (skin, has_background))`.
   Check the boolean result. Use a premultiplied RGBA8 buffer of width × height × 4.
   Apply the same chart options and offsets when switching paths.

For a single surface, use `GpuRenderer::for_surface` with its linear RGBA8 or
BGRA8 format and `draw_into` with the acquired texture. This submits immediately.
Present that frame on the same queue. The web adapter uses this path for WebGPU
and WebGL 2. Native hosts that composite multiple sources still use `encode`.

On compute-capable WebGPU devices each view reserves 4 MiB of GPU storage for
closest-segment indices. Up to 128 new 32 × 32 tiles are computed per frame.
The compute pass reads segment geometry and writes one byte per pixel. The
render pass reads these indices and applies the current opacity, color and
coverage in draw order. A full bucket or update budget leaves the original
segment range intact. Geometry resets invalidate the cache. WebGL 2 always
evaluates the original ranges.

Record CPU encode time (including upload scheduling), submission, queue
completion and each host presentation callback separately. Completion includes
queue backlog. GPU pass time requires timestamp queries. A grid callback covers
all tiles in that window and does not measure physical scanout.

## Four standard playfields

`gpu::BeamRenderer` draws a fixed four-player grid in one render pass. Give
`new` the four immutable skins in row-major order. Supply a single-sample
transparent linear RGBA8 or BGRA8 target on the same device. Use
`BeamRenderer::extent(w,h)` for its size and copy only the visible rectangles.
The second column and row start at the next multiple of 32 so the cached
slider shader addresses the same local pixels in every quadrant. Each layer
owns its geometry, segment texture or buffer, and optional cache. Shared
mutable state is limited to the packed vertex stream.

```rust
use replay_renderer::gpu::BeamRenderer;
assert_eq!(BeamRenderer::extent(960, 455), Some([1920, 935]));
```

`draw` takes four `BeamView` samples and submits only a complete set.
On rejection retry with the ordinary single-view path. The host owns
presentation, backgrounds, HUD and GPU loss recovery.
