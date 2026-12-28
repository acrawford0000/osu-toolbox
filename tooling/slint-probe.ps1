param([Parameter(Mandatory)][string]$Manifest,[Parameter(Mandatory)][string]$Output,[switch]$Gpu)
$ErrorActionPreference='Stop'
$fixtures = Get-Content -Raw -LiteralPath $Manifest | ConvertFrom-Json
$targets = @($fixtures.mayday.chart,$fixtures.serious.chart) + @($fixtures.mayday.cells.skin) + @($fixtures.mayday.cells[0..2].replay)
if ($targets.Count -ne 9) { throw 'Missing inputs' }
foreach ($item in $targets) {
    if (!$item.sha256 -or (Get-FileHash -LiteralPath $item.path).Hash -ne $item.sha256) { throw 'Fixture hash mismatch' }
}
New-Item -ItemType Directory -Path $Output | Out-Null
$target=if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
$exe=Join-Path $target 'release/replay-probe.exe'
$recordings = @($fixtures.mayday.cells[0..2].replay.path)
if ($Gpu) {
    foreach ($case in @('mayday','serious')) {
        $argsList=@('--gpu-probe',$fixtures.$case.chart.path)
        if ($case -eq 'mayday') { $argsList+=$recordings }
        $csv=Join-Path $Output "$case.csv"
        & $exe @argsList > $csv 2> (Join-Path $Output "$case.log")
        if ($LASTEXITCODE) { throw "GPU probe failed for $case" }
        $rows=Import-Csv $csv
        $expected=if ($case -eq 'mayday') {1728} else {864}
        if ($rows.Count -ne $expected -or ($rows | Group-Object trial,variant,views,start_ms,frame).Count -ne $expected) { throw 'Incomplete or duplicate frame sample' }
        foreach ($group in $rows | Group-Object variant,views) {
            foreach ($field in @('encode_submit_us','queue_complete_us')) {
                $v=@($group.Group | ForEach-Object {[int]$_.$field} | Sort-Object)
                [pscustomobject]@{input=$case;group=$group.Name;metric=$field;n=$v.Count;p50=$v[[math]::Ceiling($v.Count*.50)-1];p95=$v[[math]::Ceiling($v.Count*.95)-1];p99=$v[[math]::Ceiling($v.Count*.99)-1];worst=$v[-1];over144Hz=@($v | Where-Object {$_ -gt (1000000/144)}).Count}
            }
        }
    }
    exit 0
}
& $exe --raster-probe $fixtures.mayday.chart.path @recordings > (Join-Path $Output mayday.csv)
if ($LASTEXITCODE) { throw 'Mayday CPU probe failed' }
& $exe --raster-probe $fixtures.serious.chart.path > (Join-Path $Output serious.csv)
if ($LASTEXITCODE) { throw 'Serious CPU probe failed' }
foreach ($file in Get-ChildItem $Output -Filter *.csv) {
    $rows=Import-Csv $file
    if ($rows.Count -ne $(if ($file.BaseName -eq 'mayday'){1728}else{216})) { throw 'Incomplete sample' }
    foreach ($group in $rows | Group-Object variant,trial) {
        $v=@($group.Group | Where-Object frame -ne '0' | ForEach-Object {[int]$_.cpu_us} | Sort-Object)
        [pscustomobject]@{input=$file.BaseName;run=$group.Name;median_us=$v[[math]::Floor($v.Count/2)];p95_us=$v[[math]::Ceiling($v.Count*.95)-1];worst_us=$v[-1]}
    }
}
