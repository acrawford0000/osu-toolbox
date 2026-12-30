param(
    [Parameter(Mandatory,ParameterSetName="Capture")][string]$Manifest,
    [Parameter(Mandatory,ParameterSetName="Capture")][string]$Output,
    [ValidateSet('mayday','serious')][string]$Case='mayday',
    [ValidateRange(1,10)][int]$Trials=3,
    [switch]$Short,
    [string]$Media,
    [switch]$Audible,
    [switch]$DefaultSkin,
    [ValidateSet('vulkan','dx12','software')][string]$Backend='vulkan',
    [switch]$Pump,
    [switch]$Uncapped,
    [switch]$Unlimited,
    [switch]$SlowReplay,
    [ValidateSet(30,110)][int]$DelayMs=30,
    [switch]$Mailbox,
    [ValidateSet(1,2)][int]$StreamDepth=2,
    [switch]$Stream,
    [switch]$GpuHud,
    [Parameter(ParameterSetName="Capture")][switch]$CheckHudLayout,
    [switch]$SlintHud,
    [switch]$FullGrid,
    [string]$Binary,
    [switch]$SnapshotSeek,
    [switch]$ReturnSeek,
    [Parameter(ParameterSetName="Capture")][string]$FeedbackDir,
    [switch]$SnapshotPerformance,
    [switch]$SnapshotWindowed,
    [switch]$MatchSurfaces,
    [switch]$GridOnly,
    [switch]$Interleave,
    [ValidateRange(0,599999)][int]$BeginMs,
    [ValidateRange(1,600000)][int]$EndMs,
    [Parameter(ParameterSetName="Offline")][ValidateSet("fifo","fast")][string]$ExpectMode,
    [Parameter(Mandatory,ParameterSetName="Offline")][string]$TraceCsv,
    [Parameter(Mandatory,ParameterSetName="Offline")][ValidateSet('solo','grid')][string]$Layout
)
$ErrorActionPreference='Stop'
$begin=if ($PSBoundParameters.ContainsKey('BeginMs')){$BeginMs}elseif ($Case -eq 'mayday'){210000}else{43500}
$end=if ($Short){$begin+4000}elseif ($EndMs){$EndMs}else{600000}
if ($end -le $begin -or ($Short -and $EndMs)){throw 'Invalid end time or conflicting short schedule'}

function Measure-ReplayIntervals([long[]]$Samples){
    if (!$Samples.Count){return [ordered]@{n=0;p50=$null;p95=$null;p99=$null;worst=$null;meanFps=0;overTwoRefreshes=0;over143Hz=0;over144Hz=0;over33ms=0}}
    [array]::Sort($Samples)
    $n=$Samples.Count
    $over143=$over144=$over33=$two=0
    [long]$total=0
    foreach ($sample in $Samples) {
        $total+=$sample
        if ($sample -gt (2000000/144)) {$two++}
        if ($sample -gt (1000000/143)) {$over143++}
        if ($sample -gt (1000000/144)) {$over144++}
        if ($sample -gt 33000) {$over33++}
    }
    [ordered]@{
        n=$n
        p50=$Samples[[math]::Ceiling($n*.5)-1]
        p95=$Samples[[math]::Ceiling($n*.95)-1]
        p99=$Samples[[math]::Ceiling($n*.99)-1]
        worst=$Samples[-1]
        meanFps=if($total){[Math]::Round(1000000*$n/$total,2)}else{0}
        overTwoRefreshes=$two
        over143Hz=$over143;over144Hz=$over144;over33ms=$over33
    }
}

