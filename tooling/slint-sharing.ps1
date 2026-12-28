# Compare cold setup and warm callbacks. Run on an otherwise idle desktop.
param(
    [Parameter(Mandatory)][string]$Manifest,
    [Parameter(Mandatory)][string]$Media,
    [Parameter(Mandatory)][string]$Output,
    [switch]$Full
)
$ErrorActionPreference='Stop'
$root=(New-Item -ItemType Directory -Path $Output).FullName
$previous=$env:TOOLBOX_REPLAY_SHARING
$variants='separate','pipeline','atlas'
$rows=[Collections.Generic.List[object]]::new()
$hashes=@{}
$exe=$null
try {
    foreach ($scenario in 'mayday','serious') {
        $opts=@{ Manifest=$Manifest; Case=$scenario; Pump=$true; GridOnly=$true; Trials=1 }
        if ($scenario -eq 'mayday') {$opts.Media=$Media}
        foreach($trial in 0..2) {
            foreach($step in 0..2) {
                $variant=$variants[($trial+$step)%3]
                $env:TOOLBOX_REPLAY_SHARING=$variant
                $dir=Join-Path $root "$scenario-$trial-$variant"
                if (!$trial) {
                    $at=if($scenario -eq 'mayday'){212000}else{55000}
                    & "$PSScriptRoot/slint-viewer.ps1" @opts -SnapshotSeek -BeginMs $at -Output "$dir-still"
                    foreach($view in 'grid','main') {
                        $digest=(Get-FileHash "$dir-still/$view.png").Hash
                        $key="$scenario-$view"
                        if($hashes[$key] -and $digest -ne $hashes[$key]) {throw "Pixel comparison required for $key ($variant)"}
                        $hashes[$key]=$digest
                    }
                }
                & "$PSScriptRoot/slint-viewer.ps1" @opts -Short:(!$Full) -Output $dir
                $meta=Get-Content "$dir/run.json" -Raw|ConvertFrom-Json
                if($exe -and $exe -ne $meta.binary){throw 'Binary changed during experiment'}
                $exe=$meta.binary
                $log=Get-Content "$dir/0-grid.log" -Raw
                $init=[regex]::Matches($log,'View (\d+) init_us=(\d+) atlas_bytes=(\d+)')
                if($init.Count -ne 5){throw 'Missing per-view setup measurements'}
                $time=0L
                $bytes=0L
                foreach($m in $init){$time+=[long]$m.Groups[2].Value;$bytes+=[long]$m.Groups[3].Value}
                $stats=Get-Content "$dir/0-grid.json" -Raw|ConvertFrom-Json
                $rows.Add([pscustomobject]@{
                    scenario=$scenario; trial=$trial; variant=$variant; setupUs=$time; atlasBytes=$bytes
                    frames=$stats.encodeToSubmitUs.n; encodeP99Us=$stats.encodeToSubmitUs.p99
                    skewP95Us=$stats.windowSkewUs.p95; skewP99Us=$stats.windowSkewUs.p99
                    skewWorstUs=$stats.windowSkewUs.worst; duplicates=$stats.duplicates
                })
                $rows | Export-Csv "$root/summary.csv" -NoTypeInformation
            }
        }
    }
    $hashes|ConvertTo-Json|Set-Content "$root/stills.json"
} finally {
    $env:TOOLBOX_REPLAY_SHARING=$previous
}
