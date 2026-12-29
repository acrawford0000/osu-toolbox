# Desktop presentation extension

This directory contains the i-slint-renderer-femtovg 1.19.1 crate from crates.io.
The original archive SHA-256 is 3f4efddbd0a02cc8f0ea1b9bb308e3ec7fe2feefdcf1bc43fb17d450e8285573.
The normalized manifest, source, licenses, readme and tests are included.
Only wgpu.rs has local code changes. The application uses a Cargo patch to keep
the same Slint renderer for all desktop windows. No change to the Cargo registry
or shared playfield library is required.

Use FIFO by default. On the replay UI thread only, request Immediate or Mailbox
during active uncapped playback. Use the capabilities of each surface and fall
back to FIFO. Configure before acquiring the next frame and preserve the choice
on resize. Read current_present_mode inside the rendering notifier only.

The optional desktop replay producer shares the UI queue. Use
`offscreen_batch` for the worker’s encode and submit sequence, including
cache fills. It excludes concurrent
`surface.configure` during startup, mode changes, recovery, transparency
changes and resize. Keep completion waits outside that lock.
Retest the FIFO to uncapped transition on both linked windows.

On a Slint update, check for upstream presentation control before porting this
change. Compare the original crate with this directory, retest both windows
on Vulkan and DX12, and keep the software renderer independent of the switch.

The Toolbox project modified `wgpu.rs` on 2026-12-28 and 2026-12-29. The [release sources](https://github.com/acrawford0000/osu-toolbox/tags) include the complete changes.

The experimental viewer also requests Mailbox with FIFO fallback and
uses an observation-only rendering notifier. Only that notifier can skip
the initial flush before invoking the callback. It never draws into the
surface. Optional TOOLBOX_TRACE_SURFACES logs item rendering separately
from submission and presentation. Recheck lib.rs and wgpu.rs on upgrades.

Toolbox also opts into premultiplied alpha for imported wgpu replay
textures on the UI thread (images.rs). Sprite compositing into a transparent
target has already multiplied the channels by opacity. Keep the default
straight-alpha convention for other users. Recheck the import convention
when adding other texture sources or updating the vendored renderer.
