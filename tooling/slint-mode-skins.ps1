# Record a real play and one local skin, plus the same play without skin assets.
param(
    [Parameter(Mandatory)][string]$Manifest,
    [Parameter(Mandatory)][string]$Output,
    [string]$FeedbackDir,
    [switch]$ReturnSeek,
    [switch]$CheckFlyingNotes,
    [switch]$CheckHud,
    [ValidateSet('vulkan','dx12','software')][string[]]$Backend=@('vulkan','software'),
    [string]$Binary='target/release/toolbox-slint.exe'
)
$ErrorActionPreference='Stop'
$exe=(Resolve-Path -LiteralPath $Binary).Path
$data=Get-Content -LiteralPath $Manifest -Raw|ConvertFrom-Json
$dir=(New-Item -ItemType Directory $Output).FullName
$cases=@($data.cases)
if (!$cases.Count) {throw 'No mode fixtures'}
if ($CheckHud) {
    node tooling/native-grid/check-mode-hud.mjs $Manifest
    if ($LASTEXITCODE) {throw 'Canvas and native counter mismatch'}
}
$used=@{}
foreach($case in $cases) {
    $name=$case.id
    if ($name -notmatch '^[a-z0-9-]{1,40}$' -or $used.ContainsKey($name)) {throw 'Invalid or duplicate case ID'}
    $used[$name]=$true
    foreach($item in $case.chart,$case.replay,$case.skin) {
        if (!$item.sha256 -or (Get-FileHash -LiteralPath $item.path).Hash -ne $item.sha256) {throw "Fixture mismatch for $name"}
    }
    $mode=[int]$case.chart.mode
    if ($mode -notin 1,2,3 -or $case.replay.mode -ne $mode) {throw "Invalid mode for $name"}
    # Replay the exact same offsets selected by validate-viewer.ps1. Each
    # return sample seeks ahead before revisiting the hit in the same process.
    $samples=@([pscustomobject]@{time=$case.time;file=$null})
    if ($FeedbackDir) {
        $folder=if ($case.webCase){$case.webCase}else{$name}
        if ($folder -notmatch '^[a-z0-9-]{1,40}$') {throw 'Invalid case folder'}
        $samples=@(Get-Content -LiteralPath (Join-Path $FeedbackDir "$folder/feedback-auto.json") -Raw|ConvertFrom-Json |ForEach-Object {$_})
        if (!$samples.Count -or $samples.Count -gt 24) {throw 'Invalid feedback sample count'}
    }
    foreach($sample in $samples) {
      $start=[int]$sample.time
      if ($start -lt 0 -or $start -gt 3600000) {throw 'Invalid sample time'}
      $label=$name
      if ($FeedbackDir) {
          if ($sample.file -notmatch '^auto-([a-z0-9]+-[0-9]+)\.png$') {throw 'Invalid feedback sample'}
          $label="$name-$($Matches[1])"
      }
      foreach($api in $Backend) {
        $control=$null
        $variants=if($FeedbackDir){'skin'}else{'default','skin'}
        if ($CheckFlyingNotes -and $mode -eq 1 -and (!$FeedbackDir -or $sample.offset -eq 140)) {
            $variants=@($variants)+@('grounded')
        }
        foreach($kind in $variants) {
            $prefix=Join-Path $dir "$label-$api-$kind"
            $inputs=@($case.chart.path,$case.replay.path)
            if ($kind -ne 'default') {$inputs+=$case.skin.path}
            $backwards=$ReturnSeek -or ($FeedbackDir -and $sample.file -match '^auto-(?:(?:300|max)-5|strike-6)\.png$')
            $flags=@()
            if ($backwards) {$flags+='--return-seek'}
            if ($kind -eq 'grounded') {$flags+='--no-flying-notes'}
            & $exe "--$api" @flags --snapshot-seek --viewer-trace $start ($start+1000) grid @inputs 2> "$prefix.log" | Set-Content -LiteralPath "$prefix.csv"
            if ($LASTEXITCODE) {throw "Capture failed for $prefix"}
            $log=Get-Content -LiteralPath "$prefix.log" -Raw
            if ($backwards -and $log -notmatch "Return seek [0-9.]+ to $start") {throw "Missing backward seek for $prefix"}
            if ($log -notmatch "Input mode=$mode frame counts=\[[1-9]" -or $log -match 'Replay raster fallback') {throw "Unexpected input or rendering path for $prefix"}
            if ($api -ne 'software' -and $log -notmatch "Desktop adapter [^\r\n]+ $api (DiscreteGpu|IntegratedGpu)") {throw "Wrong adapter for $prefix"}
            if ($kind -ne 'default' -and $log -notmatch 'Mode skin sprites=[1-9]\d* rejected=0') {throw "Missing or rejected mode assets for $prefix"}
            if ($log -notmatch '(?m)^Evidence ([^\r\n]+)') {throw "Missing images for $prefix"}
            $source=$Matches[1]
            foreach($view in 'main','grid') {
                Copy-Item -LiteralPath (Join-Path $source "$view.png") -Destination "$prefix-$view.png"
            }
            $hash=(Get-FileHash -LiteralPath "$prefix-main.png").Hash
            if ($control -eq $hash) {throw "Variant made no visible difference for $prefix"}
            $control=$hash
            "$label $api $kind $start $hash" |Tee-Object -FilePath "$dir/results.txt" -Append
        }
      }
    }
}
