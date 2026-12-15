# Read-only osu!lazer adapter

The [public entry points](src/lib.rs) accept a selected installation root and a cancellation callback. Call them on a worker thread. Each operation checks the source, reads one private temporary copy, checks the source again and removes the copy. Close osu!lazer before scanning. Unix metadata checks cannot guarantee consistency during concurrent writes. A media reference still requires validation before opening the file.

## Native Realm reader

The adapter reads unencrypted Realm file format 24. It adapts the MIT-licensed [Ohdmire/realm-db-reader](https://github.com/Ohdmire/realm-db-reader/tree/21b7d2daee9b51059be604a3fe03a689e16ba9cf) subset described in [realm.rs](src/realm.rs). See the [license](realm-db-reader.LICENSE). There is no external database engine in the application.

- The active root, logical size, node kinds, widths, bounds and repeated references are checked before following children. Cluster keys include sparse offsets left by deletes. List branches have a different layout and checked cumulative counts.
- Column keys select leaf slots. Opposite-table keys resolve embedded objects and file references, including the [older link-list encoding](https://github.com/realm/realm-core/blob/master/src/realm/spec.cpp#L116-L134). Unknown required fields and unsupported layouts fail the import. Unrelated columns can be added without reordering the import.
- Scores use an exact linked SHA-256 match first. A detached score may match a unique SHA-256. Ambiguous matches stay detached. Positive score IDs remain exact decimal strings even above 2^53. Timestamps retain .NET milliseconds without rounding the maximum date into year 10000.
- Collection reads are independent of scores and media. They preserve order and duplicate hashes. Only schema-declared nullable slots may be omitted, and each is counted in `Collection::empty_slots`. Any malformed non-null MD5 rejects that collection snapshot. The combined API can return valid media alongside a collection error.
- The 4 GiB source ceiling applies before copying. Reads charge 256 KiB per node at most, with depth 8 and fanout 1,024. A collection scan allows 300,000 node visits and 192 MiB of node reads. Game scans allow 4 million visits and 1 GiB of reads, with a separate 384 MiB charge for indexed records and their stored strings and lists. These are logical budgets. Allocator overhead and temporary columns are additional.
- The limits are 500,000 maps and 500,000 scores, 2 million files and 2 million usages, 100,000 files per list and 20 million matching visits. Validated output is charged against 256 KiB per record, 256 MiB total and 512 MiB with expanded path prefixes. Collections allow 50,000 rows and 2 million slots, including nulls.
- Mods and both statistics tables share a 256 MiB logical budget for decoded values, container storage and strings across scores. Each mod payload allows a depth of 16, up to 256 children per container and 4,096 values in total. The top-level array is limited to 128 mods.

## Tests

Run `cargo test --locked -p osu-lazer` for synthetic unit tests and the public API example. The [development reference reader](../../runtime/lazer/README.md) enables additional comparisons with Realm JS. After preparing the test runtime, run `cargo test --locked -p osu-lazer -- --include-ignored` to generate temporary JS fixtures and compare complete, ordered results.

To check a generated [Realm .NET fixture](../../runtime/lazer/fixtures-dotnet), set `OSU_TOOLBOX_LAZER_FIXTURE` to the absolute directory containing its synthetic `client.realm` and run `cargo test --locked -p osu-lazer --lib native_matches_reference -- --ignored`. Use synthetic fixtures only. The test sends a private copy to the JS reader. It reports mismatches by table and row number. Ordinary application builds exclude the reference reader and ignore this variable.
