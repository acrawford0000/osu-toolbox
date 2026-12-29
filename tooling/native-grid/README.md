# Tauri replay presentation experiments

These test executables leave Toolbox and standalone startup unchanged. Use a private
working directory, local copies of inputs and PowerShell 7. Keep generated outputs
outside Git. The native test enables Tauri's unstable WindowBuilder in this package
only. It uses Vulkan and two borderless windows. It has no filesystem IPC command.

```powershell
cargo build --manifest-path tooling/native-grid/Cargo.toml --locked --release
$exe = Join-Path $env:CARGO_TARGET_DIR 'release/linked.exe'
& $exe auto crates/replay-renderer/src/demo.osu
& tooling/native-grid/measure.ps1 -Fixtures $manifest -Exe $exe -OutputDirectory $folder -Case mayday
python tooling/native-grid/summarize.py "$folder/mayday"
```

Without CARGO_TARGET_DIR use tooling/native-grid/target. The manifest contains
mayday.chart and serious.chart, and four mayday.cells with skin and (first
three only) replay. Every file record has path and sha256. Skin files are renderer
snapshots. Match the Slint benchmark fixture. Mayday runs 210000–240271 ms
and Serious runs 43500–69996 ms. The main view repeats A at 1122×631
(850×477 on Serious). The grid contains four 960×540 tiles. Each has its own
renderer. The grid covers part of the main view. One clock drives all five
encodes and a single queue submission. The four tiles share a presentation call.

- Use GRID_CPU=1 to bypass GPU initialization. GRID_TEST_LOSS=1 tears down
  the device after 12 GPU frames. Both use the Rust rasterizer and softbuffer.
- GRID_PAUSED_MS writes new main and grid PNGs for one seek in the working
  directory. It reads back the composited playfield only. Never time this mode.
- GRID_UNCAPPED requests automatic non-vsync presentation. It does not measure
  physical frame delivery. Default runs use the surface default.
- GRID_CONTROL enables stdin transport. Pipe newline-delimited sequence number,
  chart milliseconds, rate and end milliseconds from transport.js (see follow.mjs) in a test preview. EOF stops both
  windows. The CLI inputs must already match the selected chart and roster.
  Only four zero-shift slots are supported. Stale clocks stop advancing after
  500 ms, and the receiver clamps at the end of the song. Transit delay between
  sending and receiving the sample is not compensated.
  Never forward arbitrary commands, asset paths, or pixel buffers from the page.

Use a fresh shell for each flag. The measurement script rejects CPU fallback.
CSV GPU rows record frame number, chart time in milliseconds and elapsed
microseconds at encode start, encode end, submission, main present return and
grid present return. Completion callbacks are separate. Process samples cover
this executable only. NVIDIA metrics cover the entire adapter. These timings
exclude audio, HUD, media, Svelte UI and compositor scanout.

`GRID_TEST_MINIMIZE` minimizes the grid after 12 frames, then restores it after 400 ms. Partial rows are excluded from valid paired timing runs.

## Browser experiment

Build web/Cargo.toml for wasm32-unknown-unknown, then use wasm-bindgen 0.2.130
with --target web on web_grid_probe.wasm. Serve the generated files alongside
web/probe.js on loopback. Call start(chartBytes, width, height, backend), then
await draw(chartMilliseconds). The returned backend and error list reveal
downgrades. Use lose() to exercise recovery and close() at teardown. The Auto
probe uses a synthetic hit circle to exercise the segment texture path.
For a private roster test, set GRID_MANIFEST to the same fixture manifest and
optionally GRID_REFERENCES to the directory containing the four pairs of paused
PNGs at 212000, 226959, 230662 and 239950 ms. The test passes verified skin
snapshots and recordings into WASM, then returns per-view SHA-256 and channel
difference statistics. Paused reference checks use the local test controller.
Live presentation uses fresh canvases per attempt. Only software mode uploads raster pixels within the WebView.
Run `node tooling/native-grid/web/check.mjs` from the repository root with
the preview-enabled target/release/osu-toolbox.exe and bindings in web/pkg
(or set GRID_WASM_DIR). Repeat with --software to disable GPU compositing,
rasterization, WebGPU and WebGL in a temporary WebView2 profile. The harness
only serves the static test entry point and bindings on ephemeral loopback.

### Browser GPU pass timings

With GRID_MANIFEST set, set GRID_TIMESTAMPS=1 and run web/check.mjs without
--software. This requires the optional WebGPU timestamp-query feature. Only
the isolated test page intercepts device creation and pass descriptors. The
scalar reference skips the eight-segment loop on cache misses. Both variants
use the same cache policy. The order is scalar, batched, batched, scalar. Each
trial warms 32 draws, then samples 480 chart times from 236000 to 240263.1 ms.
Each sample sums all compute and render pass intervals across five devices.
The pass counts include warmup. Wait for submitted work every 32 draws, then
resolve and read query buffers at the end. Browser timestamps can be quantized.
This excludes host work, upload scheduling, queue waits and presentation.
To compare an older build including its composite passes, point GRID_WASM_DIR
at its generated bindings and run this same harness on both builds.

