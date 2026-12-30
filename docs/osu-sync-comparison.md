# Beatmap Sync performance comparison

[Beatmap Sync](../TODO.md#beatmap-sync) is a proposed Toolbox view for comparing stable and lazer libraries. [osu-sync at 9828262](https://github.com/Finesssee/osu-sync/tree/98282627d8495d4703c6fefcf26b9b34dd732cf6) provides the reference workflow. Reuse [the Toolbox catalog](beatmap-catalog.md) to plan transfers from already indexed revisions. Open archives only for sets that need transferring.

## Shipped writer and tournament export path

Toolbox now exposes [`score_engine::write_osz`](../crates/score-engine/src/osz.rs) and [`tournament::PoolSets`](../crates/score-engine/src/tournament/sets.rs). Both desktop hosts add verified members directly to a temporary archive for each set, then stream the finished files to the destination. Shared media is stored once. The downloader uses the same stored ZIP encoder.

A separate release-mode check compared the new code with the previous approach on this machine. Times are milliseconds per operation, with the median of ten batches and alternating order after warming both paths.

| Workload                                                                                  | Prior approach | Shared encoder |
| ----------------------------------------------------------------------------------------- | -------------: | -------------: |
| Store the same 16 members used below and close the output file                            |          12.71 |           4.68 |
| Build a player ZIP containing two selected sibling difficulties and one shared 8 MiB song |          50.36 |          24.74 |

The first test ran ten operations per batch. The second ran three, using two synthetic charts in one set and an in-memory asset snapshot. It compared the previous per-difficulty packing, reopening and merging loop with `PoolSets`, including member validation, temporary files and the enclosing ZIP. Both paths used the same chart selector. The comparison excluded input discovery, the CSV and collection, syncing and publishing. All decoded member names and bytes matched. This measures packaging only. Do not extrapolate to the time for a full sync.

## Initial results before the shared encoder

Median milliseconds per operation across 16 runs. Parentheses show the smallest and largest batch averages. Lower is faster.

| Operation                   |               osu-sync |                Toolbox |
| --------------------------- | ---------------------: | ---------------------: |
| Parse one `.osu`            |    1.667 (1.507–2.201) |    0.848 (0.790–1.003) |
| Read stable `collection.db` |  10.979 (9.364–14.523) |    6.449 (5.874–7.440) |
| Read stored `.osz`          |   9.887 (8.482–12.667) |   9.635 (8.536–12.442) |
| Read deflated `.osz`        | 11.631 (10.286–13.689) | 11.168 (10.244–13.488) |
| Write stored `.osz`         |    4.358 (3.564–5.840) | 10.845 (10.017–12.700) |

**Keep the existing readers.** Toolbox took about half the time for the beatmap parse and 41% less time for the collection read. The archive read ranges overlap. The small differences in their medians give little reason to change the bounded opener.

**Stream bulk exports to a file.** The osu-sync writer took about 60% less time. An extra experiment held the Toolbox ZIP version and inputs fixed, changing the output from a growable byte buffer to a file. In the second eight runs this cut the median from 11.009 to 3.836 ms. All three writers produced 9,264,507-byte archives with the same member names and contents. The files were checked after decoding.

For Beatmap Sync, write to a temporary file in the destination folder, validate the result and publish only on success. Keep cancellation and failed-write cleanup in the design. The direct-file experiment did not time those steps. The original measurements predate the [shared encoder](../BACKEND.md#building-osz-archives).

## What the probes measure

The release probes isolate five operations on identical synthetic inputs. They omit directory scans, duplicate resolution, media hashing, database updates, network activity and client import. No player files were used. The local Toolbox checkout was based on `2cc002f` with working-tree changes.

- **Beatmap decode.** Pass the same in-memory v14 map with 4,000 circles to [osu-sync’s parser dependency](https://github.com/Finesssee/osu-sync/blob/98282627d8495d4703c6fefcf26b9b34dd732cf6/crates/osu-sync-core/src/parser/osu_file.rs) (`rosu-map` 0.2.1) and [Toolbox’s stable score importer](../crates/score-engine/src/library.rs) (`rosu-pp` 4.0.1). Check object count. Their output models differ. The separate lazer calculator is outside this comparison. No difficulty calculation is timed.
- **Stable collection decode.** Read a 3,402,008-byte `collection.db` with 100 lists and 1,000 members each. Call [StableCollectionReader::read](https://github.com/Finesssee/osu-sync/blob/98282627d8495d4703c6fefcf26b9b34dd732cf6/crates/osu-sync-core/src/collection/stable_reader.rs) and [osu_stable::collections](../crates/osu-stable/src/collections.rs). Check 100,000 references. osu-sync keeps strings. Toolbox validates and packs each digest into 16 bytes.
- **Archive decode.** Open a ZIP file, check member paths and read every member into memory. Compare [osu-sync’s ZipArchive path](https://github.com/Finesssee/osu-sync/blob/98282627d8495d4703c6fefcf26b9b34dd732cf6/crates/osu-sync-core/src/parser/osz.rs) with [Toolbox’s bounded opener](../crates/score-engine/src/archive.rs). Each input contains eight maps and eight 1 MiB pseudorandom assets, totalling 9,262,981 bytes. Test stored and deflated versions separately.
- **Archive encode.** Reproduce the ZIP assembly loops from [create_osz_from_set](https://github.com/Finesssee/osu-sync/blob/98282627d8495d4703c6fefcf26b9b34dd732cf6/crates/osu-sync-core/src/parser/osz.rs) and [the original Toolbox tournament packager](https://github.com/acrawford0000/osu-toolbox/blob/2cc002f/crates/score-engine/src/tournament/package.rs) on the same preloaded members. Both use Stored. osu-sync writes directly to a file. Toolbox assembles a byte buffer and the probe writes it to disk. Verify all names and decompressed bytes after writing. Neither forces a disk flush. This measures packaging, without compression or the tournament metadata transforms.

## Method

Windows, Ryzen 7 5800XT, Rust 1.100.1, release mode. Use `zip` 2.4.2 and 2.6.1 respectively with Deflate enabled. Generate inputs with Python 3.13 and seed 91. Run two series of eight paired launches, alternating which executable starts first. The second series adds a direct-file experiment after the Toolbox timings. For each operation warm up twice, then time batches of 150 map parses, 12 collection reads, 12 stored reads, 10 deflated reads or 10 archive writes. Report the median batch time per operation with a warm filesystem cache.

These are local component timings. Compare a real transfer separately, including cold and warm caches, many small files, large media, peak memory and interrupted writes before changing the shipping path.
