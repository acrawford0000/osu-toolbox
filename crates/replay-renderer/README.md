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
3. Sample one chart clock. For each view call
   `encode(&mut encoder, &chart, chart_ms + offset_ms, frames, width, height)`.
   Frames are ordered `&[(f64, f32, f32, u32)]` (milliseconds, x, y, keys).
   An empty slice selects Auto. The result is an optional sampleable RGBA8Unorm
   texture handle reused until resize. Composite before reuse. Encode each view
   once per batch, then submit once on the same queue. Never copy pixels to the
   CPU in the display loop. `draw` submits immediately for a single view.
4. If a device or any texture is unavailable, discard the incomplete batch and
   render all views via mutable `chart.render_skinned(time_ms, frames,
Strategy::Cached, (width, height), &mut rgba, (skin, has_background))`.
   Check the boolean result. Use a premultiplied RGBA8 buffer of width × height × 4.
   Apply the same chart options and offsets when switching paths.

Record CPU encode time (including upload scheduling), submission, queue
completion and each host presentation callback separately. Completion includes
queue backlog. GPU pass time requires timestamp queries. A grid callback covers
all tiles in that window and does not measure physical scanout.