## Mayday playback and frame pacing

From the repository root, build the current Toolbox and the release
`replay-probe` decoder. Use the private, hash-checked manifests and fresh output
directories outside Git. The second command requires a viewer build that
implements Unlimited playback in both linked windows.

```powershell
node tooling/slint-reference-grid.mjs --current $manifest $media ../mayday-refresh
node tooling/slint-reference-grid.mjs --current $manifest $media ../mayday-unlimited --unlimited
```

The current build loads the WASM skin assets. The original reference directory
argument still selects only the pinned release. Check the executable digest,
actual renderer per tile, 1122 × 631 main and four 960 × 540 grid surfaces.
Use `--solo` on a `--current` run to activate only the main playback window.
The second preview stays idle. In Unlimited mode, `age-p50-ms` and
`age-p95-ms` measure from the sampled replay clock to the completion callback.
These include queue and worker delay and exclude display wait.
Compare `distinct-times-per-s` with completions to detect multiple draws
at the same clock timestamp. The millisecond columns divide the full
measurement window by the completion count or distinct timestamp count.
Check these alongside p99 gaps, age and canvas pacing. A low mean interval
can coexist with older queued frames and occasional long stalls.
`raf-during-worst-gap` counts animation callbacks strictly inside the first
longest completion gap of each trial, including gaps at the window edges.
It tells you whether callbacks continued while completions stalled.
The canvas p99 includes clipped gaps at the start and end of a measurement.
`canvas-over-10-pct` uses only intervals between consecutive canvas updates.
Both canvas metrics report the worst tile for each trial before taking the
median across trials. The CSV includes each tile separately.
Append `--tile-height=455` to either `--current` command for a 1920 × 910
grid with four 960 × 455 surfaces. Both windows play together without audio. Three trials cover each of 212000,
226959, 230662 and 239950 ms. The raw file includes browser callback times,
canvas updates and, for Unlimited, the completion and chart times. See the
[metric definitions](../../docs/development-tools.md#measure).
Capture and paused seeks run after the timing windows.

## Desktop Toolbox and Replay Viewer builds

Install the wasm32-unknown-unknown Rust target and wasm-bindgen CLI 0.2.130.
Set WASM_BINDGEN if the CLI is outside PATH. From the workspace root run
`pnpm build:replay-wasm`. It builds optimized executables for both Tauri hosts
without packaging. Use `--reuse-bindings` only if the Rust source, lockfiles
and generated JS/WASM have not changed. Normal Tauri builds also include these assets. Set OSU_REPLAY_COMPATIBILITY=1
to build without WASM. Plain Vite previews use the compatibility renderer. Keep the generated
web/pkg directory out of Git.

Choose **Renderer → Automatic** (WebGPU first) or **WebGL 2**. The browser renderer uses a transparent offscreen surface
inside each view or worker. It accepts the existing decoded chart, supported replay
frames or Auto, and visual skin files once per binding. Standard, taiko and
mania use object-indexed judgement times from the viewer. Catch also accepts
modded attempts by taking the viewer's converted fruit stream, plate contacts
and difficulty settings. The viewer composites the HUD, standard grades,
taiko lane and drums, mania feedback and catch plate on the same replay clock. No per-frame pixel transfer crosses Tauri IPC. Skin payloads are cloned
across windows and workers. Rebinding each view after a resize can consume
substantial memory. Do not treat the native Vulkan probe as the default viewer.

For Windows smoke checks set GRID_MANIFEST to the private native manifest,
GRID_MODES to a private JSON object with a cases array (Taiko, Catch, Mania 5K,
Mania 7K in that order with id, time, chart, replay and skin), and REPLAY_CHECK
to the replay_check decoder binary. File entries use path and sha256. Use local
NM recordings and exported visual skin dictionaries. Run
`node tooling/native-grid/check-viewer.mjs` from the repository root. Repeat with
`--standalone`, `--eight` (includes generated Auto), `--mixed` (one unsupported slot) and `--software`. This uses
the packaged frontend in isolated preview windows with injected preview messages.
It checks committed bitmaps, visible canvas content and a paused seek after
WebGPU device loss. It does not click through the library, measure refresh rate,
or establish full HUD or cursor parity. Never check in fixture paths or outputs.

Set `--sample-ms=226959` to change the Mayday sample while preserving each
other fixture's timestamp. Add `--focus=mania4` (or the id from your
manifest) to swap that fixture into the main window and first grid cell.
For asymmetric lighting, check the same key press in both windows. The
particle burst should extend in the same direction in Automatic, WebGL 2
and Canvas 2D. Use `--field-mods` to inject Hard Rock and Double
Time with Mirror and Constant Speed on mania. Use `--spinner` to substitute
one synthetic spinner around the standard sample. These variants check
rendering and leave the recorded input coordinates and files untouched.
Use `--hidden` to add HD to each fixture or `--catch-mods` to exercise the accelerated path with Hidden and Hard Rock
added to the catch fixture in memory. Set `REPLAY_PARITY_DIR` to a private
directory to hold the replay times fixed across the three renderer passes and
save paired main and grid screenshots after the visible renderer labels settle.
Use a different directory for each run. The check still exercises a separate
paused seek for device recovery.

