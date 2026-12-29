# Run an interleaved comparison in isolated WebView2 profiles. Run from repo root.
param(
  [Parameter(Mandatory)][string]$Manifest,
  [Parameter(Mandatory)][string]$Media,
  [Parameter(Mandatory)][string]$Output,
  [Parameter(Mandatory)][string]$Lock,
  [ValidateSet('540','455','both')][string]$Height='both',
  [ValidateSet('AB','BA','ABBA','A','B')][string]$Order='ABBA',
  [ValidateRange(1,3)][int]$Depth=2,
  [switch]$Live,
  [switch]$ProfileGpu,
  [switch]$Layers,
  [switch]$MainLayer,
  [switch]$Solo,
  [switch]$Continuous,
  [switch]$Artwork
)
$ErrorActionPreference='Stop'
if ($Continuous -and $Live) { throw 'Use separate runs for live seeks and continuous playback' }
$dest=[IO.Path]::GetFullPath($Output,$pwd.Path)
$root=[IO.Path]::GetFullPath($pwd.Path)+[IO.Path]::DirectorySeparatorChar
if ($dest.StartsWith($root,[StringComparison]::OrdinalIgnoreCase) -or (Test-Path -LiteralPath $dest)) {
  throw 'Choose a fresh directory outside the checkout'
}
New-Item -ItemType Directory -Path $dest | Out-Null
$heights=if ($Height -eq 'both') {540,455} else {[int]$Height}
foreach ($h in $heights) {
  $lease=$null
  while (!$lease) {
    try {
      $lease=[IO.File]::Open($Lock,[IO.FileMode]::OpenOrCreate,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
    } catch [IO.IOException] {
      if (($_.Exception.HResult -band 65535) -notin 32,33) { throw }
      Start-Sleep -Seconds 5
    }
  }
  try {
    for ($i=0; $i -lt $Order.Length; $i++) {
      $variant=$Order[$i]
      $path=Join-Path $dest "$h-$i-$variant"
      $options=@('--unlimited')
      if ($h -eq 455) { $options+='--tile-height=455' }
      if ($variant -eq 'A') { $options+='--recovery-control' }
      elseif ($Depth -ne 2) { $options+="--beam=$Depth" }
      if ($Artwork) { $options+='--artwork' }
      if ($Continuous) { $options+='--continuous' }
      if ($MainLayer -and $variant -eq 'B') { $options+='--main-layer' }
      if ($Layers -and $variant -eq 'B') { $options+='--layers' }
      if ($Live -and $i -eq $Order.IndexOf($variant)) { $options+='--live' }
      if ($ProfileGpu -and $i -eq $Order.IndexOf($variant)) { $options+='--profile' }
      Write-Host "$(Get-Date -Format o) $h px / $variant / trial group $i"
      node tooling/slint-reference-grid.mjs --current $Manifest $Media $path @options
      if ($LASTEXITCODE) { throw 'WebView2 comparison failed' }
      $result=Get-Content -LiteralPath (Join-Path $path 'summary.json') -Raw | ConvertFrom-Json
      if (!$result.environment.matchedSizes -or
        ($result.environment.grid.renderers -join ',') -ne 'WebGPU' -or
        ($result.environment.solo.renderers -join ',') -ne 'WebGPU') { throw 'Wrong backing size or backend' }
    }
    if ($Solo) {
      $options=@('--unlimited','--solo')
      if ($MainLayer) { $options+='--main-layer' }
      if ($Layers) { $options+='--layers' }
      if ($Continuous) { $options+='--continuous' }
      if ($Artwork) { $options+='--artwork' }
      node tooling/slint-reference-grid.mjs --current $Manifest $Media (Join-Path $dest solo) @options
      if ($LASTEXITCODE) { throw 'WebView2 solo comparison failed' }
      $Solo=$false
    }
    if ($Live -and $Order.Contains('A') -and $Order.Contains('B')) {
      $a=Join-Path $dest "$h-$($Order.IndexOf('A'))-A"
      $b=Join-Path $dest "$h-$($Order.IndexOf('B'))-B"
      node tooling/beam-pixels.mjs $a $b (Join-Path $dest "pixels-$h.json")
      if ($LASTEXITCODE) { throw 'Live pixel comparison failed' }
    }
  } finally {
    $lease.Dispose()
  }
}
node tooling/beam-report.mjs $dest
if ($LASTEXITCODE) { throw 'Comparison analysis failed' }
