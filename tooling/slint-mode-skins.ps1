# Record a real play and one local skin, plus the same play without skin assets.
param(
    [Parameter(Mandatory)][string]$Manifest,
    [Parameter(Mandatory)][string]$Output,
    [string]$Binary='target/release/toolbox-slint.exe'
)
$ErrorActionPreference='Stop'
$exe=(Resolve-Path -LiteralPath $Binary).Path
$data=Get-Content -LiteralPath $Manifest -Raw|ConvertFrom-Json
$dir=(New-Item -ItemType Directory $Output).FullName
$cases=@($data.cases)
if (!$cases.Count) {throw 'No mode fixtures'}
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
    $start=[int]$case.time
    foreach($backend in 'vulkan','software') {
        $control=$null
        foreach($kind in 'default','skin') {
            $prefix=Join-Path $dir "$name-$backend-$kind"
            $inputs=@($case.chart.path,$case.replay.path)
            if ($kind -eq 'skin') {$inputs+=$case.skin.path}
            & $exe "--$backend" --snapshot-seek --viewer-trace $start ($start+1000) grid @inputs 2> "$prefix.log" | Set-Content -LiteralPath "$prefix.csv"
            if ($LASTEXITCODE) {throw "Capture failed for $prefix"}
            $log=Get-Content -LiteralPath "$prefix.log" -Raw
            if ($log -notmatch "Input mode=$mode frame counts=\[[1-9]" -or $log -match 'Replay raster fallback') {throw "Unexpected input or rendering path for $prefix"}
            if ($backend -eq 'vulkan' -and $log -notmatch 'Desktop adapter [^\r\n]+ Vulkan (DiscreteGpu|IntegratedGpu)') {throw "No Vulkan hardware for $prefix"}
            if ($kind -eq 'skin' -and $log -notmatch 'Mode skin sprites=[1-9]\d* rejected=0') {throw "Missing or rejected mode assets for $prefix"}
            if ($log -notmatch '(?m)^Evidence ([^\r\n]+)') {throw "Missing images for $prefix"}
            $source=$Matches[1]
            foreach($view in 'main','grid') {
                Copy-Item -LiteralPath (Join-Path $source "$view.png") -Destination "$prefix-$view.png"
            }
            $hash=(Get-FileHash -LiteralPath "$prefix-main.png").Hash
            if ($control -eq $hash) {throw "Skin made no visible difference for $prefix"}
            $control=$hash
            "$name $backend $kind $start $hash" |Tee-Object -FilePath "$dir/results.txt" -Append
        }
    }
}
