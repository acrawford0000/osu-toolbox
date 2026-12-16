# Optional .NET fixture for the native lazer reader

This developer tool writes a synthetic Realm format 24 database with [Realm .NET 20.1.0](https://github.com/ppy/osu/blob/670af6679e8effa40d08fde85ab6344343d09f19/osu.Game/osu.Game.csproj#L40). It models the relevant [schema 53](https://github.com/ppy/osu/blob/670af6679e8effa40d08fde85ab6344343d09f19/osu.Game/Database/RealmAccess.cs#L107) tables and embedded objects. All names, identifiers, file references and plays are synthetic. By default, the referenced audio, images, maps and replays have no files on disk.

With the .NET 10 SDK, run the following PowerShell commands from the repository root. The first build restores NuGet packages. Build outputs stay in a fresh temporary directory. The generator refuses existing output directories.

```powershell
$scratch = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString())
Copy-Item runtime/lazer/fixtures-dotnet $scratch -Recurse
dotnet run --project $scratch -c Release -- "$scratch/small"
dotnet run --project $scratch -c Release --no-build -- "$scratch/large" 50000 20000
```

After the commands exit, use the new `small` or `large` directory with `osu_lazer::scores`, `media`, `collections` and `media_and_collections`. To compare the native results with the [optional JS reference reader](../README.md), prepare it first, then run this test on each synthetic directory.

```powershell
$previous = $env:OSU_TOOLBOX_LAZER_FIXTURE
try {
    foreach ($size in 'small', 'large') {
        $env:OSU_TOOLBOX_LAZER_FIXTURE = Join-Path $scratch $size
        cargo test --locked --release -p osu-lazer --lib native_matches_reference -- --ignored
        if ($LASTEXITCODE) { throw "Comparison failed for $size" }
    }
} finally {
    $env:OSU_TOOLBOX_LAZER_FIXTURE = $previous
}
```

The optional numbers request final beatmap and stored score counts after physical deletions. Pending deletions and custom rulesets explain the difference between stored and imported scores. Replay rows include plays without a local replay and plays using custom rulesets.

| Fixture | Stored scores | Imported scores | Beatmaps | Audio references | Replay rows |
| ------- | ------------: | --------------: | -------: | ---------------: | ----------: |
| Small   |           637 |             580 |      634 |              544 |         601 |
| Large   |        20,000 |          18,176 |   50,000 |           42,858 |      18,825 |

Both fixtures contain 297 collections. The first two share the name `練習 🎵` and have 10,001 and zero members respectively. The first score is dated `2025-01-01T00:00:00.123Z` and resolves to `曲 0 🎵` by SHA-256 through a detached beatmap link. Maps 4 and 5 share a SHA-256. The score linked to map 4 should resolve, while the detached score for map 5 should remain unmatched. Deleted rows leave gaps in object keys across multiple tables.

## Time a scan with files on disk

Use the optional `--store` flag after the counts. The large case writes about 100,000 small files. Give it a fresh scratch path on a drive with at least 1 GiB free. Every generated difficulty has 100 hit objects, a matching SHA-256 filename and matching MD5 when present. Audio and artwork are tiny placeholders for path validation, unsuitable for playback. There is no client installation or API traffic.

```powershell
$scratch = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString())
Copy-Item runtime/lazer/fixtures-dotnet $scratch -Recurse
dotnet run --project $scratch -c Release -- "$scratch/store" 50000 20000 --store
cargo run --locked --release -p score-engine --example scan_profile -- "$scratch/store"
```

The example runs an initial import followed by an unchanged scan in the same disposable profile. Stage lines sample the scan controller every 10 ms. A short stage can fall between samples. `import` measures the scan itself. `worker_ready` includes producing the native worker payload and excludes webview rendering. `calculator_done` includes waiting for the background calculator. All three start at the beginning of that scan. Compare release builds on the same generated folder and drive, outside of concurrent builds. Check the counts before comparing timings.

The 50,000-map case should yield 18,176 imported plays, 13,037 initial calculations, 21,429 songs and 297 collections. The unchanged scan should perform zero new calculations. See the [implementation notes](../../../docs/score-explorer-backend.md#scan-performance).
