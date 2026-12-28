param([Parameter(Mandatory)][string]$Fixtures,[Parameter(Mandatory)][string]$Exe,
  [Parameter(Mandatory)][string]$OutputDirectory,
  [ValidateSet('mayday','serious')][string]$Case='mayday')
$ErrorActionPreference='Stop'
foreach($flag in 'GRID_CONTROL','GRID_PAUSED_MS','GRID_CPU','GRID_TEST_LOSS','GRID_TEST_MINIMIZE'){
    if(Test-Path "Env:$flag"){throw "Clear $flag before timing"}
}
$data=Get-Content -LiteralPath $Fixtures -Raw | ConvertFrom-Json
$items=@($data.$Case.chart)
if($Case -eq 'mayday') {
    $items+=@($data.mayday.cells[0..2].replay)+@($data.mayday.cells.skin)
}
foreach($item in $items){
    if(!(Test-Path -LiteralPath $item.path -PathType Leaf) -or (Get-FileHash -LiteralPath $item.path).Hash -ne $item.sha256){throw 'Fixture changed'}
}
$paths=@($items.path)
$null=New-Item -ItemType Directory -Force -Path $OutputDirectory
$prefix=Join-Path $OutputDirectory $Case
$monitor=$null
try {
    if(Get-Command nvidia-smi -ErrorAction SilentlyContinue){
        $monitor=Start-Process -FilePath nvidia-smi -ArgumentList '--query-gpu=timestamp,utilization.gpu,memory.used','--format=csv,noheader,nounits','-lms','250' -RedirectStandardOutput "$prefix.adapter.csv" -WindowStyle Hidden -PassThru
    }
    $psi=[System.Diagnostics.ProcessStartInfo]::new((Resolve-Path -LiteralPath $Exe).Path)
    $psi.UseShellExecute=$false
    $psi.CreateNoWindow=$true
    $psi.RedirectStandardOutput=$true
    $psi.RedirectStandardError=$true
    $psi.ArgumentList.Add($Case)
    foreach($path in $paths){$psi.ArgumentList.Add($path)}
    $task=[Diagnostics.Process]::Start($psi)
    $out=$task.StandardOutput.ReadToEndAsync()
    $err=$task.StandardError.ReadToEndAsync()
    $samples=while (!$task.WaitForExit(250)){
        $task.Refresh()
        if($task.HasExited){break}
        if(([DateTime]::Now-$task.StartTime).TotalSeconds -gt 80){$task.Kill();throw 'timeout'}
        [pscustomobject]@{time=[DateTime]::Now.ToString('o');cpuMs=$task.TotalProcessorTime.TotalMilliseconds;workingSet=$task.WorkingSet64;peak=$task.PeakWorkingSet64}
    }
    $samples|Export-Csv -Path "$prefix.process.csv"
    $out.Result|Set-Content -Path "$prefix.csv"
    $err.Result|Set-Content -Path "$prefix.log"
    $err.Result
    if($task.ExitCode -ne 0 -or $err.Result -match 'error:|fallback:' -or $out.Result -match 'partial,' -or $out.Result -notmatch 'gpu,0,'){throw 'Invalid hardware run'}
    $rows=$out.Result -split "\r?\n" | Where-Object {$_ -like 'gpu,*'}
    $begin,$end=if($Case -eq 'mayday'){210000,240271}else{43500,69996}
    if([double]($rows[0].Split(',')[2]) -gt $begin+100 -or [double]($rows[-1].Split(',')[2]) -lt $end-100){
        throw 'Truncated time range'
    }
} finally {if($monitor -and !$monitor.HasExited){$monitor.Kill()}}
