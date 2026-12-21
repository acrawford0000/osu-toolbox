# osu! Replay Viewer

**Design review** · [Switch between the three previews](Compare.html) · [A](A.png) · [B](B.png) · [C](C.png)

All three show the same fictional play paused at 01:24.375, 375 ms before the selected estimated miss. The images show the proposed interface. No replay was played to produce them. The next decision is which layout opens by default.

## The decision

| Layout                       | Best for                                                                                              | Trade-off                                             |
| ---------------------------- | ----------------------------------------------------------------------------------------------------- | ----------------------------------------------------- |
| [A · Event inspector](A.png) | Pause before a miss, see what was pressed, jump to the object or loop its approach.                   | The inspector takes some playfield width.             |
| [B · Theater](B.png)         | Watch the entire play with a persistent scrubber, key state, speed and loop controls.                 | Input history and the event list take an extra click. |
| [C · Attempts](C.png)        | Compare how two plays handled the same section. See four seconds of input detail around the playhead. | The playfield is smallest.                            |

**Recommendation** — Open in A. Collapse the inspector for B and open Attempts for C. Keep the same playhead, loop, speed and skin through each change. The selected event can be ahead of or behind the playhead. Both reviewers flagged the ambiguous comparison action in C. The revised design marks the active attempt and gives the second replay a separate picker.

## Implementation order after selection

### 1. Get from a score or file to the correct map

- Add **Watch replay** to Score Explorer beside existing download and export actions. Return to the originating score, with its filters, page and scroll intact. Also accept a dropped or selected local `.osr` and a recent replay in either desktop host. Local playback works offline without a key.
- Reuse the shared score and beatmap index, installation registry, replay aliases and verified cache. Resolve stable and lazer plays by exact map checksum and effective ruleset. Read local bytes through the same checks as export. A score ID is optional for file playback. Avoid library copies, game writes, temporary exports and third-party rendering services.
- If the revision is missing, retain the score summary and offer **Locate beatmap** for a matching `.osu` or `.osz`. Explain a mismatch and keep the original selection. If audio alone is missing, offer silent playback. Handle corrupt, empty, deleted, online-only and unavailable replays separately. Cancel superseded loads and keep a working replay until its replacement is ready.
- Add optional score-link loading and explicit online recovery through Toolbox's shared osu! connection. Show why a replay is unavailable, including access or network errors. Keep imports and downloads separate from watching.

### 2. Decode and replay the recorded inputs

Use the checked `osu_stable::replay` envelope reader and add an API that borrows both compressed sections before the old normalization step. Leave existing Score Explorer import limits and callers intact. Reuse the lookup in `score-engine/src/replays.rs`, `Profile::beatmap_bytes`, `Profile::song_bytes` and the existing Rust map, mods and performance libraries.

