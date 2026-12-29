# Run from the repository with pnpm and Playwright installed. Uses synthetic fixtures unless -LocalScores is requested.
# A single run can be split across build/benchmark slots by reusing -Run.
[CmdletBinding()]
param(
    [ValidateSet('All','Reference','Native','Compare')][string]$Phase='All',
    [ValidatePattern('^[a-zA-Z0-9_-]+$')][string]$Run=(Get-Date -Format 'yyyyMMdd-HHmmss'),
    [string]$Binary='target/debug/toolbox-slint.exe',
    [switch]$Artwork,
    [switch]$ArtworkOnly,
    [switch]$Light,
    [switch]$LocalScores,
    [switch]$LocalArtwork,
    [switch]$KeepGoing
)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$previous=$env:LIBRARY_EVIDENCE
$previousTheme=$env:LIBRARY_EVIDENCE_THEME
Push-Location $root
try {
    if ($ArtworkOnly -and $Phase -ne 'Native') { throw 'Use -Phase Native with -ArtworkOnly' }
    $out=Join-Path $root ".toolbox-work/library-evidence/$Run"
    New-Item -ItemType Directory -Path $out -Force | Out-Null
    $env:LIBRARY_EVIDENCE=$out
    $env:LIBRARY_EVIDENCE_THEME=if ($Light) { 'light' } else { 'dark' }
    $themeFile=Join-Path $out 'theme.txt'
    if (Test-Path $themeFile) {
        if ((Get-Content $themeFile -Raw).Trim() -ne $env:LIBRARY_EVIDENCE_THEME) { throw 'Use a different run name for each theme' }
    } else { $env:LIBRARY_EVIDENCE_THEME | Set-Content $themeFile }
    Write-Output "Evidence $out"
    if ($Phase -in 'All','Reference') {
        'running' | Set-Content "$out/reference.status"
        & pnpm exec playwright test -c tooling/library-evidence/score.config.ts *> "$out/reference.log"
        if ($LASTEXITCODE) { throw "Reference checks failed. See $out/reference.log" }
        'passed' | Set-Content "$out/reference.status"
        Get-Content "$out/reference.log"  | Select-String ' passed |visible range'
    }
    if ($Phase -in 'All','Native') {
        $statusFile=if ($ArtworkOnly) { "$out/artwork.status" } else { "$out/native.status" }
        'running' | Set-Content $statusFile
        $exe=(Resolve-Path -LiteralPath $Binary).Path
        if ($LocalScores -or $LocalArtwork) {
            $extra=@()
            if ($LocalArtwork) { $extra+='--artwork' }
            & python tooling/library-evidence/local.py $exe @extra
            if ($LASTEXITCODE) { throw 'Private snapshot workflow failed' }
        }
        $folder=Join-Path $out 'slint'
        New-Item -ItemType Directory -Path $folder -Force | Out-Null
        $binaryInfo=if ($ArtworkOnly) { "$out/artwork-binary.json" } else { "$out/binary.json" }
        Get-FileHash -LiteralPath $exe | Select-Object Path, Hash | ConvertTo-Json | Set-Content $binaryInfo
        $failures=@()
        $durations=@()
        $suites=@('score')
        if ($ArtworkOnly) { $suites=@('artwork') } elseif ($Artwork) { $suites+='artwork' }
        foreach ($suite in $suites) {
            $apps=if ($suite -eq 'score') { @('toolbox','score-explorer') } else { @('toolbox','replay-manager','collection-manager','beatmap-explorer') }
            foreach ($app in $apps) {
                $shell=if ($app -eq 'toolbox') { 'toolbox' } else { 'standalone' }
                foreach ($size in '1440x900','480x800') {
                    $label="$suite-$app-$size"
                    $log="$out/$label.log"
                    $flags=@('--software','--workflows','--capture',"--size=$size","--$suite-evidence")
                    if ($suite -eq 'score' -and $Light) { $flags+='--light' }
                    if ($app -ne 'toolbox') { $flags+="--$app" }
                    if ($suite -eq 'artwork' -and (($app -eq 'toolbox') -xor ($size -eq '480x800'))) { $flags+='--light' }
                    $elapsed=[Diagnostics.Stopwatch]::StartNew()
                    & $exe @flags 2>&1 | Set-Content -LiteralPath $log
                    $code=$LASTEXITCODE
                    $elapsed.Stop()
                    $seen=@()
                    $metrics=[ordered]@{Case=$label;ProcessMilliseconds=$elapsed.ElapsedMilliseconds;ExitCode=$code}
                    foreach ($line in Get-Content -LiteralPath $log) {
                        if ($line -match '^Score sample page callback \(us\) (\d+)') { $metrics.PageCallbackMicroseconds=[long]$Matches[1] }
                        if ($line -match '^Capture ([a-z0-9-]+) with PNG \(ms\) (\d+)') { $metrics["CaptureMilliseconds-$($Matches[1])"]=[long]$Matches[2] }
                        if ($line -match '^Evidence score-explorer phase (\d+) elapsed \(ms\) (\d+)') { $metrics["PhaseMilliseconds-$($Matches[1])"]=[long]$Matches[2] }
                        if ($line -match '^Artwork evidence ([a-z0-9-]+) (.+)$') {
                            $id=$Matches[1]
                            $file=Join-Path $Matches[2] "$id.png"
                            Copy-Item -LiteralPath $file -Destination "$folder/$shell-$id-$size.png"
                            $seen+=$id
                        }
                    }
                    $expected=if ($suite -eq 'score') { @('start','sample','page2','details','imported','filtered','progression','score-map') } elseif ($app -eq 'toolbox') { @('replay-manager','collection-manager','beatmap-explorer') } else { @($app) }
                    if ($suite -eq 'artwork' -and $app -in 'toolbox','replay-manager') { $expected = @($expected) + 'replay-filters' }
                    $durations+=$metrics
                    $durations | ConvertTo-Json -AsArray | Set-Content "$statusFile.timings.json"
                    if ($code -or (Compare-Object @($expected) $seen)) {
                        if ($KeepGoing) {
                            $failures+=$label
                            Write-Warning "Failed $label. See $log"
                            continue
                        }
                        throw "Failed $label (exit $code). See $log"
                    }
                    Get-Content $log | Select-String 'Score sample page callback'
                    Write-Output "$label passed $($seen.Count) captures in $($elapsed.ElapsedMilliseconds) ms"
                }
            }
        }
        if ($failures.Count) { throw "Failed cases $($failures -join ', ')" }
        if ($Artwork -and !$ArtworkOnly) { 'passed-artwork' | Set-Content $statusFile }
        else { 'passed' | Set-Content $statusFile }
    }
    if ($Phase -in 'All','Compare') {
        & node tooling/library-evidence/compare.mjs
        if ($LASTEXITCODE) { throw "Incomplete comparison. See $out" }
    }
} finally {
    $env:LIBRARY_EVIDENCE=$previous
    $env:LIBRARY_EVIDENCE_THEME=$previousTheme
    Pop-Location
}
