# Replay measurement guide

Use the port worktree and its shared target through `pnpm slint`. Use unique output folders outside Git. Use the current private fixture manifests, verify the SHA-256 checks in each runner, and serialize builds, desktop runs and other host timings.

## Release baseline

```powershell
pnpm slint probe
pwsh -File tooling/slint-stages.ps1 -Manifest ../fixtures.json -Output ../stages-run -Exe target/release/replay-probe.exe
pnpm slint build
pwsh -File tooling/slint-viewer.ps1 -Manifest ../fixtures.json -Media ../media-fixtures.json -Pump -EndMs 240271 -Trials 3 -Output ../mayday-run
pwsh -File tooling/slint-viewer.ps1 -Manifest ../fixtures.json -Case serious -Pump -EndMs 69996 -Trials 3 -Output ../auto-run
python tooling/slint-trace-report.py ../mayday-run ../auto-run
pnpm slint gpu-test
```

Resolve the executable against CARGO_TARGET_DIR if overridden. Run the headless step only when the stage probe is integrated and timestamps are supported. Inspect the runner's recorded configuration. Queue callbacks include polling delay. Encoder timestamps can exclude upload work scheduled before submission.

Test Mayday [2B] with the original three recordings plus Auto, all four skins, background, offsets and cursor settings. Use 1122×631 main and four 960×540 targets. Serious Auto uses 850×477 main. Record actual surface sizes, placement, refresh rate, vsync, overlap and system load. Keep the two hosts on the same renderer tree. Keep the optimized released host baseline separate. For repeated trials rotate order and compare trial medians, p95, p99, worst and over-budget counts against 1000/refresh Hz. Distinguish a shared grid callback from per-view GPU timings.

## Correctness and diagnosis

- Seek to 212000, 226959, 230662, 238905 and 239950 ms. Compare paused raw targets and composed windows separately. Include stable and lazer transforms, distinct skins, Auto, all modes, resize, replacement, backward seek and repeated teardown. Verify score, judgments, audio alignment, layers and pixel diffs.
- The native pass consumes a 44-byte instance stream and 16-byte slider segment records. Every view writes its own RGBA8 target. The host submits a complete batch before any renderer is reused. Confirm these assumptions against the checked-out source before using them.
- If RenderDoc is available, capture only a local test build, with recording consent and private fixtures kept local. Check resource and event labels, draw dimensions, instance count, blend factors and the last writer of an incorrect pixel. Compare the intermediate texture against the host composite. Keep captures separate from measured trials. Never inject into the running game.
- Without a debugger, use a test-only texture copy with padded rows, map after submission, compare unpadded RGBA and test restoration after resize. No readback in ordinary playback. Record unavailable evidence explicitly.