For the separate opaque probe set GRID_REFERENCES to native captures from the
same source and inputs (main and grid at 212000, 226959, 230662 and 239950 ms).
The browser roster check requires all five views at each time. It permits at
most three levels of error in any 8-bit channel and mean absolute error at most
0.001 across all RGBA channels. This allows isolated rounding differences while
rejecting shifted geometry, wrong skins and missing views.

## Beam comparison

Build the release decoder with `cargo build --release --locked -p toolbox-slint --bin replay-probe`
and the current Toolbox with `pnpm build:desktop`. From the checkout root use
a fresh output folder outside Git and a shared absolute file path for the
exclusive timing lock.

```powershell
pnpm replay:beam -Manifest $manifest -Media $media -Output $out -Lock $lock -Live -ProfileGpu
```

A simulates a failed Beam startup to measure recovery with four independent workers. B uses one packed worker, at depth two by
default. The task runs ABBA per height. Select `-Height 540` or `-Height 455`
and `-Order AB` for a short comparison. Each run calls
`slint-reference-grid.mjs --current` with `--unlimited`. Use `-Depth 1`,
`-Depth 2` or `-Depth 3` to bound the pending work. The task checks worker
count, composition mode, surface sizes, WebGPU, build hash and fixture identity.

Pass `-Artwork` to verify CSS background art. B uses the application defaults
in both windows. The main and grid recover independently in A.
The default Beam compositor preserves blend order by drawing feedback over
the ready field in the worker. `-Layers` is a diagnostic variant that applies
all feedback on the visible canvas for each refresh. Its worker completions
count GPU playfields only. Compare complete frames using the post-draw
commit series. The displayed FPS counter uses those commits in deferred mode.
`-Solo` adds one main-only run with the first skin.
Run the current reference without `--unlimited` to verify both workers with
one outstanding set per window and refresh-paced sampling. The harness can
override queue depth or composition for diagnostics without storing settings.

`-Continuous` replaces the twelve timed seeks with a single 30.6 s interval
starting near 210000 ms. Run continuous and live checks separately.

`-Live` holds each requested tick on a future clock anchor after timing, at a
nonzero rate, so Unlimited continues to draw. It saves main and four grid canvas PNGs,
an overview, and a commit record at each seek. A final backwards seek exercises
warm caches. B then destroys the active GPU device and checks the independent
worker path. `-ProfileGpu` separately times GPU passes for the four fields on
the grid WebView after capture, using timestamp queries. These timings exclude
the main field, bitmap transfer, HUD, callbacks and presentation.

`comparison.json` reports medians of trial metrics except maxima for worst gaps.
The canvas rate counts complete sets drawn by the window. Age ends at the
completion callback or at the end of the four visible draws. For each grid
commit in the common window, skew compares chart time with the most recent
main canvas commit. Neither window reports physical scanout. The discarded
count excludes superseded ready images. A PNG mismatch requires a decoded
pixel comparison before judging fidelity. The task reports both raw channel
differences and premultiplied differences to account for low-alpha edges.
Keep all raw output private.

### Packaged feedback checks

Build the release hosts with `pnpm build:replay-wasm` and the decoder with
`cargo build --locked -p score-engine --example replay_check`. Use local
digest-verified manifests in the same format as `check-viewer.mjs`.
Keep reference images, captures and player inputs outside Git.

```powershell
& ./tooling/native-grid/validate-viewer.ps1 -Manifest $manifest -Modes $modes -Output $out -Stepmania -Extended -AdditionalMania @($first,$second) -Reference $reference
```

The optional Stepmania case expects the four-key skin's perfect and
marvelous sprites. The two checks sample actual 300 and MAX events. The
reference folder contains the Tauri captures from the matching fixtures.
A changed PNG digest warrants a decoded comparison, including the position
of any dynamic performance overlay. `-Extended` includes the second host,
software fallback, larger and mixed grids, mods, Hidden and spinner cases.
For native evidence pass `-GridOnly -Pump -Short -SnapshotPerformance` to
`tooling/slint-viewer.ps1`. Its two readbacks invalidate timings.

