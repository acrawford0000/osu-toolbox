# Offline native counterparts of viewer-ui.mjs. Use a private output directory.
param(
    [Parameter(Mandatory)][string]$Manifest,
    [Parameter(Mandatory)][string]$Binary,
    [Parameter(Mandatory)][string]$Media,
    [string]$Modes,
    [string]$Probe,
    [switch]$Workflows,
    [ValidateSet('software','automatic','vulkan','dx12')][string]$Backend='software',
    [Parameter(Mandatory)][string]$Output
)
$ErrorActionPreference='Stop'
$case=(Get-Content -Raw -LiteralPath $Manifest | ConvertFrom-Json).mayday
$background=(Get-Content -Raw -LiteralPath $Media | ConvertFrom-Json).background
$dir=New-Item -ItemType Directory -Path $Output
function Save-ViewerPair($Name, $Size, $Chart, $Recording, $Skin, $Time, $Backdrop) {
    $inputs = @($Chart, $Recording, $Skin)
    if ($Backdrop) { $inputs += $Backdrop }
    foreach ($item in $inputs) {
        if (!$item.sha256 -or (Get-FileHash -LiteralPath $item.path).Hash -ne $item.sha256) {
            throw 'Fixture changed'
        }
    }
    $flags = @('--snapshot-seek', '--capture', "--size=$Size")
    if ($Backend -ne 'automatic') { $flags += "--$Backend" }
    if ($Name.StartsWith('standalone-')) { $flags += '--replay-viewer' }
    if ($Size -eq '480x800') { $flags += '--light' }
    $log = Join-Path $dir.FullName "$Name.log"
    $paths = $inputs.path
    & $Binary @flags --snapshot-single --snapshot-search --viewer-trace $Time ($Time + 1) solo @paths 2>&1 | Set-Content $log
    if ($LASTEXITCODE) { throw "Viewer failed. See $log" }
    if ($Backend -ne 'software') {
        $api = if ($Backend -eq 'automatic') { '(Vulkan|Dx12|Metal|Gl)' } else { $Backend }
        if (!(Select-String -Path $log -Quiet -Pattern "Desktop adapter .+ $api ") -or
            (Select-String -Path $log -Quiet -Pattern 'Replay raster fallback')) {
            throw "Expected hardware playback for $Name"
        }
    }
    $evidence = @(Select-String -Path $log -Pattern '^Evidence (.*)$')
    if ($evidence.Count -ne 1 -or !(Select-String -Path $log -Quiet -Pattern '^Search verified rows=[1-9][0-9]* artwork=(true|false) stats=true')) {
        throw "Expected one capture with populated search and beatmap stats. See $log"
    }
    if ($Backdrop -and !(Select-String -Path $log -Quiet -Pattern 'artwork=true')) {
        throw "Missing replay cover. See $log"
    }
    $path = $evidence[0].Matches[0].Groups[1].Value
    foreach ($screen in 'main', 'options', 'windows', 'search') {
        Copy-Item -LiteralPath (Join-Path $path "$screen.png") -Destination (Join-Path $dir.FullName "$Name-$screen.png")
    }
    Write-Output "Captured $Name"
}
foreach ($shell in 'standalone', 'toolbox') {
    $index = 0
    foreach ($size in '1440x900', '480x800', '1150x733') {
        $slot = $case.cells[$index++]
        $name = $shell + '-' + $size.Split('x')[0]
        Save-ViewerPair $name $size $case.chart $slot.replay $slot.skin 212000 $background
    }
    if ($Modes) {
        $taiko = (Get-Content -Raw -LiteralPath $Modes | ConvertFrom-Json).cases | Where-Object id -eq taiko | Select-Object -First 1
        if (!$taiko) { throw 'No taiko fixture' }
        Save-ViewerPair "$shell-taiko" '1440x900' $taiko.chart $taiko.replay $taiko.skin ([int]$taiko.time) $null
    }
}

if ($Workflows) {
    $cases = @('viewer','toolbox-viewer')
    if ($Backend -ne 'software') { $cases += '--gpu' }
    python tooling/slint-navigation.py $Binary @cases *> (Join-Path $dir.FullName 'navigation.log')
    if ($LASTEXITCODE) { throw "Navigation failed. See $Output/navigation.log" }
}
if ($Probe) {
    $reference = Join-Path $dir.FullName 'reference'
    node tooling/viewer-ui.mjs $Manifest $Media $Probe $reference
    if ($LASTEXITCODE) { throw "Tauri capture failed" }
    node tooling/viewer-ui-report.mjs $reference $dir.FullName (Join-Path $dir.FullName 'comparison.html')
    if ($LASTEXITCODE) { throw "Comparison failed" }
}
