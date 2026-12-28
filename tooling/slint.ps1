param(
    [ValidateSet('build','test','lint','capture','smoke','run','size','workflows','package','probe','gpu-test','verify')][string]$Task = 'build',
    [string]$App = '',
    [string]$Destination,
    [switch]$Software
)
$ErrorActionPreference='Stop'
Set-Location (Join-Path $PSScriptRoot '..')
# Cargo shares intermediates through build.build-dir. Keep host binaries checkout-local.
if (!$env:CARGO_TARGET_DIR) {
    $env:CARGO_TARGET_DIR=Join-Path (Get-Location).Path 'target'
}
$env:CARGO_PROFILE_RELEASE_LTO='false'
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS='16'
$env:CARGO_INCREMENTAL='0'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_PROFILE_TEST_DEBUG='0'
if ($Task -eq 'verify') {
    $env:CARGO_BUILD_JOBS='3'
    pnpm verify
    exit $LASTEXITCODE
}
$common=@('--release','--locked','-p','toolbox-slint','-j','4')
if ($Task -eq 'size') {
    $size=0
    $flags=[IO.EnumerationOptions]@{RecurseSubdirectories=$true;IgnoreInaccessible=$true;AttributesToSkip=[IO.FileAttributes]::ReparsePoint}
    foreach($file in [IO.DirectoryInfo]::new($env:CARGO_TARGET_DIR).EnumerateFiles('*',$flags)) { $size+=$file.Length }
    Write-Output "$env:CARGO_TARGET_DIR  $([math]::Round($size/1GB,2)) GiB logical size"
    exit 0
}
if ($Task -eq 'probe') { cargo build @common --bin replay-probe; exit $LASTEXITCODE }
if ($Task -eq 'gpu-test') { cargo test @common -p replay-renderer --lib -- --include-ignored; exit $LASTEXITCODE }
if ($Task -eq 'test') { cargo test @common -p replay-renderer -p replay-audio; exit $LASTEXITCODE }
if ($Task -eq 'lint') { cargo clippy @common -p replay-renderer -p replay-audio --all-targets -- -D warnings; exit $LASTEXITCODE }
node packages/ui/native/generate.mjs --check
if ($LASTEXITCODE) { exit $LASTEXITCODE }
cargo build @common
if ($LASTEXITCODE -or $Task -eq 'build') { exit $LASTEXITCODE }
$binary=Join-Path $env:CARGO_TARGET_DIR 'release/toolbox-slint.exe'
$standalone=@('beatmap-auditor','beatmap-explorer','chart','collection-manager','lyric-storyboard','medal-browser','playstyle-analyzer','replay-manager','replay-viewer','score-downloader','score-explorer','skin-studio','tournament-client')
if ($Task -eq 'package') {
    if (!$Destination) { throw 'Supply a new local Destination for the portable package' }
    $out=New-Item -ItemType Directory -Path $Destination
    $portable=Join-Path $out.FullName 'toolbox-slint.exe'
    Copy-Item -LiteralPath $binary -Destination $portable
    Copy-Item -LiteralPath 'packages/ui/native/Inter-LICENSE.txt' -Destination $out.FullName
    foreach ($name in $standalone) {
        Set-Content -LiteralPath (Join-Path $out.FullName "$name.cmd") -Encoding ascii -Value ('@start "" "%~dp0toolbox-slint.exe" --'+$name)
    }
    @('Native development build. Keep this folder together.',
      'Open toolbox-slint.exe or a standalone launcher. Use --software for CPU rendering.',
      'Native preferences live in dev.acrawford.osu-toolbox.slint under local app data.',
      'Account operations are opt-in and can affect shared login state. Do not use a live account in tests.',
      'Release parity remains under review. Keep backups of source data.') | Set-Content (Join-Path $out.FullName 'README.txt')
    & $portable --software --workflows
    if ($LASTEXITCODE) { throw 'Portable callback checks failed' }
    foreach ($name in $standalone) {
        & $portable --software "--$name" --workflows
        if ($LASTEXITCODE) { throw "Portable standalone check failed for $name" }
    }
    & $portable --smoke
    if ($LASTEXITCODE) { throw 'Portable keyboard smoke failed' }
    $zip=$out.FullName+'.zip'
    Compress-Archive -LiteralPath $out.FullName -DestinationPath $zip
    Get-FileHash -LiteralPath $zip,$portable
    exit 0
}
$options=@()
if ($Software) { $options+='--software' }
if ($Task -eq 'smoke') {
    & $binary @options --smoke
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    & $binary @options --lyric-storyboard --smoke
    exit $LASTEXITCODE
}
if ($App) {
    if ($App -notin $standalone) {throw 'Unknown standalone target'}
    $options+="--$App"
}
if ($Task -eq 'workflows') { $options+='--workflows' }
if ($Task -eq 'capture') { $options+='--capture' }
& $binary @options
exit $LASTEXITCODE
