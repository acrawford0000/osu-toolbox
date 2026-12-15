# Optional .NET fixture for the native lazer reader

This developer tool writes a synthetic Realm format 24 database with [Realm .NET 20.1.0](https://github.com/ppy/osu/blob/670af6679e8effa40d08fde85ab6344343d09f19/osu.Game/osu.Game.csproj#L40). It models the relevant [schema 53](https://github.com/ppy/osu/blob/670af6679e8effa40d08fde85ab6344343d09f19/osu.Game/Database/RealmAccess.cs#L107) tables and embedded objects. All names, identifiers, file references and plays are synthetic. The referenced audio, images, maps and replays have no files on disk.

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
