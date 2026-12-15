# osu!lazer snapshot reader

The [osu-lazer adapter](../../crates/osu-lazer/src/lib.rs) exposes `scores`, `media`, `collections` and `media_and_collections`. Each takes the selected installation directory containing `client.realm` and a cancellation callback. Run them on a worker thread. Return `true` from the callback to cancel. The profile scanner connects its pause and cancellation controls to these calls.

For [collections](COLLECTIONS.md), Rust reads supported Realm format 24 layouts directly from the private copy. The isolated Realm JS helper covers other supported layouts and still reads scores and media. The combined call shares one copy and returns collection errors separately from valid media.

## Prepare and test

From the repository root, use Node 24 or newer, npm and tar. Setup needs network access. Scans work offline. The isolated npm lockfile is deliberate because the reader runs independently of the pnpm frontend.

```powershell
node runtime/lazer/prepare.mjs
$env:OSU_TOOLBOX_LAZER_DEV = '1'
node --test runtime/lazer/lazer-reader.node.cjs
cargo test --locked -p osu-lazer -- --include-ignored
cargo test --locked -p score-engine --test realm -- --ignored
```

On Unix use `export OSU_TOOLBOX_LAZER_DEV=1`. Only debug builds consult this switch. The fixed development path is `runtime/lazer/dist`. The script requires a fresh destination. Move an earlier generated directory aside before rebuilding after script or dependency changes.

The optional integration tests generate their own Realm databases in temporary directories. They cover detached beatmaps, localized names, deleted plays, replay and media references, stale data after a failed rescan, cancellation and unchanged source bytes. Ordinary Rust unit tests need no Node installation.

## Package a release

Run on the target platform, using an empty staging location for the runtime. The argument is the directory **containing the application executable**.

```sh
node runtime/lazer/prepare.mjs --stage target/release
```

Ship the generated `runtime/lazer` directory intact beside the executable in the trusted application installation. Keep its bundled dependency licenses and the project [notices](../../THIRD_PARTY_NOTICES.md). Sign or otherwise verify the whole installation. Release builds never search the current working directory, PATH or a developer override for the helper. Generated binaries and dependencies stay out of source control.

The build supports Windows x64, Linux x64 and macOS arm64. The [preparation script](prepare.mjs) verifies pinned Node 26.13.1 and Realm JS 20.2.0 distributions with SHA-256, uses `npm ci --ignore-scripts` for locked JavaScript packages and checks the native binding loads. It stages only the reader and its dependencies. Test fixture creation is excluded.

## Read boundaries

Rust uses [osu-media](../../crates/osu-media/src/files.rs) to reject links and non-regular files, retains a handle to verify identity and checks size and modification time around copying and decoding. Close osu!lazer before scanning. On Windows the copy excludes concurrent writers. On Unix source checks can detect changes but cannot guarantee a consistent snapshot of a concurrently written Realm.

The helper receives a temporary working directory with a copy named `snapshot.realm`. It opens that copy read-only. The selected game directory is never a helper argument. Each line of its private export is bounded and the final sentinel is mandatory. Only validated content hashes become local store references. Revalidate referenced files before reading their bytes. Cancellation, timeout and errors discard incomplete work.

| Boundary                             | Limit                                 |
| ------------------------------------ | ------------------------------------- |
| Source copy                          | 4 GiB                                 |
| Scores and beatmaps                  | 500,000 per table                     |
| Collections and memberships          | 50,000 collections, 2 million members |
| Collection names                     | 16 KiB each, 16 MiB total             |
| File references inspected            | 100,000 per list and 20 million total |
| Export                               | 256 MiB, 256 KiB per line             |
| Export plus estimated path expansion | 512 MiB                               |
| Helper                               | 180 seconds and 512 MiB V8 old space  |

The old-space setting excludes native Realm allocations. The limits are safety budgets, not peak-memory measurements. The helper checks required columns and records the schema version. Unsupported schemas, invalid data, failed I/O and exceeded limits produce separate error variants. Encrypted databases and custom ruleset calculations are outside this reader's scope.

## Provenance

Adapted in December 2026 from [Score Explorer d4c00c2](https://github.com/acrawford0000/osu-score-explorer/tree/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c) under [GPL-3.0](../../licenses/GPL-3.0.txt). The source includes the runtime lockfile, statistics normalization and tests, snapshot export mapping and packaging pins. The adapter replaces full JSON materialization with bounded records and isolates file access. [Realm JS 20.2.0](https://github.com/realm/realm-js/releases/tag/v20.2.0) preserves the original dynamic schema support. [realm-db-reader 0.2.1](https://crates.io/crates/realm-db-reader/0.2.1) documents a narrower [version and field range](https://github.com/MaartenStaa/realm-db-reader#supported).
