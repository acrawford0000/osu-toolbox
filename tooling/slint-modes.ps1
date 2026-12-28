param(
 [Parameter(Mandatory)][string]$Manifest,
 [Parameter(Mandatory)][string]$Output,
 [string]$Binary='target/release/toolbox-slint.exe'
)
$ErrorActionPreference='Stop'
$data=(Get-Content -Raw -LiteralPath $Manifest | ConvertFrom-Json).fixtures
$dir=(New-Item -Type Directory -Path $Output).FullName
$exe=(Resolve-Path -LiteralPath $Binary).Path
$failed=0
foreach ($name in 'taiko','catch','mania'){
 $n=0
 if (@($data.$name).Count -lt 2){throw "Missing $name recordings"}
 foreach($case in $data.$name){
    $n++
    $mode=@('standard','taiko','catch','mania').IndexOf($name)
    foreach($file in $case.chart,$case.replay){
       if($file.mode -ne $mode -or !$file.sha256 -or (Get-FileHash -LiteralPath $file.path).Hash -ne $file.sha256){throw "Manifest mismatch $name $n"}
    }
    if($case.replay.legacyMods -ne 0){throw 'Expected unmodified input'}
    $map=$case.chart.path
    $times=@()
    $inObjects=$false
    foreach($line in [IO.File]::ReadLines($map)){
       if($line.Trim() -eq '[HitObjects]'){$inObjects=$true;continue}
       if($inObjects -and $line -match '^-?\d+,-?\d+,(\d+),'){$times+=[int]$Matches[1]}
    }
    if(!$times.Count){throw "No objects $name $n"}
    $peak=0;$left=0;$start=0
    for($i=0;$i -lt $times.Count;$i++){
       while($times[$i]-$times[$left] -gt 2000){$left++}
       if($i-$left+1 -gt $peak){$peak=$i-$left+1;$start=[Math]::Max(0,$times[$left]-500)}
    }
    foreach($layout in 'solo','grid'){
       $id="$name-$n-$layout"
       $prefix=Join-Path $dir $id
       & $exe --viewer-trace $start ($start+3000) $layout $map $case.replay.path 2> "$prefix.log" | Set-Content -LiteralPath "$prefix.csv"
       $code=$LASTEXITCODE
       $counts=Select-String -LiteralPath "$prefix.log" -Pattern "Input mode=$mode frame counts=\[[1-9]\d*, 0, 0, 0\]"
       $rows=@(Import-Csv -LiteralPath "$prefix.csv"|Where-Object {[double]$_.chart_ms -gt $start})
       $views=if ($layout -eq 'solo'){1}else{5}
       $bad=@($rows|Where-Object {$_.views -ne $views -or [long]$_.main_after_render_us -le 0 -or ($views -eq 5 -and [long]$_.grid_after_render_us -le 0)})
       $pass=(!$code -and $counts -and $rows.Count -ge 2 -and !$bad.Count)
       if(!$pass){$failed++}
       "$id pass=$pass exit=$code peak=$peak start=$start frames=$($rows.Count) incomplete=$($bad.Count)" | Tee-Object -FilePath "$dir/results.txt" -Append
    }
 }
}
if($failed){throw "$failed mode checks failed"}
