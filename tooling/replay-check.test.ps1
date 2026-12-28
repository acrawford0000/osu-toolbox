# Synthetic offline contract for the live task. No desktop, GPU or local media required.
$ErrorActionPreference='Stop'
$csv=New-TemporaryFile
try {
    $rows=@(
        'chart_ms,views,submitted_us,main_after_render_us,grid_after_render_us,main_present,grid_present'
        '1000,5,100,200,250,Fifo,Fifo'
        '1001,5,1000,1300,1350,Fifo,Fifo'
        '1251,5,251000,251300,251350,Immediate,Mailbox'
        '1256,5,256000,256300,256350,Immediate,Mailbox'
        '1261,5,261000,261300,261350,Immediate,Mailbox'
        '1261,5,262000,262300,262350,Fifo,Fifo'
    )
    function Read-PlaybackSample([string]$Policy) {
        & "$PSScriptRoot/slint-viewer.ps1" -TraceCsv $csv.FullName -Layout grid -BeginMs 1000 -ExpectMode $Policy | ConvertFrom-Json
    }
    function Assert-ModeRejected([string]$Policy) {
        try { Read-PlaybackSample $Policy | Out-Null }
        catch {
            if ($_.Exception.Message -like 'Unexpected presentation mode*') {return}
            throw
        }
        throw "Accepted a mismatched $Policy frame"
    }
    $rows|Set-Content -LiteralPath $csv.FullName
    $ok=Read-PlaybackSample fast
    if ($ok.steady.mainUs.meanFps -ne 200 -or $ok.steady.gridUs.n -ne 2 -or
        $null -ne $ok.steady.windowSkewUs.meanFps -or $ok.steady.gridUs.overTwoRefreshes -ne 0) {
        throw 'Incorrect steady frame summary'
    }
    Assert-ModeRejected fifo
    $rows[4]=$rows[4].Replace('Mailbox','Fifo')
    $rows|Set-Content -LiteralPath $csv.FullName
    Assert-ModeRejected fast
    $rows.Replace('Immediate','Fifo').Replace('Mailbox','Fifo')|Set-Content -LiteralPath $csv.FullName
    $null=Read-PlaybackSample fifo
    'Replay trace checks passed'
} finally {
    Remove-Item -LiteralPath $csv.FullName
}
