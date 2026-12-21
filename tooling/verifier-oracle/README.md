# Compare synthetic mapsets against Mapset Verifier 2.2.0

This directory contains Toolbox’s fixture generator, comparison driver and report script. Keep the upstream checkout, build products and generated reports outside the repo. The [maintenance guide](../../docs/mapset-verifier-maintenance.md) records version exceptions and the procedure for evaluating a newer release.

This developer probe uses the [pinned C# checks](https://github.com/Naxesss/MapsetVerifier/tree/73662af6a97e44a1c68c808d063b69a670138a48) directly. It runs the linked checks assembly in a console process. It generates all inputs locally and accepts no map paths. The desktop apps never load the probe, the .NET runtime or the upstream source.

Use a clean checkout of that revision, .NET 10, Node and the workspace Rust toolchain. In PowerShell 7.4 or newer, set `$env:VERIFIER_SOURCE` to the checkout, then run from the Toolbox repository. Building the reference needs the upstream NuGet packages. The comparisons themselves run offline.

```powershell
$repo = (Get-Location).Path
$source = (Resolve-Path $env:VERIFIER_SOURCE).Path
if ((git -C $source rev-parse HEAD) -ne '73662af6a97e44a1c68c808d063b69a670138a48') { throw 'Unexpected revision' }
if (git -C $source status --porcelain) { throw 'Use an unmodified reference checkout' }
$work = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString())
Copy-Item tooling/verifier-oracle $work -Recurse
Push-Location $work
try {
    dotnet build Oracle.csproj -c Release "-p:VerifierSource=$source"
    if ($LASTEXITCODE) { throw 'Reference build failed' }
    dotnet bin/Release/net10.0/Oracle.dll
    if ($LASTEXITCODE) { throw 'Reference run failed' }
    cargo run --locked --manifest-path "$repo/Cargo.toml" -p verifier-core --example compare > rust.json
    if ($LASTEXITCODE) { throw 'Rust run failed' }
    node compare.mjs
    if ($LASTEXITCODE) { throw 'Comparison failed' }
    Write-Output $work
} finally {
    Pop-Location
}
```

The working directory contains the generated `fixtures`, raw `reference.json` and `rust.json`, per-invocation `comparison.json` and filtered `differences.json`. Start with `summary.json` for counts by check and an example of each discrepancy. In `coverage.json`, every check lists the number of reference invocations with a finding, how often both engines agreed with or without findings, and an example fixture for each. Use a fresh directory for each reference run. Rerun only the Rust example and comparison to test changes on identical inputs.

## Interpreting the comparison

Compare `parity.csv` with [the checked-in results](../../docs/mapset-verifier-parity.csv) before replacing them. One row summarizes the completed check invocations with and without findings. Each example is the first matching synthetic set ID. Counts are invocations, so one fixture can contribute more than once. Keep incomplete sets and the aggregate counts in the [release notes](../../docs/mapset-verifier.md).

The C# probe uses framework scope and mode selection. It calls each check separately so one exception cannot hide the rest. The report retains original issues including tier interpretations, criterion IDs and check failures. Comparisons use findings applicable to the inferred tier. A location includes the logical file and first timestamp found in the message, truncated to integer milliseconds. A grouped message can contain additional times. The comparator does not compare those, explanations or object selectors.

- **Agreed** means completed checks matched on count and every severity, file and time tuple. The summary separately counts agreement with at least one finding.
- **Attribution** means only file assignment differs, such as a general result versus a named difficulty. **Different** indicates a count, severity or time mismatch.
- **Excluded** records an upstream invocation outside its declared tiers with no visible findings and no corresponding Rust invocation. **Scope** records other dispatch differences, including checks with internal spread or tier gates.
- **Partial**, **unavailable** and **failed** are distinct from completed comparisons. Empty and unparsable cases have separate records.

The generated sets exercise selected timing, metadata, resource, mode and scoring branches. The audio cases generate silent MP3 frames and 16-bit PCM to test format, duration, bitrate, attack delay, channel balance and blank or corrupt samples. The PNG cases test image size boundaries. Some fixtures give audio and bitmap data misleading extensions. Other sets omit media to exercise missing dependencies. These tests do not cover playback, Vorbis or valid video. A check running without findings does not establish parity on other inputs. See the [verification plan](../../docs/mapset-verifier.md) for the wider acceptance criteria.