Use `-ExtendedOnly` to rerun the extended checks separately.
`tooling/slint-mode-skins.ps1` accepts `-FeedbackDir $out -Backend vulkan`
to replay the actual event times from the web checks. Each case can set
`webCase` to its corresponding subdirectory name. Without that field the
case ID selects the subdirectory. Native-only control captures still accept
a single time and compare default and supplied skins.
For the matching standard hit sequence, run the following with a fresh
destination. The test compares both native windows on the return sample.

```powershell
& ./tooling/slint-viewer.ps1 -Manifest $manifest -FeedbackDir $out -Output $native -Backend vulkan
```

For the native GPU producer, pass `-GridOnly -Pump -Stream` to
`tooling/slint-viewer.ps1`. Add `-Uncapped` to measure immediate presentation
when supported. The JSON producer entry contains completion observations,
selected samples and synchronous draws. Gaps and render time include host
scheduling and the observation delay of at most two pending submissions.
The Slint main and grid entries measure AfterRendering callbacks, before
presentation. Timing runs use a single exclusive external GPU lease.

## Matched Canvas frames and full HUD

Run `validate-viewer.ps1` with `-Stepmania -Health` and the two extra
mania fixtures. Keep the web and Slint manifests in sync, including
individual replay times. Use `slint-mode-skins.ps1 -CheckFlyingNotes`
with the same feedback directory to sample flights both ways. Return
samples seek forward and then revisit the captured time. The normal
capture pass stays separate from timing. With the five local fixture
aliases and default 1150 × 733 Slint test window, run

```powershell
node tooling/native-grid/compare-stages.mjs $web $modes $standard $newReport
```

The script aligns the playfields at 960 × 540 and checks sample times
and web grades. It compares each host to Canvas, including the fallback
background. Active pixels have a channel above 64 in either image.
The large-error count uses a maximum channel difference above 32.
Inspect mismatches directly. A low mean can hide a missing digit.

In `slint-viewer.ps1` use `-GridOnly -Pump -FullGrid -GpuHud` for the
1920 × 1080 grid with the five replay HUDs. Add `-Stream` for a producer
on its own thread. Use `-StreamDepth 1` to bound it to one pending set,
or use the default of two. `-Mailbox` requests the freshest complete
image on supported surfaces. Check actual present modes in the CSV.
`TOOLBOX_TRACE_SURFACES=1` logs each surface width and microseconds for
acquisition, setup, painting, flush and presentation. Use it only for
diagnostics. The producer excludes player cards, backdrop, controls and
F9. Verify them with a separate `-SnapshotPerformance` run.

### Check the actual native counters against Canvas

Build the two offline checkers inside the checkout. Use an existing
mode fixture manifest outside the checkout. Include 7K and catch as
well as 4K and taiko. These checks use matching NM chart revisions.

```powershell
cargo build --locked -p score-engine --example replay_check
cargo build --locked -p toolbox-slint --example hud_check
node tooling/native-grid/check-mode-hud.mjs $manifest
```

The checker reads the production Canvas judgement prefixes just before
and at event boundaries. It checks up to 8,002 timestamps in reverse
order for each recording, including the manifest timestamp. It compares
displayed accuracy and combo. For catch it also samples input transitions,
counts and the last 28 judgements. It checks the data used by the HUD.
Use screenshots to verify skin layouts and the text actually displayed. Expected values travel through a
bounded pipe. Results identify mismatches by sample index. Add
`-CheckHud` to `tooling/slint-mode-skins.ps1` to run the checker before
capturing real windows. Keep the same-clock visual checks for placement,
sprites, animation and fading.

### Slint Unlimited FPS

Use `tooling/slint-viewer.ps1 -Unlimited -Pump` with the usual Mayday
manifest, media, backend and output arguments. The trace starts with an
isolated profile, presses F8 in the main window, toggles it off and on from
the pop-out when present, then requires a continuous run with completed
sets and FIFO presentation by default. Add `-Uncapped` to test both switches together. Use `-FullGrid -GridOnly -GpuHud` for four
full-resolution tiles with the GPU HUD. `-Stream` starts the producer
directly for profiling. `-Uncapped` separately removes window pacing.

Use `-SlowReplay` to inject a 30 ms delay on the producer thread. Compare
the two window callback rates with actual replay completions. Add `-DelayMs 110`
to check sustained stalls exceeding ten refresh cycles at 144 Hz. Repainting a
prior texture counts as a window callback only. It never counts as a new
replay frame. Keep this test separate from normal timings.
