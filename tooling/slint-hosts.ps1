param([string]$Binary,[string]$Folder)
$ErrorActionPreference='Stop'
$root=(New-Item -Type Directory -Path $Folder).FullName
$exe=(Resolve-Path -LiteralPath $Binary).Path
$apps=@('beatmap-auditor','beatmap-explorer','chart','collection-manager','lyric-storyboard','mapset-verifier','medal-browser','playstyle-analyzer','replay-manager','replay-viewer','score-downloader','score-explorer','skin-studio','tournament-client')
$failed=0
foreach($renderer in 'gpu','software'){
  $flags=@()
  if($renderer -eq 'software'){$flags+='--software'}
  foreach ($app in (@('toolbox')+$apps)) {
    if($app -eq 'mapset-verifier'){ continue }
    $parameters=@($flags)
    if($app -ne 'toolbox'){$parameters+="--$app"}
    $checks=@('workflows')
    if($app -in 'toolbox','lyric-storyboard'){$checks+='smoke'}
    if($app -in 'toolbox','replay-viewer','skin-studio'){$checks+='capture'}
    foreach ($test in $checks) {
      $log=Join-Path $root "$renderer-$app-$test.log"
      & $exe @parameters "--$test" 2>&1 | Set-Content -LiteralPath $log
      $code=$LASTEXITCODE
      $lines=Get-Content -LiteralPath $log
      if($test -eq 'workflows'){
        $expected=if($app -eq 'toolbox'){$apps}else{@($app)}
        foreach($id in $expected){if("Passed $id" -notin $lines){$code=1}}
      }
      if($code){$failed++}
      $line="$renderer $app $test $code"
      $line|Tee-Object -FilePath "$root/results.txt" -Append
      if($test -eq 'capture' -and !$code){
        $source=($lines|Where-Object {$_ -match '^Evidence '}) -replace '^Evidence ',''
        Copy-Item -LiteralPath $source -Recurse -Destination "$root/$renderer-$app"
      }
    }
  }
}
if($failed){throw "$failed failed tests"}
