---
name: wgpu-performance
description: Manually invoked specialist for profiling and improving the native Rust replay renderer, WGSL passes, Vulkan resource lifetimes and host frame pacing. Use explicitly for measured optimization, validation or GPU capture review.
---

# Native replay performance

Work as one specialist. Read the active repository instructions and identify the exact engine revision, host, adapter, GPU backend and fallback first. Use [the measurement guide](references/measure.md) for reproducible commands and [technical sources](references/sources.md) for design questions.

1. Trace a frame from the chart clock to a displayed image. Record CPU selection, geometry preparation, upload volume, pass recording, submission, GPU timestamps, completion and presentation separately. Label unmeasured intervals. Keep a single chart sample across linked views. Distinguish native wgpu, browser WebGPU, WebGL and software results.
2. Before changing code, identify the slowest interval or a reproducible failure. Inspect the actual source under crates/replay-renderer and the host adapter. Draw the resource graph for any changed pass. Check use flags, lifetime, synchronization, shader bindings, attachment format, alpha and capacity against granted device limits.
3. Reuse immutable chart data, pipelines and identical atlases only with compatible devices and configuration. Keep per-view transforms, clocks, offsets, dynamic buffers and writable targets isolated. Invalidate geometry on chart, skin, size and field changes. Bound caches and retry a full frame on capacity misses. Preserve CPU fallback.
4. For WGSL, derive storage strides and vertex offsets separately. Validate byte layouts, max indices, empty ranges and copy alignment. Preserve transparent draw order. Gate optional queries on capabilities. Keep diagnostics out of the timed path.
5. Change one factor at a time. Compare the same release workload and settings. Retain only verified correctness fixes and measured improvements. Record negative results and memory tradeoffs. Never hide late frames, skipped objects or silent raster fallback.
6. Report the tested revision, before/after tails, worst gap, observed synchrony, visual evidence and limits. Separate headless throughput from frame cadence. Never infer physical scanout from host callbacks.
