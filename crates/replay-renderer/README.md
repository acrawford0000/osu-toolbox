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
   an abandoned frame. Warm frames reuse cached closest-segment indices.
   For a native GPU HUD, use `encode_with_overlay` with a `(width, height)`
   pair and a closure. It runs after the playfield and lighting, even on
   empty fields. Bind the HUD pipeline, its atlas and a vertex buffer in
   the closure. Upload all views once and draw each view's own range.
   Never copy pixels to the CPU in the display loop. `draw` submits
   immediately for a single view.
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

## Where to change replay visuals

- `modes/drum/timeline.rs` indexes taiko heads, overlapping rolls, tempo and measure boundaries when a chart loads. `modes/drum.rs` samples that index at the requested time. Keep tempo data even when overriding scroll velocity. The WASM adapter supplies the current recording's combo through `set_viewer_drum_combo` before each frame. A single animation flag cannot describe notes on both sides of a tempo change. Native playback samples the live hit history or the Auto circle index.
- `gpu/slider.rs` prepares standard slider bodies. `body_segments` joins exactly collinear runs in projected space for distance shading. Never use this reduced path for slider motion, hit testing or ticks. `gpu/tile_slots.rs` and `gpu/tile_cache.rs` own reusable distance tiles. `gpu/beam.rs` batches compatible views.
- `auto.rs` measures the original slider paths once per chart for Auto, raster and GPU motion. Charts that exceed 262,144 segments store cumulative checkpoints and traverse only the enclosing block. Sampling retains the original bends and repeated vertices. Projected track geometry stays per viewport. Cropped quads may start inside a tile, while the compute cache always uses the aligned cell origin.
- `live_hud.rs` samples replay history. The native adapter in `apps/native/src/viewer_hud.rs` holds one layout per viewport. It refreshes text and input counters on state changes and always samples health, progress and fading hit marks at the current time. `viewer_stream.rs` handles scheduling and completed texture sets.
- The web adapter's `modules/replay-viewer/src/skin-labels.ts` prepares imported labels and split headers. Keep label text and measurements separate from the changing counters and transforms in `skin-hud.ts`. A label that references BPM must also update during a speed ramp or a seek.

Slint shares the main skin atlas with linked A and the pipeline with
all four views. The other three skins retain their own atlases. For
diagnostics `TOOLBOX_REPLAY_SHARING=separate` disables both forms of
sharing and `pipeline` keeps only the shared pipeline. Each view always
has its own writable GPU resources.

To compare reused HUD quads with a cold layout on each of the five views, run the following from the repository root with local manifests. This extra work invalidates timing results. Omit `-CheckHudLayout` when measuring throughput.

```powershell
pwsh -NoProfile -File tooling/slint-viewer.ps1 -Manifest $manifest -Media $media -Backend dx12 -GridOnly -FullGrid -GpuHud -Pump -Unlimited -CheckHudLayout -Short -Trials 1 -Output $output
```

To compare a saved Tauri executable with the same WebView2 workload,
pass its path and known SHA-256 together. The working checkout still
supplies fixture preparation and the benchmark code. Record both
executable digests, use a new output directory per run and alternate
which build goes first. The historic reference keeps its fixed digest.

```powershell
node tooling/slint-reference-grid.mjs --current $manifest $media $output --unlimited "--binary=$exe" "--sha256=$digest"
```
