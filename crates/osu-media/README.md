# osu-media

Read metadata, match local revisions and resolve audio or backgrounds from a selected folder. This adapter adapts [Score Explorer d4c00c2](https://github.com/acrawford0000/osu-score-explorer/blob/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c/src-tauri/src/maps.rs) under GPL-3.0-only. The file checks extend the existing score-cache snapshot policy.

Use `read_indexed_map(root, path)` during map indexing when enumeration has already supplied a canonical absolute path. It opens the file under the selected root and returns the bounded bytes and checked file metadata together. A cached path must still be validated at each use.

## Examples

```rust
use std::{fs, io, path::Path};
use osu_media::{parse, read_map, safe_file};

let selected = tempfile::tempdir()?;
fs::write(selected.path().join("example.osu"),
    b"osu file format v14\n[Metadata]\nTitle:Example\n")?;
let path = safe_file(selected.path(), Path::new("example.osu"))
    .ok_or(io::ErrorKind::NotFound)?;
let map = parse(&read_map(&path)?)?;
assert_eq!(map.title, "Example");
Ok::<_, io::Error>(())
```

## Scope and limits

- `parse` takes up to 20,000,000 original bytes of a UTF-8 .osu file, with optional BOM, [format v1–14 or v128](https://osu.ppy.sh/wiki/en/Client/File_formats/osu_%28file_format%29) and a nonblank title or artist. It keeps up to 4,096 bytes per selected field. A declared mode must be 0–3. An invalid asset reference is unavailable. Only the display fields, difficulty name, creator, audio filename and explicit background events are interpreted. A successful read gives no assurance that hit objects or other sections are complete or playable.
- `Metadata::hash` uses [md5 0.8.1](https://docs.rs/md5/0.8.1/md5/) for compatibility with osu! revision keys. Never use this checksum to authenticate content. Metadata parsing preserves original line endings and the BOM for hashing.
- `relative_asset` checks names without touching disk, including Windows-style separators on Unix. Resolve names against the beatmap folder with `safe_file` when needed. The score engine can cache a missing asset name and resolve it later. Lazer provides its own store paths.
- Only the caller can authorize a root. `directory` checks its final entry. `safe_file` walks beneath it and rejects traversal, symbolic links, junctions, reparse points, hard links and non-regular files. It returns a point-in-time path. Recheck cached paths against the configured roots.
- `read_file` and `read_map` reject oversized inputs before allocation and verify file identity, length and modification time across the read. `open_file` lets streaming consumers own their limits and identity checks. The host should use a stable directory tree and closed input files. These checks cannot make a path lookup and later open atomic against hostile directory replacement.

## Extraction and verification

[rosu-map 0.2.1](https://docs.rs/rosu-map/0.2.1/rosu_map/) supplies general-purpose beatmap decoding. Its [key/value helper](https://docs.rs/rosu-map/0.2.1/src/rosu_map/util/key_value.rs.html) truncates a value at a second colon. Its [event decoder](https://docs.rs/rosu-map/0.2.1/src/rosu_map/section/events/decode.rs.html) splits on commas inside quoted filenames, collects break periods and can pick sprites or video entries. The adapted reader keeps the existing Explorer behavior for these cases while borrowing only the fields it needs. No hit-object decoding or audio device is required.

Run `cargo test --locked -p osu-media` and `cargo test --locked -p score-engine --lib -- audio::tests maps::tests scan::tests`. Fixtures cover malformed and truncated metadata, bounds, hard links, Windows junctions or Unix symlinks, catalog fallback, late media, invalid replacements, cache recovery and cancellation.

A Windows release-mode smoke test repeated one synthetic 27,422-byte map with 1,000 hit objects 2,500 times per process. The median of three runs including MD5 was 134.8 ms for `parse` and 303.0 ms for three separate `rosu-map` passes over General, Metadata and Events. Both processes peaked near 4.1 MiB of working set. These measurements exclude file I/O, indexing, difficulty calculation and playback. The two paths returned the same title and media names for this plain fixture. The comparison does not evaluate a custom single-pass `DecodeBeatmap` implementation.
