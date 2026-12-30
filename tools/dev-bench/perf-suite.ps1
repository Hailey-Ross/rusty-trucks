# Frame-time suite: maps x machine shapes x repeats, alternating, one muted game at a time.
# Per run: median / p90 / p99 / 1% low fps / worst frame / hitches / main-thread ms of the frames after -SkipSeconds,
# from SKATE_FRAME_LOG (the light per-frame log; no trace-all). -GpuPass adds one trace-all run per map on the full
# machine for the GPU pass times (perf.json, queries on one frame in 30) and SYSTEM_TIMING.
# The game canonicalizes --assets (config.rs:110-113) and reads settings from the REAL installation
# (graphics_menu.rs:114/699-711), so the work folder only supplies the maps path and an empty mods folder.
# -Settings defaults (the default): each run writes "{}" as the installation's graphics.json (serde(default),
# graphics_menu.rs:40 = GraphicsSettings::default, fps 0 = no cap, opt-ins off) and the installation's whole settings
# folder is restored from a backup and hash-checked after EVERY run. -Settings user: the user's files as they are.
# Every run ends with a --verify capture (SKATE_VERIFY_AT) that must exist and not be black.
# Usage: perf-suite.ps1 -Install <installation dir> [-Bin <dir with skate3rust.exe>] [-Maps DownTown,University]
#   [-Shapes full,low] [-LowMask 0xFF] [-Repeats 2] [-Seconds 40] [-SkipSeconds 15] [-Window offscreen|minimized]
#   [-Settings defaults|user] [-GpuPass] [-GpuShape full|low] [-TraceSeconds N] [-Work <dir>] [-Out <results.tsv>]   (-Repeats 0 -GpuPass = GPU pass only)
param(
    [Parameter(Mandatory)][string]$Install,
    [string]$Bin = '',
    [string[]]$Maps = @('DownTown', 'University', 'Industrial', 'DownTownSkatePark'),
    [string[]]$Shapes = @('full', 'low'),
    [string]$LowMask = '0xFF',
    [int]$Repeats = 2,
    [int]$Seconds = 40,
    [int]$SkipSeconds = 15,
    [ValidateSet('offscreen', 'minimized')][string]$Window = 'offscreen',
    [ValidateSet('defaults', 'user')][string]$Settings = 'defaults',
    [int]$Cap = 0,
    [switch]$GpuPass,
    [ValidateSet('full', 'low')][string]$GpuShape = 'full',
    [int]$TraceSeconds = 0,
    [string]$Work = (Join-Path $env:TEMP 'skate-perf-suite'),
    [string]$Out = ''
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path (Split-Path $PSScriptRoot)
if (-not $Bin) { $Bin = Join-Path $repo 'bin' }
$exe = (Resolve-Path (Join-Path $Bin 'skate3rust.exe')).Path
$Install = (Resolve-Path $Install).Path
$lock = Join-Path $repo '.local\GAME_LOCK.txt'
$rootLock = Join-Path (Split-Path (Split-Path $repo)) '.local\GAME_LOCK.txt'
$playing = Join-Path (Split-Path (Split-Path $repo)) '.local\steam-launcher\PLAYING.txt'
$gaming = Join-Path (Split-Path (Split-Path $repo)) '.local\tools\user-gaming.ps1'

Add-Type -AssemblyName System.Drawing
Add-Type -Namespace PerfSuite -Name Win -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
[DllImport("kernel32.dll")] public static extern bool GetProcessAffinityMask(IntPtr p, out UIntPtr procMask, out UIntPtr sysMask);
'@

function Stop-Suite([string]$why) { throw "STOP: $why" }

function Test-Free {
    if (Get-Process skate3rust -ErrorAction SilentlyContinue) { Stop-Suite 'a skate3rust process is running' }
    foreach ($l in @($lock, $rootLock)) { if (Test-Path $l) { Stop-Suite "game lock held: $l" } }
    if (Test-Path $playing) { Stop-Suite 'the user is playing (PLAYING.txt)' }
    if (Test-Path $gaming) {
        $g = @(& powershell -NoProfile -File $gaming | Where-Object { $_ -like 'GAMING*' })
        if ($g.Count) { Stop-Suite "user-gaming.ps1: $($g -join '; ')" }
    }
}

function Get-SettingsHash([string]$dir) {
    Get-ChildItem $dir -Recurse -File | Sort-Object FullName |
        ForEach-Object {
            $sha = [Security.Cryptography.SHA256]::Create()
            try { $h = [BitConverter]::ToString($sha.ComputeHash([IO.File]::ReadAllBytes($_.FullName))) } finally { $sha.Dispose() }
            '{0} {1}' -f $_.FullName.Substring($dir.Length), $h
        }
}

# Puts the installation's settings back exactly as backed up (files the game wrote or added included) and proves it.
function Restore-Settings {
    $now = Get-SettingsHash $settingsDir
    if (@(Compare-Object $hashBefore $now).Count -eq 0) { return }
    Remove-Item -Recurse -Force $settingsDir
    Copy-Item -Recurse $backup $settingsDir
    $again = @(Compare-Object $hashBefore (Get-SettingsHash $settingsDir))
    if ($again.Count) { throw "STOP: settings restore did not match the backup ($($again.Count) lines); backup kept at $backup" }
}

function Get-Stats([double[]]$ms, [double[]]$main) {
    $s = @($ms | Sort-Object); $m = @($main | Sort-Object)
    $q = { param($a, $f) $a[[Math]::Min($a.Count - 1, [int][Math]::Ceiling($f * $a.Count) - 1)] }
    $worst = [Math]::Max(1, [int][Math]::Ceiling($s.Count * 0.01))
    $low = ($s[($s.Count - $worst)..($s.Count - 1)] | Measure-Object -Average).Average
    [pscustomobject]@{
        frames = $s.Count; median = (& $q $s 0.5); p90 = (& $q $s 0.9); p99 = (& $q $s 0.99)
        low1_fps = 1000.0 / $low; worst = $s[-1]; main_median = (& $q $m 0.5); main_p90 = (& $q $m 0.9)
        avg_fps = 1000.0 / (($s | Measure-Object -Average).Average)
        jitter = $(if ($ms.Count -gt 1) { (@(1..($ms.Count - 1) | ForEach-Object { [Math]::Abs($ms[$_] - $ms[$_ - 1]) }) | Measure-Object -Average).Average } else { 0 })
        uneven = @($ms | Where-Object { [Math]::Abs($_ - (& $q $s 0.5)) -gt 0.25 * (& $q $s 0.5) }).Count
    }
}

function Test-Capture([string]$png) {
    if (-not (Test-Path $png)) { return 'missing' }
    $b = [System.Drawing.Bitmap]::FromFile($png)
    try {
        $sum = 0.0; $n = 0
        for ($y = 0; $y -lt $b.Height; $y += [Math]::Max(1, [int]($b.Height / 24))) {
            for ($x = 0; $x -lt $b.Width; $x += [Math]::Max(1, [int]($b.Width / 32))) {
                $c = $b.GetPixel($x, $y); $sum += 0.299 * $c.R + 0.587 * $c.G + 0.114 * $c.B; $n++
            }
        }
        $mean = $sum / $n
        if ($mean -lt 8) { return "black (mean luma $([Math]::Round($mean, 1)))" }
        return "ok $($b.Width)x$($b.Height) luma $([Math]::Round($mean, 1))"
    } finally { $b.Dispose() }
}

function Invoke-Run([string]$map, [string]$shape, [int]$rep, [bool]$gpu) {
    Test-Free
    $label = '{0}-{1}-{2}{3}{4}' -f $map, $shape, $rep, $(if ($gpu) { '-gpu' } else { '' }), $(if ($script:TraceRun) { '-trace' } else { '' })
    $dir = Join-Path $Work "runs\$label"
    if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
    New-Item -ItemType Directory -Force $dir | Out-Null
    $vars = 'SKATE_TRACE_ALL', 'SKATE_FRAME_LOG', 'SKATE_PERF_REPORT', 'SKATE_AUDIO_STATE_LOG', 'SKATE_PERF_GPU_EVERY', 'SKATE_VERIFY_AT'
    foreach ($n in $vars) { Remove-Item "env:$n" -ErrorAction SilentlyContinue }
    $env:SKATE_REPORT_CHILD = '1'; $env:SKATE_LANGUAGE_SELECT = '0'; $env:SKATE3_INPUT = 'none'; $env:SKATE3_MODS = Join-Path $Work 'empty-mods'
    $env:SKATE_FRAME_LOG = Join-Path $dir 'frames.tsv'
    $env:SKATE_VERIFY_AT = "$Seconds"
    if ($gpu) {
        $env:SKATE_TRACE_ALL = '1'; $env:SKATE_PERF_GPU_EVERY = '30'
        $env:SKATE_PERF_REPORT = Join-Path $dir 'perf.json'; $env:SKATE_AUDIO_STATE_LOG = Join-Path $dir 'audio_state.tsv'
    }
    $png = Join-Path $dir 'capture.png'
    $mapFile = Join-Path $Work "maps\$map.skate"
    if (-not (Test-Path $mapFile)) { Stop-Suite "no map file $mapFile" }
    $before = @(Get-ChildItem (Join-Path $Bin 'logs') -Directory -Filter 'trace-all-*' -ErrorAction SilentlyContinue | ForEach-Object FullName)
    "perf-suite $label $(Get-Date -Format s)" | Set-Content -Encoding ASCII $lock
    $p = $null; $result = $null
    try {
        # "{}" = every GraphicsSettings field at its default (serde(default), graphics_menu.rs:40, 80-103).
        if ($Settings -eq 'defaults') {
            $gjRun = Join-Path $settingsDir 'graphics.json'
            $gjText = $(if ($Cap -gt 0) { '{"fps":' + $Cap + '}' } else { '{}' })
            [IO.File]::WriteAllText($gjRun, $gjText)
            if ([IO.File]::ReadAllText($gjRun) -ne $gjText) { Stop-Suite "$label could not write the defaults graphics.json" }
        }
        $argList = @('--assets', "`"$(Join-Path $Work 'assets')`"", '--map', "`"$mapFile`"", '--mute', '--verify', "`"$png`"")
        if ($script:TraceRun) { $argList += @('--trace', "`"$(Join-Path $dir 'trace.json')`"", '--trace-seconds', "$TraceSeconds") }
        $p = Start-Process $exe -ArgumentList $argList -WorkingDirectory $Bin -WindowStyle Minimized -PassThru `
            -RedirectStandardError (Join-Path $dir 'stderr.log') -RedirectStandardOutput (Join-Path $dir 'stdout.log')
        $mask = if ($shape -eq 'low') { [Convert]::ToInt64($LowMask, 16) } else { [long]$p.ProcessorAffinity }
        $p.ProcessorAffinity = [IntPtr]$mask
        [UIntPtr]$pm = [UIntPtr]::Zero; [UIntPtr]$sm = [UIntPtr]::Zero
        if (-not [PerfSuite.Win]::GetProcessAffinityMask($p.Handle, [ref]$pm, [ref]$sm)) { Stop-Suite 'GetProcessAffinityMask failed' }
        if ($pm.ToUInt64() -ne [uint64]$mask) { Stop-Suite ("affinity is 0x{0:X}, wanted 0x{1:X}" -f $pm.ToUInt64(), $mask) }
        $bits = 0; $v = $pm.ToUInt64(); while ($v) { $bits += [int]($v -band 1); $v = $v -shr 1 }
        if ($Window -eq 'offscreen') {
            $t = (Get-Date).AddSeconds(30)
            while (-not $p.HasExited -and $p.MainWindowHandle -eq 0 -and (Get-Date) -lt $t) { Start-Sleep -Milliseconds 200; $p.Refresh() }
            if ($p.MainWindowHandle -eq 0) { Stop-Suite 'no game window within 30 s' }
            # SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE, then SW_SHOWNOACTIVATE: restored at full size, off the screen, never focused.
            [PerfSuite.Win]::SetWindowPos($p.MainWindowHandle, [IntPtr]::Zero, -4000, -4000, 0, 0, 0x15) | Out-Null
            [PerfSuite.Win]::ShowWindow($p.MainWindowHandle, 4) | Out-Null
            [PerfSuite.Win]::SetWindowPos($p.MainWindowHandle, [IntPtr]::Zero, -4000, -4000, 0, 0, 0x15) | Out-Null
            if ([PerfSuite.Win]::IsIconic($p.MainWindowHandle)) { Stop-Suite 'window still minimized after restore' }
        }
        if (-not $p.WaitForExit(($Seconds + 120) * 1000)) {
            $p.CloseMainWindow() | Out-Null
            if (-not $p.WaitForExit(10000)) { Stop-Process -Id $p.Id -Force }
            Stop-Suite "$label did not finish within $($Seconds + 120) s"
        }
        $err = Join-Path $dir 'stderr.log'
        $bad = @(Select-String -CaseSensitive -Path $err -Pattern 'panicked|OFFBOARD_INVALID|NONFINITE|physics_failed:true')
        if ($bad.Count) { Stop-Suite "$label log: $($bad[0].Line)" }
        if (-not (Select-String -Path $err -Pattern 'GAME_VERIFY_OK' -Quiet)) { Stop-Suite "$label ended without GAME_VERIFY_OK (exit $($p.ExitCode))" }
        $gs = @(Select-String -CaseSensitive -Path $err -Pattern 'GRAPHICS_SETTINGS .*' | ForEach-Object { $_.Matches[0].Value })
        if (-not $gs.Count) { Stop-Suite "$label log has no GRAPHICS_SETTINGS line" }
        # Defaults: 1280x800, 100 %, no cap, draw distance 1.00, particle density 100 %, frame stats off (graphics_menu.rs:83-90, 713-721).
        if ($Settings -eq 'defaults' -and $gs[0] -notlike "GRAPHICS_SETTINGS 1280x800 scale 100% framerate cap $(if ($Cap -gt 0) { $Cap } else { 'unlimited' }) npc draw distance 1.00 particle density 100% frame stats false*") {
            Stop-Suite "$label did not start with the defaults: $($gs[0])"
        }
        $cap = Test-Capture $png
        if ($cap -notlike 'ok*') { Stop-Suite "$label capture $cap" }
        $rows = @(Get-Content $env:SKATE_FRAME_LOG | Where-Object { $_ -notmatch '^#|^wall' } | ForEach-Object { , ($_ -split "`t") })
        if ($rows.Count -lt 100) { Stop-Suite "$label frame log has $($rows.Count) rows" }
        $t0 = [double]$rows[0][0]
        $steady = @($rows | Where-Object { [double]$_[0] -ge $t0 + $SkipSeconds })
        if ($steady.Count -lt 100) { Stop-Suite "$label has $($steady.Count) frames after $SkipSeconds s" }
        $st = Get-Stats ([double[]]@($steady | ForEach-Object { $_[2] })) ([double[]]@($steady | ForEach-Object { $_[5] }))
        $hitches = @($steady | Where-Object { $_[6] -eq 'HITCH' }).Count
        $gpuMs = ''
        if ($gpu) {
            $perf = Get-Content (Join-Path $dir 'perf.json') -Raw | ConvertFrom-Json
            $passes = @($perf.latest_render_diagnostics | Where-Object { $_.name -like '*elapsed_gpu' })
            $gpuMs = ($passes | Select-Object -First 8 | ForEach-Object { '{0}={1:N3}' -f ($_.name -replace '^render/|/elapsed_gpu$', ''), $_.ms }) -join ' '
            $w = $perf.windows[-1]
            $gpuMs += (' | draws={0} tris={1}' -f $w.draw_calls, $w.triangles)
            $timing = @(Select-String -CaseSensitive -Path $err -Pattern 'SYSTEM_TIMING frames=' | ForEach-Object { $_.Line.Substring($_.Line.IndexOf('SYSTEM_TIMING')) })
            if ($timing.Count) { $timing | Set-Content -Encoding ASCII (Join-Path $dir 'system_timing.log') }
        }
        $result = [pscustomobject]@{
            label = $label; settings = $Settings; map = $map; shape = $shape; rep = $rep; cpus = $bits; frames = $st.frames
            median = $st.median; p90 = $st.p90; p99 = $st.p99; low1_fps = $st.low1_fps; avg_fps = $st.avg_fps; worst = $st.worst
            hitches = $hitches; main_median = $st.main_median; main_p90 = $st.main_p90; capture = $cap; gpu = $gpuMs
            fps_cap = $Cap; jitter = $st.jitter; uneven = $st.uneven
        }
    } finally {
        Remove-Item $lock -ErrorAction SilentlyContinue
        if ($p -and -not $p.HasExited) { $p.CloseMainWindow() | Out-Null; if (-not $p.WaitForExit(10000)) { Stop-Process -Id $p.Id -Force; $p.WaitForExit(10000) | Out-Null } }
        # trace-all puts its other logs beside the exe; move this run's folder into the run dir.
        Get-ChildItem (Join-Path $Bin 'logs') -Directory -Filter 'trace-all-*' -ErrorAction SilentlyContinue |
            Where-Object { $before -notcontains $_.FullName } | ForEach-Object { Move-Item $_.FullName (Join-Path $dir $_.Name) }
        if ($p -and -not $p.HasExited) { throw "STOP: $label game still running; settings not restored" }
        Restore-Settings
    }
    '{0,-28} cpus={1,2} frames={2,6} median={3,6:N2} p90={4,6:N2} p99={5,6:N2} 1%low={6,6:N0}fps avg={7,6:N0}fps worst={8,7:N2} hitches={9,3} main={10,5:N2}/{11,5:N2} jitter={14,5:N2} uneven={15,4} {12} {13}' -f `
        $result.label, $result.cpus, $result.frames, $result.median, $result.p90, $result.p99, $result.low1_fps, $result.avg_fps,
        $result.worst, $result.hitches, $result.main_median, $result.main_p90, $result.capture, $result.gpu, $result.jitter, $result.uneven | Write-Host
    $result
}

# Work folder: the installation's assets and maps through junctions (remove them with (Get-Item <link>).Delete()
# before deleting the folder), an empty mods folder.
New-Item -ItemType Directory -Force (Join-Path $Work 'empty-mods') | Out-Null
foreach ($n in 'assets', 'maps') {
    $link = Join-Path $Work $n
    if (-not (Test-Path $link)) { New-Item -ItemType Junction -Path $link -Target (Join-Path $Install $n) | Out-Null }
}
$settingsDir = Join-Path $Install 'settings'
$instRoot = Get-Item -LiteralPath (Split-Path $Install -Parent) -Force
$instRoot = if ($instRoot.LinkType) { @($instRoot.Target)[0] } else { $instRoot.FullName }
$fixedSettings = Join-Path (Split-Path $instRoot -Parent) 'settings'
if ((Split-Path $instRoot -Leaf) -eq 'installations' -and ((Test-Path -LiteralPath $fixedSettings -PathType Container) -or -not (Test-Path -LiteralPath $settingsDir -PathType Container))) { $settingsDir = $fixedSettings }
# A leftover "{}" means an earlier run did not restore: never back that up as the user's settings.
$gj = Join-Path $settingsDir 'graphics.json'
if ((Test-Path $gj) -and ([IO.File]::ReadAllText($gj).Trim() -match '^\{("fps":\d+)?\}$')) { Stop-Suite "installation graphics.json is the suite's defaults file; restore it from the backup first" }
$backup = Join-Path $Work 'install-settings-backup'
if (Test-Path $backup) { Remove-Item -Recurse -Force $backup }
Copy-Item -Recurse $settingsDir $backup
$hashBefore = Get-SettingsHash $settingsDir
if (@(Compare-Object $hashBefore (Get-SettingsHash $backup)).Count) { Stop-Suite 'settings backup does not match the installation' }
if (-not $Out) { $Out = Join-Path $Work 'results.tsv' }

$results = @()
try {
    for ($rep = 1; $rep -le $Repeats; $rep++) {
        $order = if ($rep % 2) { @($Shapes) } else { @($Shapes)[($Shapes.Count - 1)..0] }
        foreach ($map in $Maps) { foreach ($shape in $order) { $results += Invoke-Run $map $shape $rep $false } }
    }
    if ($GpuPass) { foreach ($map in $Maps) { $results += Invoke-Run $map $GpuShape 1 $true } }
    if ($TraceSeconds -gt 0) { $script:TraceRun = $true; foreach ($map in $Maps) { $results += Invoke-Run $map $GpuShape 1 $false } }
} finally {
    foreach ($n in 'SKATE_TRACE_ALL', 'SKATE_FRAME_LOG', 'SKATE_PERF_REPORT', 'SKATE_AUDIO_STATE_LOG', 'SKATE_PERF_GPU_EVERY', 'SKATE_VERIFY_AT', 'SKATE3_MODS', 'SKATE3_INPUT') {
        Remove-Item "env:$n" -ErrorAction SilentlyContinue
    }
    if ($results.Count) { $results | Export-Csv -Delimiter "`t" -NoTypeInformation -Encoding ASCII $Out; Write-Host "results: $Out" }
    # Per-run restores normally leave nothing to do here; this catches a run that stopped before its own restore.
    if (Get-Process skate3rust -ErrorAction SilentlyContinue) { Write-Host "a skate3rust process is still running: settings NOT restored, backup at $backup" }
    else {
        $diff = @(Compare-Object $hashBefore (Get-SettingsHash $settingsDir))
        if ($diff.Count) { Write-Host "installation settings differed ($($diff.Count) lines): restoring the backup"; Restore-Settings }
        Write-Host "installation settings identical to the backup ($($hashBefore.Count) files hashed)"
    }
}
