# osu!lazer native reader and development fixtures

Toolbox and Score Explorer read scores, media, replays and collections in Rust. Ship the application executable, [licenses and notices](../../THIRD_PARTY_NOTICES.md). No Node, Realm JS, .NET or external database helper is required for a game import. The Svelte toolchain still uses Node during development.

Use [osu-lazer](../../crates/osu-lazer/README.md) on a worker thread. Call `scores`, `media`, `collections` or `media_and_collections` with the selected directory containing `client.realm` and a cancellation callback. Combined reads share one temporary copy. A collection error can be handled separately from a valid media result.

## Prepare and test

Run `cargo test --locked -p osu-lazer` for Rust tests alone. These additional checks require Node 24 or newer, npm, tar and network access for the initial setup. Use only synthetic databases. The opt-in comparisons build an independent reference reader under `runtime/lazer/dist`. The preparation script requires a fresh destination.

```sh
node runtime/lazer/prepare.mjs
node --test runtime/lazer/lazer-reader.node.cjs
cargo test --locked -p osu-lazer -- --include-ignored
cargo test --locked -p score-engine --test realm -- --ignored
```

The [preparation script](prepare.mjs) pins Node 26.13.1 and Realm JS 20.2.0, checks SHA-256 and installs locked dependencies without package scripts. The reference tool supports Windows x64, Linux x64 and macOS arm64. The [optional .NET fixture](fixtures-dotnet/README.md) generates native schema 53 tables with thousands of embedded objects, sparse keys and large lists. The comparison checks values and order. Production builds do not contain this test path.

## Read boundaries

Close osu! before scanning. Rust checks identity and metadata while copying the original into a private temporary directory and verifies the source again at completion. Windows excludes concurrent writers during the copy. Unix metadata checks cannot ensure a consistent snapshot of an actively written database. Only validated hashes become local file references. Use [osu-media](../../crates/osu-media/src/files.rs) to check the destination on each read.

The adapter supports unencrypted Realm file format 24. Changed sources, malformed data, unsupported layouts and exhausted budgets fail the affected operation. See [logical limits](../../crates/osu-lazer/README.md) and [collection handling](COLLECTIONS.md). The adapter never opens game data for writing or migrates schemas.

## Measurements

Median of five timed fresh processes per operation on Windows x64 with Rust 1.100.1 release builds. One warm-up per implementation preceded alternating runs. The synthetic 42 MiB Realm .NET database has 50,000 beatmaps, 20,000 score records and 297 collections. Both implementations produced the same ordered rows, including 18,176 imported scores, 42,858 audio references and 18,825 replay records. Source checksums were unchanged.

| Operation             | Rust ms | Previous ms | Rust peak MiB | Previous Rust peak MiB | Previous Node peak MiB |
| --------------------- | ------: | ----------: | ------------: | ---------------------: | ---------------------: |
| Scores                |     456 |       2,018 |         104.5 |                   49.9 |                  239.7 |
| Media                 |     512 |       5,315 |          78.8 |                   47.8 |                  655.2 |
| Media and collections |     474 |       4,973 |          78.8 |                   48.1 |                  656.1 |
| Collections alone     |      66 |          68 |           4.6 |                    4.7 |                      — |

The previous version (`fb5937e`) already used native collection-only reads. Timings include validation, copying, decoding, expanding references, verification and cleanup. They exclude SQLite indexing, performance calculations and UI work. Each process has an independent peak working set. Do not add those peaks together. These are development measurements on one machine with warm caches. Later validation changes may affect timings.

## Provenance

The task-specific code adapts [Score Explorer d4c00c2](https://github.com/acrawford0000/osu-score-explorer/tree/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c) under [GPL-3.0](../../licenses/GPL-3.0.txt) and the MIT-licensed [format 24 fork](https://github.com/Ohdmire/realm-db-reader/tree/21b7d2daee9b51059be604a3fe03a689e16ba9cf). Preserve the [upstream notice](../../crates/osu-lazer/realm-db-reader.LICENSE). The [crates.io reader](https://crates.io/crates/realm-db-reader/0.2.1) predates that format support.
