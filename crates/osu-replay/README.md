# osu-replay

Decode one in-memory replay with `osu_replay::decode` and one UTF-8 difficulty with `osu_replay::beatmap`. Use `decode_with_cancel` and `beatmap_with_cancel` on a background worker to discard superseded work during decoding. The caller verifies the file grant, exact map revision and supported ruleset pairing before joining the results. No media lookup, game access, identity authentication or score simulation occurs here.

## Compatibility

- Both frame and object times are unscaled chart milliseconds. For audio, add `Beatmap.offset`, which is 24 ms for formats 1–4 and zero for 5–14 and 128. Apply the recorded speed once during playback. A present lazer mod list takes precedence over legacy flags, including an empty list. DT, NC, HT and DC accept the recorded constant `speed_change` setting. Variable clock changes, transformations and ruleset conversions require separate playback logic.
- `Replay.frames` contains time, x, y and raw button bits in that order. For mania the x coordinate encodes lane bits. The [legacy decoder](https://github.com/ppy/osu/blob/master/osu.Game/Scoring/Legacy/LegacyScoreDecoder.cs) defines fractional-delta rounding, skip-boundary repairs, startup-marker removal and the handling of backwards frames. Ties retain source order. The terminal seed stays separate.
- `sections` borrows both compressed blocks, including the second length-prefixed block from version 30000001. The default `playback` feature enables decompression. [osu-stable](../osu-stable) depends only on the wire format, preserving its opaque import and export behavior. Existing file limits and historical ID handling apply. Positive IDs serialize as decimal strings to preserve precision.
- [osu-scores](../osu-scores) computes stable accuracy. Lazer accuracy remains unavailable unless explicitly recorded. Preserve the [lazer extension](https://github.com/ppy/osu/blob/master/osu.Game/Scoring/Legacy/LegacyReplaySoloScoreInfo.cs) with its settings, statistics, pauses and unknown fields. The values are untrusted.
- [rosu-map 0.2.1](https://github.com/MaxOhn/rosu-map/tree/333dd2bea78e518d39c20932c828011f21d3305e) parses timing, difficulty and native hit objects. Its section API exposes per-line errors and permits dropping per-node samples immediately. Borrowed curves avoid caching all temporary paths. The adapter restores v128 fractional positions on retained anchors. Each slider has one absolute polyline, tick fractions by distance, a span count and an end time including repeats. Rare spline types or anchors merged by the legacy parser can differ from lazer. The output omits storyboard commands and sample filenames.

## Input limits

| Resource                                   | Bound                                                                                                          |
| ------------------------------------------ | -------------------------------------------------------------------------------------------------------------- |
| Whole replay                               | 64 MiB                                                                                                         |
| Compressed frames, expanded frames         | 16 MiB, 32 MiB                                                                                                 |
| LZMA decoder budget per sequential stream  | 16,384 KiB                                                                                                     |
| Frame tokens                               | 160 bytes each, up to 500,000 frames                                                                           |
| Absolute chart time                        | 6 hours                                                                                                        |
| Compressed and expanded lazer details      | 256 KiB each, 16 JSON levels                                                                                   |
| Beatmap                                    | 8 MiB, 160,000 lines, 64 KiB per line                                                                          |
| Hit objects and chronological timing lines | 40,000 each                                                                                                    |
| Slider                                     | 256 path tokens, 512 spans, 16,384 flattened vertices, 4,096 ticks per span                                    |
| Aggregate geometry                         | 400,000 flattened vertices, 200,000 slider nodes including repeated ticks, 4 million squared path-token counts |

The [parser assessment](../../docs/replay-viewer-design/Plan.md) compares existing replay readers. [lzma-rust2 0.26.1](https://github.com/hasenbanck/lzma-rust2/tree/f43c6864f8909ced7ef5dcb6cf0d9609384339cd) provides a memory-limited, single-threaded reader for the LZMA-Alone streams. Only `std` is enabled. Expansion checks actual bytes independently of the declared size and processes frames in 16 KiB chunks. The package's Apache-2.0 release declares Rust 1.85 and passed the workspace age policy. Its published archive SHA-256 matched Cargo.lock and the embedded source revision matched the assessment. The OSV package query returned no advisory for this release during review. The [upstream memory limit issue](https://github.com/hasenbanck/lzma-rust2/issues/41) covers additional decoders. The selected LZMA reader accepts a KiB limit. This review only covers the selected codec and features.

## Synthetic checks

Run `cargo test --locked -p osu-replay -p osu-stable`. The independent [Python fixture generator](tests/fixtures/generate.py) uses liblzma. The checked-in inputs need no Python installation at test time. Tests exercise all four modes, malformed and truncated streams, bounded work, cancellation, older versions and separately computed timing expectations.

Run `cargo test --locked --release -p osu-replay --test replay -- --ignored --nocapture` for synthetic measurements. In separate Windows release processes, three consecutive decode-and-geometry passes took 0.15–0.31 ms for 5 frames and 40 sliders and 42.2–57.9 ms for 300,000 frames and 8,000 sliders. Sampled peak process working sets were 3,764,224 and 22,011,904 bytes including fixture construction. Repetitive generated inputs exercise expansion and parsing. These times exclude file access, IPC, display and audio. No user files were used.
