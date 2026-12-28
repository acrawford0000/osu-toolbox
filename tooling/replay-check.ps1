# Run serially on an idle desktop. All fixture manifests stay local.
param(
    [Parameter(Mandatory)][string]$Manifest,
    [string]$Binary,
    [string]$Output=".toolbox-work/replay-$(Get-Date -Format yyyyMMdd-HHmmss)",
    [ValidateSet('vulkan','dx12')][string]$Backend='vulkan',
    [ValidateRange(1,10)][int]$Trials=1,
    [string]$ModeSkins,
    [string]$PngjsPath,
    [string]$Media,
    [switch]$Full
)
$ErrorActionPreference='Stop'
$dir=(New-Item -ItemType Directory -Path $Output).FullName
$revision=git -C "$PSScriptRoot/.." rev-parse HEAD
if ($LASTEXITCODE) {throw 'Missing checkout revision'}
$Manifest=(Resolve-Path -LiteralPath $Manifest).Path
if (!$Binary) {
    & pwsh -NoProfile -File "$PSScriptRoot/slint.ps1" package -Destination "$dir/build" *> "$dir/build.log"
    if ($LASTEXITCODE) {throw "Package failed. See $dir/build.log"}
    $Binary="$dir/build/toolbox-slint.exe"
}
$exe=(Resolve-Path -LiteralPath $Binary).Path
$hash=(Get-FileHash -LiteralPath $exe).Hash
[ordered]@{
    checkout=$revision;externalBinary=[bool]$PSBoundParameters.Binary;sha256=$hash
    fixtureHash=(Get-FileHash -LiteralPath $Manifest).Hash;backend=$Backend
    trials=$Trials;full=$Full.IsPresent;media=[bool]$Media;modeSkins=[bool]$ModeSkins
    metric='AfterRendering callbacks before presentation. All four tiles use one grid callback.'
}|ConvertTo-Json|Set-Content "$dir/check.json"
function Invoke-ViewerCase([string]$Name,[string[]]$Flags) {
    if ((Get-FileHash -LiteralPath $exe).Hash -ne $hash) {throw 'Executable changed during check'}
    & pwsh -NoProfile -File "$PSScriptRoot/slint-viewer.ps1" -Manifest $Manifest -Binary $exe -Output "$dir/$Name" -Backend $Backend -Trials 1 @Flags *> "$dir/$Name.log"
    if ($LASTEXITCODE) {throw "Viewer failed. See $dir/$Name.log"}
    foreach ($layout in 'solo','grid') {
        $path="$dir/$Name/0-$layout.json"
        if (!(Test-Path -LiteralPath $path)) {continue}
        $record=Get-Content -Raw -LiteralPath $path|ConvertFrom-Json
        foreach ($view in 'main','grid') {
            if ($view -eq 'grid' -and $layout -eq 'solo') {continue}
            $v=$record.steady."$($view)Us"
            if (!$v.n) {throw "Missing sustained samples for $Name $view"}
            [pscustomobject]@{
                run=$Name;layout=$layout;view=$view;fps=$v.meanFps;n=$v.n
                p50Us=$v.p50;p95Us=$v.p95;p99Us=$v.p99;worstUs=$v.worst
                over144Hz=$v.over144Hz;over13_89ms=$v.overTwoRefreshes;over33ms=$v.over33ms
                duplicates=$record.duplicates;skewP99Us=$record.steady.windowSkewUs.p99
                encodeP99Us=$record.steady.encodeToSubmitUs.p99
            } | Export-Csv "$dir/results.csv" -Append
            Write-Host "$Name $layout $view $($v.meanFps) FPS, p99 $($v.p99) us"
        }
    }
}
$base=@('-Pump','-GridOnly','-MatchSurfaces','-BeginMs','236000','-EndMs','240271')
for ($i=0;$i -lt $Trials;$i++) {
    $order=if($i%2){'fast','sync'}else{'sync','fast'}
    foreach ($policy in $order) {
        $flags=$base
        if ($policy -eq 'fast') {$flags+='-Uncapped'}
        Invoke-ViewerCase "$i-$policy" $flags
    }
}
if ($Full) {
    Invoke-ViewerCase mayday @('-Pump','-EndMs','240271')
    Invoke-ViewerCase serious @('-Pump','-Case','serious','-EndMs','69996')
}
if ($Media) {
    Invoke-ViewerCase media @('-Pump','-Media',$Media,'-EndMs','240271')
    foreach ($t in 212000,226959,230662,239950) {
        Invoke-ViewerCase "seek-$t" @('-Media',$Media,'-SnapshotSeek','-BeginMs',"$t")
    }
}
if ($ModeSkins) {
    & pwsh -NoProfile -File "$PSScriptRoot/slint-mode-skins.ps1" -Manifest $ModeSkins -Binary $exe -Output "$dir/art" *> "$dir/art.log"
    if ($LASTEXITCODE) {throw "Mode check failed. See $dir/art.log"}
    $bad=@()
    $captures=@(Get-ChildItem "$dir/art" -Filter '*-vulkan-*.png')
    $cases=(Get-Content -Raw -LiteralPath $ModeSkins | ConvertFrom-Json).cases
    if ($captures.Count -ne 4*@($cases).Count) {throw 'Incomplete mode screenshot set'}
    foreach ($file in $captures) {
        $pair=$file.BaseName.Replace('-vulkan-','-')
        $cpu=$file.FullName.Replace($file.Name,$file.Name.Replace('-vulkan-','-software-'))
        $opts=if ($PngjsPath) {@('-PngjsPath',$PngjsPath)}else{@()}
        & pwsh -NoProfile -File "$PSScriptRoot/slint-compare.ps1" -Reference $cpu -Candidate $file.FullName -ReferenceSource "CPU $pair" -CandidateSource "Vulkan $pair" -Output "$dir/$pair" @opts *> "$dir/$pair.log"
        if ($LASTEXITCODE -gt 1) {throw "Image comparison failed. See $dir/$pair.log"}
        $stats=Get-Content -Raw "$dir/$pair/stats.json"|ConvertFrom-Json
        if ($null -eq $stats.meanAbsoluteChannelDelta -or $stats.meanAbsoluteChannelDelta -gt 1) {$bad+=$pair}
    }
    if ($bad.Count) {throw "Inspect divergent captures (mean RGBA delta above 1): $bad"}
}
Write-Host "Results in $dir/results.csv"