function Measure-ReplayTrace($Path,$Mode,$Trial,$StartMs,$WithAudio,$Expected,$StopMs) {
    $rows=@(Import-Csv -LiteralPath $Path)
    if (!$rows.Count) {throw 'Empty replay trace'}
    $columns=$rows[0].PSObject.Properties.Name
    if ($null -eq $WithAudio) {$WithAudio=($columns -contains 'drift_ms' -and $columns -contains 'corrections')}
    $linked=$Mode -eq 'grid'
    $views=if ($linked){5}else{1}
    $metrics=@('mainUs')
    if ($linked) {$metrics+='gridUs','windowSkewUs'}
    if ($WithAudio) {$metrics+='audioDriftUs'}
    $hasAck=$WithAudio -and ($columns -contains 'audio_observation')
    if ($hasAck) {$metrics+='acknowledgedResidualUs'}
    $previousObservation=0
    $pendingRows=0
    if ($columns -contains 'encode_start_us') {$metrics+='encodeToSubmitUs'}
    if ($columns -contains 'pump_us') {$metrics+='pumpUs'}
    $startup=[ordered]@{}
    $steady=[ordered]@{}
    foreach ($metric in $metrics) {
        $startup[$metric]=[Collections.Generic.List[long]]::new()
        $steady[$metric]=[Collections.Generic.List[long]]::new()
    }

    # Loading can draw an unlinked fixture before the seek and layout take effect.
    $previousChart=$StartMs
    $prepared=$null
    $first=$last=$paused=$null
    for ($index=0; $index -lt $rows.Count; $index++) {
        $row=$rows[$index]
        if ([string]::IsNullOrWhiteSpace($row.chart_ms) -or !([double]$row.chart_ms -ge 0 -and [double]$row.chart_ms -lt [double]::PositiveInfinity)) {
            throw "Invalid chart time at row $index"
        }
        $chart=[double]$row.chart_ms
        $loading=!$prepared -and ($chart -lt $StartMs -or
            ($StartMs -eq 0 -and $chart -eq 0 -and $linked -and $row.views -eq '1'))
        if (!$loading -and !$prepared -and $chart -ne $StartMs) {throw "Missing prepared start at $StartMs ms"}
        $hasGrid=$row.views -eq '5'
        $submit=[long]$row.submitted_us
        $main=[long]$row.main_after_render_us
        $grid=[long]$row.grid_after_render_us
        if ((!$loading -and $row.views -ne "$views") -or $row.views -notin '1','5' -or
            $row.main_after_render_us -notmatch '^[0-9]+$' -or $row.submitted_us -notmatch '^[0-9]+$' -or
            $main -le 0 -or $main -lt $submit -or ($hasGrid -and ($row.grid_after_render_us -notmatch '^[0-9]+$' -or $grid -le 0 -or $grid -lt $submit))) {
            throw "Invalid submission, redraw or view count at row $index"
        }
        if ($index -gt 0 -and $submit -le $previousRedraw) {
            throw "Redraw overlaps next submission at row $index"
        }
        $previousRedraw=if ($hasGrid) {[math]::Max($main,$grid)}else{$main}
        if ($loading) {continue}
        if (!$prepared) {
            $prepared=$row
            $preparedIndex=$index
            continue
        }
        # The stop request can switch the two windows back to FIFO on
        # consecutive redraws. Keep the terminal intervals in the timings,
        # but require the requested mode only during the playback window.
        if ($Expected -and $chart -gt $StartMs+250 -and $chart -lt $StopMs -and $index -lt $rows.Count-1 -and
            ($row.main_present -notmatch $Expected -or ($linked -and $row.grid_present -notmatch $Expected))) {
            throw "Unexpected presentation mode in $Mode at row $index ($chart ms): $($row.main_present) / $($row.grid_present)"
        }
        if ($chart -lt $previousChart) {throw "Clock moved backwards at row $index"}
        if ($chart -eq $previousChart) {
            if (!$last -or $index -ne $rows.Count-1) {throw "Interior duplicate at row $index"}
            $paused=$row
            break
        }

        $bucket=if ($chart -gt $StartMs+250) {$steady}else{$startup}
        # Keep the first redraw latency separate from playback cadence. Assign
        # intervals by their starting frame so a startup stall stays in startup.
        if ($last) {
            $previousBucket.mainUs.Add($main-[long]$last.main_after_render_us)
            if ($linked) {$previousBucket.gridUs.Add($grid-[long]$last.grid_after_render_us)}
        } else {
            $first=$row
        }
        if ($linked) {$bucket.windowSkewUs.Add([math]::Abs($main-$grid))}
        if ($WithAudio) {
            if ([string]::IsNullOrWhiteSpace($row.drift_ms) -or $row.corrections -notmatch '^[0-9]+$') {throw "Missing audio telemetry at row $index"}
            if ($hasAck) {
                if ($row.seek_requested -notmatch '^\d+$' -or $row.seek_applied -notmatch '^\d+$' -or $row.audio_observation -notmatch '^\d+$' -or [string]::IsNullOrWhiteSpace($row.residual_ms) -or ![double]::IsFinite([double]$row.residual_ms)) {throw "Invalid seek counters at row $index"}
                if ($row.seek_requested -ne $row.seek_applied) {$pendingRows++}
                elseif ([long]$row.audio_observation -gt $previousObservation) {
                    $bucket.acknowledgedResidualUs.Add([long]([math]::Abs([double]$row.residual_ms)*1000))
                }
                $previousObservation=[long]$row.audio_observation
            }
            $bucket.audioDriftUs.Add([long]([math]::Abs([double]$row.drift_ms)*1000))
        }
        if ($bucket.Contains('encodeToSubmitUs') -and $row.encode_start_us -ne '') {
            $encode=[long]$row.encode_start_us
            if ($encode -lt 0 -or $encode -gt $submit) {throw "Invalid encode start at row $index"}
            $bucket.encodeToSubmitUs.Add($submit-$encode)
        }
        if ($bucket.Contains('pumpUs') -and $row.pump_us -ne '') {
            $tick=[long]$row.pump_us
            if ($tick -lt 0 -or $tick -gt $submit) {throw "Invalid frame start at row $index"}
            $bucket.pumpUs.Add($submit-$tick)
        }
        $last=$row
        $previousChart=$chart
        $previousBucket=$bucket
    }
    if (!$prepared) {throw "Missing prepared start at $StartMs ms"}
    if (!$first -or $first -eq $last) {throw 'No playback intervals'}
    $summary=[ordered]@{
        trial=$Trial;layout=$Mode;firstMs=$first.chart_ms;lastMs=$last.chart_ms
        duplicates=0;terminalPausedRow=$paused;preparationRows=$preparedIndex
        preparedToFirstMainUs=([long]$first.main_after_render_us-[long]$prepared.main_after_render_us)
        startup=$startup;steady=$steady
    }
    if ($linked) {$summary.preparedToFirstGridUs=[long]$first.grid_after_render_us-[long]$prepared.grid_after_render_us}
    foreach ($metric in $metrics) {
        $all=$startup[$metric].ToArray()+$steady[$metric].ToArray()
        $startup[$metric]=Measure-ReplayIntervals $startup[$metric]
        $steady[$metric]=Measure-ReplayIntervals $steady[$metric]
        $summary[$metric]=Measure-ReplayIntervals $all
        if ($metric -notin 'mainUs','gridUs') {
            foreach ($entry in $startup[$metric],$steady[$metric],$summary[$metric]) {
                $entry.Remove('meanFps')
                $entry.Remove('overTwoRefreshes')
            }
        }
    }
    if ($WithAudio) {
        if ($hasAck) {
            $summary.seekPendingRows=$pendingRows
            if (!$summary.acknowledgedResidualUs.n) {throw "No acknowledged audio clock samples"}
        }
        $summary.initialDriftMs=$first.drift_ms
        $summary.audioDriftUs=$steady.audioDriftUs
        $summary.audioCorrections=$last.corrections
    }
    $summary
}