| Candidate                                                                                                                                              | Decision                                                                                                                                                                      |
| ------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [lzma-rust2 0.26.1](https://github.com/hasenbanck/lzma-rust2/blob/f43c6864f8909ced7ef5dcb6cf0d9609384339cd/src/lzma_reader.rs)                         | Preferred codec after dependency checks. Rust, Apache-2.0, in-memory reader with a decoder budget. Use the standard library feature only. Toolbox owns the thin frame parser. |
| [rosu-replay 0.3.0](https://github.com/Glubus/rosu-replay/blob/496f81588c3a7b4c88fce5092a6c3277546d79bc/src/unpacker.rs)                               | Useful four-mode reference. Its integer delta parsing can reject older fractional timestamps. Its allocation and native codec choices complicate the memory budget.           |
| [osu-parse](https://github.com/Ohdmire/osu-parse/blob/master/src/replay.rs) and [osr-rs](https://docs.rs/crate/osr-rs/0.1.1/source/src/compression.rs) | Reviewed versions eagerly expand compressed data without the separate output limits needed here.                                                                              |

The aim is compatibility and bounded memory. No throughput winner has been measured. Check the final lockfile and dependency age before adoption. Budget decoder memory in KiB and independently cap compressed and expanded bytes, token lengths, frame count, duration, JSON size and nested map work. Stream into compact indexed data, reject non-finite values and arithmetic overflow and support cancellation. Keep the core portable and file authority in the host.

Use [lazer's legacy decoder](https://github.com/ppy/osu/blob/master/osu.Game/Scoring/Legacy/LegacyScoreDecoder.cs) as the compatibility reference. Cover fractional and signed deltas, startup markers, identical timestamps in source order, historic timing offsets and score IDs, the terminal random seed and the second lazer block with mods, settings, pauses and statistics. Preserve unknown values and explain unsupported behavior.

| Mode         | Playback evidence to verify                                                                                      |
| ------------ | ---------------------------------------------------------------------------------------------------------------- |
| osu!standard | Cursor path, mouse and keyboard identity, circles, slider paths, repeats, ticks, spinners, stacks and transforms |
| osu!taiko    | Left and right centre and rim hits, rolls, large notes and spinners                                              |
| osu!catch    | Catcher movement, dash, fruit, droplets and direction changes                                                    |
| osu!mania    | Lane masks, column count, chords, holds, releases, scroll changes and key layout                                 |

Test conversions separately. Cover recorded speed and difficulty changes, mirrored axes, Hidden and Flashlight. Disable unsupported analysis with a reason. Preserve the raw input view.

### 3. Make every seek repeatable

- Use one map-time axis for the playfield, audio, waveform, inputs, events and comparisons. Apply recorded clock changes once and keep viewer speed independent. Use a monotonic fallback for silent playback. Coordinate audio ownership with the shared music player, preserving its queue and position.
- Drag forwards or backwards while paused or playing. Preview the target during a drag and restore the prior playback state on release. Suppress hitsound bursts during seeks. Include play, pause, restart, skip intro, jump to time, previous and next recorded frame, keyboard seeking, configurable rate, full screen, A–B loop, clear loop and local time bookmarks. Keep failed plays and the final frame inspectable.
- Binary search the indexed timeline. Restore active sliders, holds, inputs, trails and effects from checkpoints. Draw only visible objects. Keep per-frame work local to the renderer, with bounded data transfer and a small cache. Test that seeking and forward playback agree at the same time independently of display refresh.
- Follow [reports on scrubbing noise](https://github.com/ppy/osu/issues/35766), [frame-dependent slider tracking](https://github.com/ppy/osu/issues/34016) and [focus after closing replay settings](https://github.com/ppy/osu/pull/38898) when writing regression tests.

### 4. Switch skins and inspect a play

- Supply an original, readable default and alternate skin. Import user-selected stable skin folders and exported `.osk` archives. Read [skin.ini](https://osu.ppy.sh/wiki/en/Skinning/skin.ini), support case-insensitive names, high-resolution sprites, cursor/trails, slider parts, sounds and mode-specific assets including mania lanes and hold notes. Keep per-mode preferences, preview, reset and explain per-asset fallbacks. Investigate [native lazer storage](https://github.com/ppy/osu/discussions/29697) separately using validated fixtures.
- Bound entry counts, expanded bytes, image dimensions, animation frames and audio decode. Reject escaping paths and links. Swap a prepared skin at the current time, leaving the previous one active if loading fails. Separate music, hitsounds, background dim, trails, playfield scale and viewer-only visibility overrides. Keep the recorded mods visible.
- Show recorded final totals and inputs separately from reconstructed misses, slider breaks, hit errors and unstable rate. Offer event filtering, previous and next miss, configurable lead-in, an input timeline and a loop around an event. Explain unavailable data. Avoid certainty about individual judgements or cheating. Compare with [Rewind](https://github.com/abstrakt8/rewind/releases/tag/v0.2.2) and [osu! replay analysis requests](https://github.com/ppy/osu/discussions/31558).

### 5. Compare, revisit and share

- Switch attempts on the same map without losing map time. Choose a second eligible replay by exact revision and effective ruleset. Synchronize both views on map time, show rate differences and mark where a failed attempt ends. Give incompatible attempts an explanation. Use [replayviewer-js](https://github.com/daladal/replayviewer-js) as a comparison reference and keep skin and asset licensing separate.
- Add local notes and bookmark navigation, then selected-loop clip and video export with cancellation, local destination selection, privacy controls and no automatic uploads. Evaluate optional aim and tapping overlays against known inputs. Keep low-confidence analysis clearly identified.

## Toolbox integration and acceptance

Use the shared AppShell, rail, back navigation, settings, theme, player, page header, selects, buttons, media rows and state views. Extract the accessible time range from the shared audio controls. Compose timeline markers with the range and keep the event list keyboard accessible. Restore focus after drawers and full screen. Scope shortcuts to the active viewer. Scrubs and skin changes must leave navigation history alone. Stack panels and wrap controls on small windows, preserving difficulty and time.

| Check            | Evidence required before calling the viewer ready                                                                                                                                                                      |
| ---------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Compatibility    | Known-output synthetic stable and lazer replays for all four modes, including valid extensions, long holds and malformed or oversized payloads. Keep private library data out of tests.                                |
| Playback         | Random seeks versus uninterrupted playback, repeated drag and loop tests, drift after rate changes, end and failure states, missing audio, skin switches under load, stable memory over repeated opens.                |
| Performance      | Release measurements of time to first frame, peak memory, seek latency distribution, frame times and audio drift on identical short and dense long fixtures. Include cold and warm loads.                              |
| Desktop workflow | Open from file and Score Explorer, switch skins, inspect a miss, compare, restore music, use mouse Back. Exercise embedded and standalone hosts, compact windows, zoom, long names, keyboard focus and reduced motion. |
| Review           | Recheck Rust dependencies and imported code, run workspace verification, compare screenshots with the selected design and have project review exercise the normal user path.                                           |

**Status** — Parser research, component mapping and static visual review are complete. Implementation, native playback, cross-platform support, skin compatibility, analysis accuracy and performance measurements await the layout choice.
