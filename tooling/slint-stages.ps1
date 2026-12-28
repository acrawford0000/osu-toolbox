# Headless, uncapped, one submission for five views. Run from a release replay-probe build.
param(
    [Parameter(Mandatory)][string]$Manifest,
    [Parameter(Mandatory)][string]$Output,
    [ValidateSet('mayday','serious','both')][string]$Case='both',
    [ValidateRange(1,10)][int]$Trials=1,
    [string]$Exe
)
$ErrorActionPreference='Stop'
if (!$Exe) {
    $target=if ($env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR}else{Join-Path $PSScriptRoot '../target'}
    $Exe=Join-Path $target 'release/replay-probe.exe'
}
$binary=(Get-FileHash -LiteralPath $Exe).Hash
$manifestHash=(Get-FileHash -LiteralPath $Manifest).Hash
$data=Get-Content -Raw -LiteralPath $Manifest | ConvertFrom-Json
$cases=if ($Case -eq 'both') {'mayday','serious'}else{$Case}
$files=@{}
foreach ($scenario in $cases) {
    $inputs=@($data.$scenario.chart)
    if ($scenario -eq 'mayday') {
        if ($data.mayday.cells.Count -ne 4) {throw 'Expected four cells'}
        $inputs+=@($data.mayday.cells[0..2].replay)
        $inputs+=@($data.mayday.cells.skin)
        if ($inputs.Count -ne 8) {throw 'Incomplete roster or skins'}
    }
    foreach ($file in $inputs) {
        if (!$file.sha256 -or (Get-FileHash -LiteralPath $file.path).Hash -ne $file.sha256) {
            throw 'Fixture hash mismatch'
        }
    }
    $files[$scenario]=@($inputs.path)
}
$folder=New-Item -ItemType Directory -Path $Output
[ordered]@{
    revision=(git -C "$PSScriptRoot/.." rev-parse HEAD)
    binary=$binary; manifest=$manifestHash; scenarios=@($cases); trials=$Trials
    mainMayday='1122x631'; mainSerious='850x477'; tiles='4x960x540'
    chartHz=144; maxPending=3; wallPaced=$false; warmupFrames=1
    metric='Headless Vulkan. Per-view CPU encode includes queue writes. GPU boundaries exclude preceding uploads. Callback latency includes polling delay. No presentation.'
} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $folder.FullName 'run.json')

for ($trial=0;$trial -lt $Trials;$trial++) {
    foreach ($scenario in $cases) {
        $prefix=Join-Path $folder.FullName "$scenario-$trial"
        $paths=$files[$scenario]
        if ((Get-FileHash -LiteralPath $Exe).Hash -ne $binary) {throw 'Probe changed during run'}
        & $Exe --gpu-stages @paths > "$prefix.csv" 2> "$prefix.log"
        if ($LASTEXITCODE) {throw "GPU stage probe failed for $scenario trial $trial"}
        $rows=Import-Csv -LiteralPath "$prefix.csv"
        $expected=if ($scenario -eq 'mayday') {4362}else{3817}
        if ($rows.Count -ne $expected) {throw "Incomplete sample for $scenario ($($rows.Count) rows)"}
        if ($scenario -eq 'mayday' -and $rows.chart_ms -notcontains '238905.000000') {throw 'Missing regression sample'}
        foreach ($column in $rows[0].PSObject.Properties.Name) {
            if ($column -notlike '*_us') {continue}
            [double[]]$values=$rows.$column
            [array]::Sort($values)
            if ($column -like 'gpu_*' -and $values[-1] -le 0) {throw 'No GPU timestamp data'}
            [pscustomobject]@{
                scenario=$scenario;trial=$trial;metric=$column;n=$values.Count
                p50=$values[[math]::Ceiling($values.Count*.50)-1]
                p95=$values[[math]::Ceiling($values.Count*.95)-1]
                p99=$values[[math]::Ceiling($values.Count*.99)-1]
                worst=$values[-1]
            }
        }
    }
}