if ($PSCmdlet.ParameterSetName -eq 'Offline') {
    $expected=switch ($ExpectMode) {
        'fifo' {'^Fifo$'}
        'fast' {'^(Immediate|Mailbox)$'}
    }
    Measure-ReplayTrace $TraceCsv $Layout 0 $begin $null $expected $end | ConvertTo-Json -Depth 4
    return
}

$manifestPath=(Resolve-Path -LiteralPath $Manifest).Path
$data=Get-Content -Raw -LiteralPath $manifestPath | ConvertFrom-Json
$target=if ($env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR}else{Join-Path $PSScriptRoot '../target'}
$exe=if ($Binary){(Resolve-Path -LiteralPath $Binary).Path}else{Join-Path $target 'release/toolbox-slint.exe'}
if ($FeedbackDir) {
    # Use exactly the chart times selected by the packaged web viewer, including
    # the return to the first hit. The last process visits a later frame first.
    if ($CheckHudLayout -or $Case -ne 'mayday' -or $Media -or $DefaultSkin -or $SnapshotPerformance -or $Unlimited -or $Stream -or $Uncapped -or $Interleave -or $MatchSurfaces -or $Audible) {
        throw 'Feedback captures use the four Mayday skins with a paused clock'
    }
    $samples=@(Get-Content -LiteralPath (Join-Path $FeedbackDir 'standard/feedback-auto.json') -Raw|ConvertFrom-Json | ForEach-Object {$_})
    if ($samples.Count -ne 7 -or $samples[1].time -ne $samples[-1].time) {throw 'Expected a standard hit series with a return sample'}
    $root=(New-Item -ItemType Directory -Path $Output).FullName
    $hashes=for ($i=0;$i -lt $samples.Count;$i++) {
        $sample=$samples[$i]
        $t=[int]$sample.time
        if ($sample.file -ne "auto-strike-$i.png" -or $t -lt 0 -or $t -gt 599000) {throw 'Invalid standard sample'}
        $dest=Join-Path $root "strike-$i"
        & $PSCommandPath -Manifest $manifestPath -Case mayday -Backend $Backend -Binary $exe -Output $dest -SnapshotSeek -GpuHud:$GpuHud -SlintHud:$SlintHud -ReturnSeek:($i -eq 6) -BeginMs $t -EndMs ($t+1000) | Out-Null
        [pscustomobject]@{time=$t;main=(Get-FileHash -LiteralPath (Join-Path $dest 'main.png')).Hash;grid=(Get-FileHash -LiteralPath (Join-Path $dest 'grid.png')).Hash}
    }
    $hashes|ConvertTo-Json|Set-Content -LiteralPath (Join-Path $root 'snapshots.json')
    if (($hashes.main | Sort-Object -Unique).Count -lt 4 -or $hashes[1].main -ne $hashes[-1].main -or $hashes[1].grid -ne $hashes[-1].grid) {throw 'Missing animation or inconsistent return sample'}
    $hashes
    return
}
$inputs=@($data.$Case.chart)
if ($Case -eq 'mayday') {
    $inputs+=@($data.mayday.cells[0..2].replay)
    if (!$DefaultSkin) { $inputs+=@($data.mayday.cells.skin) }
    if ($inputs.Count -ne $(if ($DefaultSkin){4}else{8})) { throw 'Incomplete Mayday fixtures' }
}
if ($Media) {
    if ($Case -ne 'mayday' -or $DefaultSkin) {throw 'Media playback requires the four Mayday skins'}
    $assets=Get-Content -Raw -LiteralPath $Media | ConvertFrom-Json
    if ($data.mayday.chart.sha256 -ne $assets.chart.sha256) {throw 'Media is for a different beatmap'}
    $inputs+=@($assets.background,$assets.audio)
}
if ($Audible -and !$Media) {throw 'Supply a local media manifest'}
$flags=@()
if ($SlintHud) {
    if ($GpuHud -or $Stream) { throw 'Choose one HUD comparison path' }
    $flags+='--slint-hud'
}
if (($GpuHud -or $Stream) -and $MatchSurfaces) { throw 'GPU HUD requires the regular replay viewer' }
if ($CheckHudLayout) {
    if (!$GridOnly -or !$GpuHud -or $SnapshotSeek -or $SnapshotPerformance -or $Backend -eq 'software') {
        throw 'CheckHudLayout requires a live GPU HUD grid'
    }
    $flags+='--check-hud-layout'
}
if ($FullGrid) {
    if ($MatchSurfaces -or $SnapshotWindowed -or !$GridOnly) { throw 'FullGrid requires a visible HUD grid' }
    $flags+='--full-grid'
}
if ($MatchSurfaces) {
    if ($Media -or $Audible) {throw 'Matched surfaces use the bare GPU targets without media'}
    $flags+='--match-surfaces'
}
if ($SnapshotPerformance) {
    if ($Interleave -or $SnapshotSeek -or $MatchSurfaces -or $Backend -eq 'software' -or $end-$begin -le 3000) {throw 'Monitor evidence requires a live GPU viewer trace longer than three seconds'}
    $flags+='--snapshot-performance'
    $Trials=1
}
if ($SnapshotWindowed) {
    if (!$SnapshotSeek -or $MatchSurfaces) {throw 'Windowed capture requires -SnapshotSeek without -MatchSurfaces'}
    $flags+='--snapshot-windowed'
}
if ($SnapshotSeek) {
    if ($Interleave -or $Audible) {throw 'Snapshots require one muted schedule'}
    $flags+='--snapshot-seek'
    if ($ReturnSeek) { $flags+='--return-seek' }
    $Trials=1
}
if ($Audible) { $flags+='--audible' }
if ($Backend -eq 'software') {
    if (!$SnapshotSeek) {throw 'Software snapshots only. Use slint-probe.ps1 for CPU timing.'}
    $flags+='--software'
}
if ($Backend -eq 'vulkan') { $flags+='--vulkan' }
if ($Backend -eq 'dx12') { $flags+='--dx12' }
if ($SlowReplay) {
    if (!$Pump -or $SnapshotSeek -or $SnapshotPerformance -or $Backend -eq 'software') {throw 'Slow replay requires live GPU playback'}
    if ($DelayMs -eq 110) { $flags+='--stall-replay' } else { $flags+='--slow-replay' }
}
if ($Unlimited) {
    if ($Mailbox -or $Stream -or !$Pump -or $Backend -eq 'software' -or $SnapshotSeek -or $MatchSurfaces -or $FeedbackDir) {
        throw 'Use -Unlimited with -Pump and a live GPU viewer'
    }
    $flags+='--test-unlimited'
}
if ($Mailbox) {
    if ($Uncapped -or !$Pump -or $Backend -eq 'software' -or $SnapshotSeek) { throw 'Use -Mailbox with a live GPU -Pump trace' }
    $flags+='--mailbox'
}
if ($Uncapped) {
    if (!$Pump -or $Backend -eq 'software' -or $SnapshotSeek) {throw 'Use -Uncapped with a live GPU -Pump trace'}
    $flags+='--uncapped'
}
if ($Stream) {
    if (!$GridOnly -or !$Pump -or $Backend -eq 'software' -or $SnapshotSeek) {throw 'Stream requires a live GPU grid with -Pump'}
    $flags+='--gpu-stream'
    if ($StreamDepth -eq 1) { $flags+='--stream-depth=1' }
}
if ($Pump) { $flags+='--frame-pump' }
if ($Case -eq 'serious') { $flags+='--playfield=850x477' }
foreach ($file in $inputs) {
    if (!$file.sha256 -or (Get-FileHash -LiteralPath $file.path).Hash -ne $file.sha256){throw 'Input mismatch'}
}
if ($Interleave -and $Pump) {throw 'Choose -Interleave or -Pump'}
$folder=New-Item -ItemType Directory -Path $Output
$meta=[ordered]@{
    sharing=$env:TOOLBOX_REPLAY_SHARING;gridOnly=$GridOnly.IsPresent
    matchedSurfaces=$MatchSurfaces.IsPresent; fullGrid=$FullGrid.IsPresent; gpuHudRequested=($GpuHud -or $Stream)
    version=4;unlimited=$Unlimited.IsPresent;mailbox=$Mailbox.IsPresent;streamDepth=$StreamDepth;stream=$Stream.IsPresent;uncapped=$Uncapped.IsPresent;backend=$Backend;pump=$Pump.IsPresent;beginMs=$begin;endMs=$end
    revision=(git -C "$PSScriptRoot/.." rev-parse HEAD)
    binary=(Get-FileHash -LiteralPath $exe).Hash
    input=(Get-FileHash -LiteralPath $manifestPath).Hash
    system=[Environment]::OSVersion.VersionString
    media=[bool]$Media;audible=$Audible.IsPresent;scenario=$Case;trials=$Trials;short=$Short.IsPresent;defaultSkin=($DefaultSkin.IsPresent -or $Case -eq 'serious')
    metric=if ($CheckHudLayout){'Validation only. Cold layout comparisons invalidate timings.'}elseif ($SnapshotPerformance){'Overlay evidence only. Readback invalidates timings.'}elseif ($SnapshotSeek){'Paused main and linked grid captures'}else{'Slint AfterRendering on each window. Shared grid callback, no compositor or physical display fence.'}
}
if ($Interleave) {
    foreach ($kind in 'timer','pump') {
        $sub=New-Item -ItemType Directory -Path (Join-Path $folder.FullName $kind)
        $meta.pump=$kind -eq 'pump'
        $meta|ConvertTo-Json|Set-Content -LiteralPath (Join-Path $sub.FullName run.json)
    }
} else {$meta|ConvertTo-Json|Set-Content -LiteralPath (Join-Path $folder.FullName run.json)}
$paths=@($inputs.path)
for ($i=0;$i -lt $Trials;$i++) {
    $layouts=if ($i%2){'grid','solo'}else{'solo','grid'}
    if ($SnapshotSeek -or $GridOnly) {$layouts=@('grid')}
    foreach ($mode in $layouts) {
        $prefix=Join-Path $folder.FullName "$i-$mode"
        $variants=if (!$Interleave) {'default'}elseif(($i+([int]($mode -eq 'grid')))%2){'pump','timer'}else{'timer','pump'}
        foreach($variant in $variants) {
        $runFlags=@($flags)
        if($variant -ne 'default'){$prefix=Join-Path $folder.FullName "$variant/$i-$mode"}
        if($variant -eq 'pump'){$runFlags+='--frame-pump'}
        if((Get-FileHash -LiteralPath $exe).Hash -ne $meta.binary){throw 'Binary changed during experiment'}
        & $exe @runFlags --viewer-trace $begin $end $mode @paths 2> "$prefix.log" | Set-Content -LiteralPath "$prefix.csv"
        if ($LASTEXITCODE){throw "Viewer failed in $mode trial $i"}
        $report=Get-Content -Raw -LiteralPath "$prefix.log"
        if ($CheckHudLayout -and ($report -notmatch 'Replay HUD layout reuse checked in all five views' -or $report -match 'Replay HUD layout mismatch')) {
            throw 'GPU HUD did not reproduce a fresh layout'
        }
        if ($SlintHud -and $report -match '(?m)^Replay GPU HUD active=true') {throw 'Expected widget HUD'}
        if ($Backend -ne 'software' -and $report -notmatch "Desktop adapter [^\r\n]+ $Backend (DiscreteGpu|IntegratedGpu|VirtualGpu|Other)") {
            throw "Expected hardware $Backend adapter. See $prefix.log"
        }
        if ($Backend -ne 'software' -and $report -match 'Replay raster fallback at [0-9]') {
            throw "Raster fallback in requested GPU trace. See $prefix.log"
        }
        if ($Unlimited -and $report -notmatch 'Unlimited FPS keyboard check passed') {throw 'F8 did not change the setting'}
        if ($Uncapped) {
            foreach ($grid in $(if ($mode -eq 'grid') {'false','true'}else{'false'})) {
                if ($report -notmatch "Replay surface grid=$grid present=(Immediate|Mailbox)") {
                    throw "No fast presentation mode on grid=$grid. See $prefix.log"
                }
            }
        }
        if ($Case -eq 'mayday') {
            if ($report -notmatch 'frame counts=\[[1-9]\d*, [1-9]\d*, [1-9]\d*, 0\]') {throw 'Missing recorded input'}
            if (!$DefaultSkin -and ([regex]::Matches($report,'rejected=0 head=true overlay=true cursor=true ball=true').Count -ne 4)) {throw 'Invalid skin load'}
        }
        if ($SnapshotPerformance) {
            $source=(Get-Content -LiteralPath "$prefix.log"|Where-Object {$_ -match '^Performance evidence '}) -replace '^Performance evidence ',''
            Copy-Item -LiteralPath (Join-Path $source 'performance.png') -Destination "$prefix-main.png"
            if ($mode -eq 'grid') {Copy-Item -LiteralPath (Join-Path $source 'performance-grid.png') -Destination "$prefix-linked.png"}
            continue
        }
        if ($SnapshotSeek) {
            if ($ReturnSeek -and $report -notmatch "Return seek [0-9.]+ to $begin") {throw 'Missing reverse seek'}
            if ($GpuHud -and $report -notmatch '(?m)^Replay GPU HUD active=true') {throw 'GPU HUD unavailable during capture'}
            $source=(Get-Content -LiteralPath "$prefix.log"|Where-Object {$_ -match '^Evidence '}) -replace '^Evidence ',''
            foreach ($image in 'main.png','grid.png') {Copy-Item -LiteralPath (Join-Path $source $image) -Destination $folder.FullName}
            continue
        }
        $expected=if ($Uncapped){'^(Immediate|Mailbox)$'}elseif ($Mailbox){'^(Mailbox|Fifo)$'}else{'^Fifo$'}
        $summary=Measure-ReplayTrace "$prefix.csv" $mode $i $begin ([bool]$Media) $expected $end
        $summary['gpuHudActive']=($report -match '(?m)^Replay GPU HUD active=true')
        if (($GpuHud -or $Stream) -and $mode -eq 'grid' -and !$summary.gpuHudActive) {throw 'GPU HUD unavailable for this fixture'}
        $windows=@([regex]::Matches($report,'(?m)^Window callbacks (.+)$')|ForEach-Object {$_.Groups[1].Value|ConvertFrom-Json})
        $summary['windows']=$windows
        if ($Stream -or $Unlimited -or $SlowReplay) {
            $prefixName=if ($mode -eq 'grid'){'Five-view'}else{'Solo'}
            $streams=@([regex]::Matches($report,"(?m)^$prefixName GPU (.+)$")|ForEach-Object {$_.Groups[1].Value|ConvertFrom-Json})
            if (!$streams.Count -or !$streams[-1].sampled -or $streams[-1].repeated) {throw 'Missing or invalid GPU stream evidence'}
            $producer=$streams[-1]
            if ($streams.Count -ne 1 -or $producer.firstMs -gt $begin+250 -or $producer.lastMs -lt [double]$summary.lastMs-250) {
                throw 'Partial GPU producer run'
            }
            if (($Stream -or $GpuHud) -and $mode -eq 'grid' -and !$producer.fullHud) { throw 'Incomplete GPU HUD coverage' }
            if ($SlowReplay -and (!$producer.held -or $windows.Count -ne $(if ($mode -eq 'grid') {2} else {1}) -or @($windows|Where-Object { $_.fps -le $producer.fps*1.5 }).Count)) {
                throw 'Window callbacks did not continue between replay completions'
            }
            $summary['producer']=$producer
        }
        $summary|ConvertTo-Json -Depth 4 | Set-Content "$prefix.json"
        $summary|ConvertTo-Json -Depth 4 -Compress
        }
    }
}
