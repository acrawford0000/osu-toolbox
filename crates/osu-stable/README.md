# osu-stable

Read-only adapter for the legacy binary formats used by [Score Explorer d4c00c2](https://github.com/acrawford0000/osu-score-explorer/tree/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c/src-tauri/src). Use `scores(&bytes)` for `scores.db`, `catalog(path)` or `catalog_bytes(&bytes)` for `osu!.db` and `replay(&bytes)` for a single `.osr`. Supply bytes from an explicitly selected source via `osu_media::read_file` with the corresponding `MAX_*_BYTES` limit. Resolve any paths in decoded metadata separately.

Use `replay_sections(&bytes)` to borrow both compressed blocks before normalization. It checks the versioned extension length. The older `replay` entry point retains opaque extension handling. Both delegate to the shared binary reader in [osu-replay](../osu-replay), which provides separate bounded decompression through its playback feature.

For `collection.db`, use `collections(path)` or `collections_bytes(&bytes)`. Each list keeps the order and duplicates of its valid MD5s. The one-byte null marker increments `Collection::empty_slots` and consumes the membership budget. An explicit empty string, malformed hash or incomplete list invalidates the snapshot.

## Format and dependency review

[osu-db 0.2.1](https://docs.rs/osu-db/0.2.1/osu_db/) is the published build of [4cc3b83](https://github.com/kovaxis/osu-db/tree/4cc3b836e1ee0e29eeadc7acad6e38824dd67243), matching the pinned Explorer parser. The crate uses the Unlicense. The newer 0.3 series and alternative readers would introduce a different implementation without matching this pinned revision. Re-evaluate updates against the same fixtures. Keep default features disabled across the workspace. Enabling compression through another dependency would allow automatic replay decompression.

The dependency trusts declared counts for vector allocations, shifts variable string lengths without a width check and accepts trailing bytes. This adapter checks the complete layout before calling the pinned decoder. Most inputs are borrowed. Short legacy IDs and extra embedded Target Practice fields can require a normalized scratch copy. Callers must keep the original replay for export.

- [Legacy databases](https://github.com/ppy/osu/wiki/Legacy-database-file-structure) use the 20140609 difficulty and star-rating transition, 20191106 entry-size change and 20250107 switch to float star values. The score container determines embedded online ID width. A modern database can include plays from older builds.
- [Legacy replays](https://github.com/ppy/osu/blob/master/osu.Game/Scoring/Legacy/LegacyScoreDecoder.cs) may omit the online ID before 20121008 or store a 32-bit ID before 20140721. Re-exported 64-bit IDs are also accepted. Target Practice may have an extra double. The adapter rejects unknown stable trailing bytes. For version 30000001 and later, any extension is opaque within the file cap to preserve upstream lazer export behavior.
- Frame payloads and lazer extensions are neither decompressed nor authenticated. Treat filenames, metadata, hashes and IDs as untrusted. The adapter rejects contradictory group and score hashes but does not verify beatmap contents, determine ownership, validate gameplay or open any paths stored inside these files.

## Bounds

| Input            | Limit                                                                                 |
| ---------------- | ------------------------------------------------------------------------------------- |
| `collection.db`  | 128 MiB, 50,000 lists, 2,000,000 total slots including nulls, 16 MiB of names         |
| `scores.db`      | 256 MiB, 500,000 groups, 1,000,000 scores in total                                    |
| `osu!.db`        | 512 MiB, 500,000 maps, 65,536 ratings per mode per map, 100,000 timing points per map |
| `.osr`           | 64 MiB including all extensions                                                       |
| Strings          | 1 MiB UTF-8 each, 128 bytes per hash                                                  |
| Decoded elements | 768 MiB per file charged for strings, vector elements and raw frames                  |

The decoded element budget excludes allocator overhead, spare capacity, the input file and scratch storage. Run parsing on a bounded background worker. Each call is synchronous.

## Synthetic verification

`cargo test --locked -p osu-stable` covers version boundaries, malformed counts, string encodings, truncation, links, limits and round trips. Run `cargo test --locked --release -p osu-stable --test scores -- --ignored --nocapture` for the parser measurement. Three fresh release processes on Windows parsed the same 10,005,704-byte, 52,113-play synthetic input in 21.57–21.89 ms. The largest sampled process peak working set was 36,880,384 bytes, including fixture construction. Timing excludes file I/O and subsequent import, calculation and indexing. No user files were used.
