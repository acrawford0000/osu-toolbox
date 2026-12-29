# Run matching WebView2 captures with private, digest-verified fixture manifests.
param(
    [Parameter(Mandatory)][string]$Manifest,
    [Parameter(Mandatory)][string]$Modes,
    [Parameter(Mandatory)][string]$Output,
    [string[]]$AdditionalMania=@(),
    [string]$Reference,
    [switch]$Stepmania,
    [switch]$Health,
    [switch]$Extended,
    [switch]$ExtendedOnly
)
$ErrorActionPreference='Stop'
$env:GRID_MANIFEST=(Resolve-Path -LiteralPath $Manifest).Path
$env:REPLAY_CHECK=(Resolve-Path -LiteralPath 'target/debug/examples/replay_check.exe').Path
$root=[IO.Path]::GetFullPath($Output,$pwd.Path)
if ($root.StartsWith($pwd.Path+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase) -or (Test-Path -LiteralPath $root)) {throw 'Choose a fresh evidence folder outside the checkout'}
New-Item -ItemType Directory -Path $root | Out-Null
function Invoke-ViewerCase([string]$Name,[string]$Source,[string[]]$Flags) {
    $env:GRID_MODES=(Resolve-Path -LiteralPath $Source).Path
    $env:REPLAY_PARITY_DIR=(New-Item -ItemType Directory -Path (Join-Path $root $Name)).FullName
    Write-Host "Checking $Name"
    if($Health){$Flags+='--health'}
    node tooling/native-grid/check-viewer.mjs @Flags *> (Join-Path $root "$Name.log")
    if($LASTEXITCODE){Get-Content (Join-Path $root "$Name.log") -Tail 15;throw "$Name failed"}
}
if(!$ExtendedOnly){
    $mania=@('--focus=mania4','--feedback')
    if($Stepmania) {$mania+='--stepmania'}
    Invoke-ViewerCase 'mania' $Modes $mania
    if($Stepmania) {
        Invoke-ViewerCase 'before' $Modes @('--focus=mania4','--focus-ms=23353')
        Invoke-ViewerCase 'release' $Modes @('--focus=mania4','--focus-ms=23438')
    }
    $i=0
    foreach($case in $AdditionalMania) {
        $i++
        Invoke-ViewerCase "mania-$i" $case $mania
    }
    Invoke-ViewerCase 'taiko' $Modes @('--focus=taiko','--feedback')
    Invoke-ViewerCase 'standard' $Modes @('--feedback','--sample-ms=212000')
}
if($Extended -or $ExtendedOnly){
    foreach($variant in 'standalone','software','eight','mixed','field-mods','hidden','catch-mods','spinner'){
        Invoke-ViewerCase $variant $Modes @("--$variant")
    }
}
if($Reference -and !$ExtendedOnly){
    $pairs=@{}
    foreach($window in 'main','grid'){
        $case=if($window -eq 'main'){'mania'}else{'standard'}
        foreach($engine in 'auto','canvas','shared-gl'){
            $pairs["$window-$engine"]="$case/$window-$engine.png"
        }
    }
    if($Stepmania){$pairs.blue='before/main-auto.png';$pairs.release='release/main-auto.png'}
    $report=foreach($key in $pairs.Keys|Sort-Object){
        $prior=(Get-FileHash -LiteralPath (Join-Path $Reference "Tauri-$key.png")).Hash
        $current=(Get-FileHash -LiteralPath (Join-Path $root $pairs[$key])).Hash
        [pscustomobject]@{frame=$key;identical=$current -eq $prior;current=$current;reference=$prior}
    }
    $report|ConvertTo-Json|Set-Content -LiteralPath (Join-Path $root 'references.json')
    $report|Format-Table frame,identical
}
