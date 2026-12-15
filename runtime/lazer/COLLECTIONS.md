# Reading lazer collections

Use [`osu_lazer::collections`](../../crates/osu-lazer/src/lib.rs) for a collection-only refresh. The combined `media_and_collections` call reuses the private media snapshot. Treat an empty vector as a successful scan. If the collection result is an error, retain the previous collections and allow a retry. Cancellation stops the whole scan.

The adapter preserves source order, duplicate names and duplicate MD5s. Each row stores its UUID, untrimmed name, an ordered vector of 16-byte difficulty hashes and the modification time in milliseconds. Keep the UUID local to the installation. A timestamp alone cannot establish that membership is unchanged. The [game model](https://github.com/ppy/osu/blob/670af6679e8effa40d08fde85ab6344343d09f19/osu.Game/Collections/BeatmapCollection.cs) deliberately retains hashes of deleted beatmaps.

## Supported layouts and failure handling

The [Rust implementation](../../crates/osu-lazer/src/realm.rs) adapts the format 24 subset of [Ohdmire/realm-db-reader 21b7d2d](https://github.com/Ohdmire/realm-db-reader/tree/21b7d2daee9b51059be604a3fe03a689e16ba9cf) by Maarten Staa and ATRI1024. The [upstream MIT license](../../crates/osu-lazer/realm-db-reader.LICENSE) is reproduced verbatim, including its placeholder copyright line. The [registry release](https://docs.rs/realm-db-reader/0.2.1/realm_db_reader/) predates this fork's modern layout support.

Rust selects the active header slot, locates `class_BeatmapCollection` by name and resolves each column key to its cluster slot. It checks types, attributes and the primary key. Bounded buffered reads replace the fork's file mapping. Only the collection tree is walked. The reader rejects bad offsets, repeated references, inconsistent child counts, malformed strings, duplicate UUIDs, invalid timestamps, null values and malformed hashes. Realm .NET may mark the name and list elements nullable. The adapter accepts those schema flags and still checks every value.

For layouts outside the native subset, such as additional columns or individually stored long names, the isolated [Realm JS helper](import-lazer.cjs) can read the same private snapshot. It sends at most 4,096 memberships per record. Rust verifies the declared row and member counts, each chunk's offset, the stream terminator and all values. Missing tables fail as schema errors. Corruption, cancellation and budget errors in the native path do not trigger a fallback. Neither reader migrates a database or opens the original file for writing.

| Boundary                                     | Limit                                                          |
| -------------------------------------------- | -------------------------------------------------------------- |
| Private source copy                          | 4 GiB                                                          |
| Collections per source                       | 50,000                                                         |
| Memberships per source, including duplicates | 2,000,000                                                      |
| Name size in UTF-8                           | 16 KiB per row and 16 MiB per source                           |
| Native traversal                             | 300,000 distinct nodes, 192 MiB of node data, 256 KiB per node |
| Cluster and member trees                     | 8 levels of branches per tree, 1,024 children per node         |
| Helper export                                | 256 MiB per stream, 256 KiB per record                         |

This is a read-only projection of one table. It does not validate unrelated Realm contents or repair corruption. The [snapshot and helper limits](README.md#read-boundaries) still apply.

## Compatibility checks

Run the [normal adapter tests](README.md#prepare-and-test). The optional integration suite generates fresh fixtures in temporary directories. It compares the native and fallback results for 10,001 ordered hashes, checks a multi-leaf tree after a rename, list splice and deletion, and covers unsupported schemas, nulls, oversized names, cancellation and unchanged source files. Rust-only tests construct small malformed trees independently of the helper.

### Optional .NET fixture for testing

The following scratch generator uses the [Realm 20.1.0 version pinned by osu!](https://github.com/ppy/osu/blob/670af6679e8effa40d08fde85ab6344343d09f19/osu.Game/osu.Game.csproj#L40). No .NET tooling is required by Toolbox. With the .NET 10 SDK, run these commands in an empty scratch directory outside the repository.

```powershell
dotnet new console --framework net10.0 --no-restore
dotnet add package Realm --version 20.1.0 --no-restore
Set-Content -LiteralPath FodyWeavers.xml -Value '<Weavers><Realm AnalyticsCollection="Disabled" /></Weavers>'
```

Replace the generated `Program.cs` with this test-only source.

```csharp
using Realms;

var folder = Path.GetFullPath("synthetic");
if (Directory.Exists(folder)) throw new IOException("Choose a new scratch directory.");
Directory.CreateDirectory(folder);
var config = new RealmConfiguration(Path.Combine(folder, "client.realm"))
{
    SchemaVersion = 53,
    Schema = new[] { typeof(BeatmapCollection) }
};
using var db = Realm.GetInstance(config);
db.Write(() =>
{
    for (int i = 1; i <= 3; i++)
    {
        var row = new BeatmapCollection
        {
            ID = Guid.Parse("01234567-89ab-4def-89ab-" + i.ToString("X12")),
            Name = i == 1 ? "練習 🎵" : "Empty",
            LastModified = DateTimeOffset.FromUnixTimeMilliseconds(1735689600123 + i).AddTicks(13)
        };
        if (i == 1)
            for (int j = 0; j < 10001; j++)
                row.BeatmapMD5Hashes.Add(j.ToString("X32"));
        db.Add(row);
    }
});

public class BeatmapCollection : RealmObject
{
    [PrimaryKey] public Guid ID { get; set; }
    public string Name { get; set; } = "";
    public IList<string> BeatmapMD5Hashes { get; } = null!;
    public DateTimeOffset LastModified { get; set; }
}
```

Run `dotnet run -c Release` once. After the process exits, pass the new `synthetic` directory to `osu_lazer::collections`. Expect the three UUIDs in the order shown, milliseconds 1735689600124 through 1735689600126 and counts 10,001, 0 and 0. The first list contains the big-endian 16-byte values for 0 through 10,000. Windows x64 checks with the [default .NET GUID representation](https://github.com/realm/realm-dotnet/blob/370ce596a0cf5e992b717bb199d70e55391ff2b9/Realm/Realm/Realm.cs#L46-L67) agreed with Realm JS 20.2.0 and Rust. Separate fixtures with empty names succeeded. Null names and null members failed.

## Collection-only measurements

These release measurements used synthetic, unencrypted Realm format 24 files on Windows x64 with Rust 1.100.1, Node 26.13.1 and Realm JS 20.2.0. Each file had the four game fields, an additional empty collection and 100,000 ordered memberships. Both paths used identical inputs and included source verification, copying, file sync, decoding, Rust validation and cleanup. The helper measurement also includes process startup and NDJSON transfer.

| Nonempty lists × members |   Native | Forced helper | Native peak MiB | Helper parent peak MiB | Node peak MiB |
| ------------------------ | -------: | ------------: | --------------: | ---------------------: | ------------: |
| 1 × 100,000              | 18.23 ms |     292.78 ms |            6.64 |                   7.07 |         63.80 |
| 100 × 1,000              | 20.01 ms |     295.68 ms |            6.88 |                   7.17 |         59.55 |
| 10,000 × 10              | 37.37 ms |     667.54 ms |           10.84 |                  10.08 |         91.05 |

A standalone Rust consumer ran the public API with no helper installed. An isolated test build called the helper directly through the same snapshot wrapper to force the alternative path. Each harness verified every UUID, name, timestamp and ordered hash outside the timer. Times are medians of three process medians with one warm-up and seven measured scans each. Peak values are medians of Windows peak working sets for the Rust process and of Node's reported peak RSS for the child processes. These peaks occur independently and should not be added.

The results cover small synthetic databases. They exclude indexing, scores and media. The tests did not cover a complete game installation, historical .NET GUID migrations, Linux or macOS.
