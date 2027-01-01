# Find and reuse a backend capability

For playfield rendering use [replay-renderer](crates/replay-renderer/README.md). The host owns surfaces, controls and presentation. The [isolated Tauri harness](tooling/native-grid/README.md) exercises the GPU and CPU APIs without changing the shipped viewer.

Before a Rust plan, implementation, migration or resumed change, search by **job and data shape**. For a collection manager, search for beatmap, metadata, hash, collection, paths and audio before writing a parser.

```sh
pnpm capability
pnpm capability beatmap
pnpm capability "stable"
git grep -n -E 'Beatmap|from_bytes|map_hash' -- crates apps/desktop
cargo tree --locked --workspace -d
```

`REGISTERED` gives a workspace API, owning crate, layer and path from [Cargo metadata](https://doc.rust-lang.org/cargo/commands/cargo-metadata.html). Open its exports, tests and callers, and compile an example before relying on it. `REVIEW ONLY` points to upstream behavior or an external candidate in [the extraction map](docs/extraction.json). These are leads and may overlap a partially migrated API. They are neither installed dependencies nor verified implementations.

## Decision rule

Use `ReplayScope.order` to sort filtered recordings across both sources before paging. [Replay search](docs/replay-viewer.md) covers calculator validation and inventory changes. For runtime diagnostics use the [main host sampler](docs/performance.md). Its process counters have a different scope from per-window rendering measurements.

For replay details, reuse `Profile::search_scoped_replays` for the current score projection and `Profile::replay_player` for account evidence. Never infer identity from an alias alone. Use `score_engine::player_flag` with the shared app directory for local flag reads, overrides, links and explicit public refresh. See the [replay guide](docs/replay-viewer.md#player-flags).

1. Reuse an existing API. If it lacks a behavior, extend its owner and test all affected consumers. Keep client-specific differences behind adapters. Search tests and the exact input type even when names differ.
2. If a gap remains, check the pinned upstream [Score Explorer source](https://github.com/acrawford0000/osu-score-explorer/tree/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c/src-tauri/src), then search GitHub, crates.io and docs.rs for an existing implementation. Follow the canonical repository, inspect the selected release, maintenance, tests, open data-loss or performance issues, license, notices, MSRV, platform support, enabled features and [RustSec advisories](https://rustsec.org/). Verify that the published artifact matches the code reviewed. Respect any user research limits.
3. Test the smallest non-writing example against known-good, empty, malformed, truncated and oversized synthetic inputs. Measure release-mode time and peak memory on identical inputs. Record the API, version or revision, evidence, alternatives and gap in the issue or PR. Prefer a maintained dependency with a thin typed adapter. Write a new parser only after documenting why available options fail.
4. Apply the local Rust skill to every imported or adapted file. Report findings by rule ID. Review the minimum code and its tests, preserve notices and pin Git revisions. Do not paste a desktop application into a shared crate.

## Shared local beatmaps

Run `pnpm capability beatmap-catalog` before planning a new app that needs installed maps. Reuse [the shared catalog](docs/beatmap-catalog.md) for metadata, exact revisions, collection filters, songs and difficulty. Use the [shared history](docs/shared-score-storage.md) for imported scores and coordinate background jobs with its writer lease. Add a missing lookup to this boundary when needed. Do not create an app-specific map index or rescan on open.

### Offline Japanese title readings

Run `pnpm capability title-reading`. [osu_scores::title_reading](crates/osu-scores/src/readings.rs) uses the optional `readings` feature. [score-engine](crates/score-engine/src/readings.rs) supplies a bounded in-memory cache and a connection-local SQLite function for existing catalogs. Keep the original title and supplied Latin title separate from the estimate. Never use an estimate for identity, ordering, writes or export. See [search semantics](docs/search.md#japanese-song-titles).

The existing Score Explorer name selector can only choose a supplied spelling. The pinned [kakasi 0.1.0 release](https://docs.rs/crate/kakasi/0.1.0/source/) embeds a Japanese dictionary and converts kana and kanji offline. Cargo.lock pins the published archive. The port lists no minimum Rust version. Its compiled dictionary is about 1.4 MB. [Kuromoji.js](https://github.com/takuyaa/kuromoji.js) needs a separate dictionary loader and [IPADIC notices](https://github.com/takuyaa/kuromoji.js/blob/master/NOTICE.md). A morphological analyzer such as [Lindera](https://github.com/lindera/lindera) remains worth comparing for ambiguous words and name boundaries. Neither is required at runtime.

Keep the [port and dictionary notices](THIRD_PARTY_NOTICES.md) and corresponding source. The [port](https://github.com/Theta-Dev/kakasi#license) credits pykakasi and original KAKASI. The [original distribution](https://deb.debian.org/debian/pool/main/k/kakasi/kakasi_2.3.6.orig.tar.xz) permits GPL version 2 or later. Before packaging, check that the matching dictionary sources and generator are available with the distribution. Release timing, peak memory and cold searches beyond the cache budget still need measurement.

## Building .osz archives

Use [`score_engine::write_osz`](crates/score-engine/src/osz.rs) with a fresh seekable staging file and borrowed pairs of names and byte slices. Pass safe relative names with forward slashes. The caller validates content and bounds, checks the destination grant, syncs when needed and publishes without overwriting. Discard a failed staging file.

For a tournament use [`tournament::PoolSets`](crates/score-engine/src/tournament/sets.rs) to merge exact sibling difficulties. Stream the returned files into the destination. The byte-returning APIs remain available for callers that need a single archive in memory. See [the comparison](docs/osu-sync-comparison.md) and [export tests](crates/score-engine/tests/tournament.rs).

## Shipped examples

- [osu-replay](crates/osu-replay/README.md) owns bounded replay decoding and timed object geometry. Use `osu_replay::decode` and `osu_replay::beatmap` for local bytes, and `Profile::replay_bytes` for a verified local score. Use `verifier_core::valid_skin_sample` and `verifier_core::waveform` for bounded audio decoding. The desktop picker and archive grants live in `score-bridge`. See [Replay Viewer](docs/replay-viewer.md).
- Use `verifier_core::skin_sound_wave` to decode a skin sample when the webview cannot play its encoding. The portable adapter shares the existing Symphonia decode path, enables Microsoft and IMA ADPCM for WAV samples and uses pinned [oxideav-gsm 0.0.10](https://docs.rs/oxideav-gsm/0.0.10/oxideav_gsm/) for GSM WAV49. WAV format 0x674f uses the same bounded Ogg reader on the RIFF data chunk. Zero-sample FFmpeg Vorbis and Info-only MP3 retain explicit mute overrides after checking the complete frame or page layout, bounds, and metadata. See the [Vorbis comment specification](https://xiph.org/vorbis/doc/v-comment.html) and [FFmpeg MP3 writer](https://ffmpeg.org/doxygen/trunk/mp3enc_8c_source.html). The two skin apps supply sound bytes through `viewer_skin_sound`, with input, decoded size, duration and packet limits. There are no paths in this command. Studio caps each source at 16 MiB, post-Web Audio audition at 120 seconds and 11,520,000 PCM values, and edited PCM16 WAV output at a separate 16 MiB. The exported draft retains original file contents unless the user applies a sound edit.
- Reuse `Profile::search_replays`, `refresh_replay_search` and `open_replay_result` for installed history and exported files. Match the selected client when opening a result. Reuse the [installed skin bridge](packages/score-bridge/src/managed/skins/installed.rs) for discovery and the [skin loader](packages/score-bridge/src/managed/skins.rs) for local, dropped and native lazer gameplay assets. Pass opaque IDs or one-use grants over IPC.

- Search `pnpm capability score` or `pnpm capability accuracy`. [osu-scores](crates/osu-scores) owns numeric rulesets, hit counts and stable accuracy. A missing lazer accuracy stays unavailable.
- For native difficulty and performance, use [osu_scores::native::Chart](crates/osu-scores/src/native.rs) with the `native` feature. The [score adapter](crates/score-engine/src/calculators.rs) owns mod settings, checked fallback and cache reuse. See [calculator policy](docs/score-explorer-backend.md#lazer-calculator) before changing a pin or calculation input.
- [score-cache](crates/score-cache) is an isolated test and benchmarking adapter for closed score databases. It is excluded from the desktop apps. It does not parse osu! game databases. For raw formats, use the adapters below.
- [osu-stable](crates/osu-stable) reads scores.db, osu!.db and .osr with checked input lengths and counts. [osu-lazer](crates/osu-lazer) reads scores, media, replays and collections directly from a verified, private Realm snapshot. Node is confined to [developer comparisons](runtime/lazer). These are independent of Score Explorer.
- Share installation grants through [FolderRegistry::open](crates/score-engine/src/installations.rs) and [the desktop bridge](packages/score-bridge/src/managed.rs). Use `score_engine::discover` for known locations, explicit confirmation for each result and native pickers for other paths. Reuse `osu_media::selected_directory` only at selection and check stored destinations with `pinned_directory`. Never accept roots from web content or traverse a user's drives.
- [osu-media](crates/osu-media) owns confined paths, bounded reads, .osu metadata, revision hashes and media references. Use it first when planning a collection manager.
- [Gameplay tags](docs/gameplay-tags.md) use `score_engine::Profile::{cached_pattern_tags, pattern_tags}` for shared revision lookup, community labels, model caching and cancellation. For a single verified native difficulty use `osu_patterns::predict`. Run `pnpm capability gameplay` first.
- [Collections and music](docs/music.md) use `osu_stable::collections` and `osu_lazer::collections`. For full imports, share the snapshot with `osu_lazer::media_and_collections`. Reuse `score_engine::Profile::{refresh_collections, collections, collection_members, refresh_music, songs, song_bytes}`. Run `pnpm capability shuffle` before changing queue lookup. No app should ingest an entire library to play a song.
- [score-engine](crates/score-engine) owns the managed profile and upload-free local scan. Use [the import guide](docs/score-explorer-backend.md) before adding consumers. Calculator keys and versions are shared with the closed-cache reader in osu-scores.
- [score-bridge](packages/score-bridge) connects both native windows to the managed profile. See the [shared score history contract](docs/shared-score-storage.md) before changing profile ownership. It owns native selection, scan and calculation controls, bounded snapshots, local media and replay exports. See [the workflow, benchmarks and limits](docs/score-explorer.md).
- Run `pnpm capability osu-api` before adding online work. [osu-api](crates/osu-api) owns authentication, rate limiting, beatmap lookup and replay requests. [api-bridge](packages/api-bridge) owns the shared connection UI and IPC. Follow [the connection contract](docs/shared-api.md) for every host.

- For player histories, run `pnpm capability chart`. Reuse [chart-engine](crates/chart-engine) for the roster and comparison cache, [chart-data](crates/chart-data) for metrics and nearest observations, [osu-track](crates/osu-track) for history and [osu-api](crates/osu-api) for player profiles. See [the port and fixtures](docs/osu-chart.md).

## Register the owner

Each reusable capability has one stable ID. Register a library description, a real import path for each ID and searchable aliases in the owner’s manifest. See [osu-source](crates/osu-source/Cargo.toml). Include a compiling doc example, tests and callers. Update the extraction map when behavior moves. Record format versions and unsupported operations.

| Layer    | May depend on          | Responsibility                                                                      |
| -------- | ---------------------- | ----------------------------------------------------------------------------------- |
| portable | portable               | Types, parsing bytes, transformations, scoring and validation                       |
| adapter  | portable, adapter      | Native file discovery, databases, media devices and network boundaries              |
| ipc      | portable, adapter      | Shared Tauri commands, response budgets and cancellation for a feature in two hosts |
| desktop  | portable, adapter, ipc | Thin window, command registration and permission wiring                             |

The workspace checks reject unclassified crates, duplicate IDs, malformed API paths, illegal local dependency edges and known misplaced dependencies. The check includes declared optional, target-specific, build and dev edges. Every portable library is checked with all features for `wasm32-unknown-unknown`. Keep portable feature combinations additive. Use `cargo tree --locked -e features --target all` for transitive review. A compile check does not demonstrate working filesystem access or browser execution. Review source and exercise real runtimes for shipped features.

## Safety and performance

- Keep stable databases and lazer Realm adapters separate. Read only explicitly selected inputs. Never run an upstream scan or mutating cache initializer to inspect user data. Independently check file identity, containment, regular-file type, links, changed sources and deletion races. Use OS paths, avoid lossy identity keys and test Windows junctions and Unix symlinks.
- Cap bytes, nesting, declared strings, record counts, decompressed sizes and aggregate work before allocation. Validate mode, timestamps, checksums, IDs, field ranges and arithmetic. Reject ambiguous joins and preserve provenance. No paths, credentials, replay bytes or score histories in logs.
- Keep computation off the UI thread. Bound workers, queues, response sizes and memory. Provide progress, cancel, stale-result rejection and safe retry. Release resources and preserve the last valid data on failure. For future writes require a preview, explicit consent, atomic replacement, backups and tested recovery.
- Benchmark cold, unchanged and changed imports, indexed lookups, first useful view and repeated queries in release builds. Track latency, peak memory and recalculation count on equal inputs. Verify semantic parity before optimizing. Reuse parsed maps and calculated difficulty only with matching revision, mode, mods, rules and calculator version. Separate metadata reads from decoding large media.

## Review precedents

[crates.io](https://github.com/rust-lang/crates.io/blob/main/AGENTS.md) maps its Rust and Svelte workspace for contributors. [Fallow](https://github.com/fallow-rs/fallow/blob/main/docs/architecture-invariants.md) pairs metadata checks with source checks. [OpenAI's engineering guidance](https://openai.com/index/harness-engineering/) explains why repeatable architectural constraints belong in tools. Review remains responsible for semantic duplication, runtime-generated UI and evidence of behavior.
