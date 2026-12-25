# Idle cost of the Skate launcher window: starts it minimized and samples -MinSeconds of the minimized (folded, as
# while a game runs) state, then shows it at its own position WITHOUT focus (SW_SHOWNOACTIVATE; an off-screen window
# gave an all-black PrintWindow on 2026-12-24 and did not close), captures it (PrintWindow) early, samples its CPU time
# and working set every second for -Seconds, captures it late, then closes it with CloseMainWindow and times the close.
# SKATE_LAUNCHER_FRAMELOG (ui.rs:1529-1534) counts the animated (continuous-repaint) frames of each phase.
# Prints average CPU % of one core, peak working set, child processes seen, and the capture checks.
# The launcher's own --snapshot (main.rs:59, ui.rs:1595-1621) is a separate mode that closes itself after one shot,
# so it cannot show the idle window's own frames.
# Usage: launcher-perf.ps1 -Exe <SkateLauncher.exe> [-Seconds 60] [-Settle 8] [-Out <dir>]
param(
    [Parameter(Mandatory)][string]$Exe,
    [int]$Seconds = 60,
    [int]$Settle = 8,
    [int]$MinSeconds = 15,
    [string]$Out = (Join-Path $env:TEMP 'skate-launcher-perf')
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
$name = [IO.Path]::GetFileNameWithoutExtension($Exe)
foreach ($n in @($name, 'SkateLauncher') | Select-Object -Unique) {
    if (Get-Process $n -ErrorAction SilentlyContinue) { throw "STOP: $n is running (the user's launcher must not be open beside the test)" }
}
'no SkateLauncher / skate-launcher process running: OK'
if (Get-Process skate3rust -ErrorAction SilentlyContinue) { throw 'STOP: a game is running' }
# The same free-machine checks as perf-suite.ps1: the window shows on the desktop, never while the user plays.
$repo = Split-Path (Split-Path $PSScriptRoot)
$root = Split-Path (Split-Path $repo)
foreach ($l in @((Join-Path $repo '.local\GAME_LOCK.txt'), (Join-Path $root '.local\GAME_LOCK.txt'))) { if (Test-Path $l) { throw "STOP: game lock held: $l" } }
if (Test-Path (Join-Path $root '.local\steam-launcher\PLAYING.txt')) { throw 'STOP: the user is playing (PLAYING.txt)' }
$gaming = Join-Path $root '.local\tools\user-gaming.ps1'
if (-not (Test-Path $gaming)) { throw "STOP: $gaming not found" }
$g = @(& powershell -NoProfile -File $gaming | Where-Object { $_ -like 'GAMING*' })
if ($g.Count) { throw "STOP: user-gaming.ps1: $($g -join '; ')" }
'free-machine checks: OK'
New-Item -ItemType Directory -Force $Out | Out-Null
Add-Type -AssemblyName System.Drawing
Add-Type -Namespace LauncherPerf -Name Win -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
[DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
'@

function Save-Capture([IntPtr]$h, [string]$png) {
    $r = New-Object LauncherPerf.Win+RECT
    [LauncherPerf.Win]::GetWindowRect($h, [ref]$r) | Out-Null
    $w = $r.R - $r.L; $hh = $r.B - $r.T
    if ($w -le 0 -or $hh -le 0) { return "no size ($w x $hh)" }
    $bmp = New-Object System.Drawing.Bitmap $w, $hh
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try {
        $dc = $g.GetHdc()
        # PW_RENDERFULLCONTENT: captures GPU-drawn content too.
        $ok = [LauncherPerf.Win]::PrintWindow($h, $dc, 2)
        $g.ReleaseHdc($dc)
        if (-not $ok) { return 'PrintWindow failed' }
        $bmp.Save($png, [System.Drawing.Imaging.ImageFormat]::Png)
        $sum = 0.0; $n = 0
        for ($y = 0; $y -lt $hh; $y += [Math]::Max(1, [int]($hh / 24))) {
            for ($x = 0; $x -lt $w; $x += [Math]::Max(1, [int]($w / 32))) {
                $c = $bmp.GetPixel($x, $y); $sum += 0.299 * $c.R + 0.587 * $c.G + 0.114 * $c.B; $n++
            }
        }
        $mean = $sum / $n
        if ($mean -lt 8) { return "black (mean luma $([Math]::Round($mean, 1)))" }
        return "ok ${w}x$hh luma $([Math]::Round($mean, 1))"
    } finally { $g.Dispose(); $bmp.Dispose() }
}

# A fresh standalone launcher folder (state.rs:80-90: STANDALONE.txt = repo and state in that folder), never the user's.
$state = Join-Path $Out 'state'
if (Test-Path $state) { Remove-Item -Recurse -Force $state }
New-Item -ItemType Directory -Force $state | Out-Null
Set-Content -Encoding ASCII (Join-Path $state 'STANDALONE.txt') 'launcher-perf scratch'
$env:SKATE_LAUNCHER_DIR = $state
# No self-update (play.rs:531); reports refuse to send under CI (submit/mod.rs:94, 104).
$env:SKATE_LAUNCHER_NO_SELF = '1'
$env:CI = '1'
$frameLog = Join-Path $Out 'framelog.txt'
if (Test-Path $frameLog) { Remove-Item $frameLog }
$env:SKATE_LAUNCHER_FRAMELOG = $frameLog
function Get-FrameLines { if (Test-Path $frameLog) { @(Get-Content $frameLog).Count } else { 0 } }
$p = Start-Process $Exe -WorkingDirectory $state -WindowStyle Minimized -PassThru
try {
    $t = (Get-Date).AddSeconds(30)
    while (-not $p.HasExited -and $p.MainWindowHandle -eq 0 -and (Get-Date) -lt $t) { Start-Sleep -Milliseconds 200; $p.Refresh() }
    if ($p.HasExited) { throw "STOP: the launcher exited at start (code $($p.ExitCode))" }
    if ($p.MainWindowHandle -eq 0) { throw 'STOP: no launcher window within 30 s' }
    $h = $p.MainWindowHandle
    if (-not [LauncherPerf.Win]::IsIconic($h)) { throw 'STOP: the launcher did not start minimized' }
    # Minimized phase: after 5 s for the start-up, -MinSeconds of CPU while the window stays iconic.
    Start-Sleep -Seconds 5
    $p.Refresh(); $m0 = $p.TotalProcessorTime.TotalMilliseconds; $f0 = Get-FrameLines; $mw = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds $MinSeconds
    $p.Refresh(); $minCpu = $p.TotalProcessorTime.TotalMilliseconds - $m0
    if ($p.HasExited) { throw "STOP: the launcher exited while minimized (code $($p.ExitCode))" }
    if (-not [LauncherPerf.Win]::IsIconic($h)) { throw 'STOP: the launcher window left the minimized state on its own' }
    'minimized {0:N0} s: average CPU {1:N2} % of one core, animated frames logged {2}, working set {3:N1} MB' -f `
        ($mw.Elapsed.TotalSeconds), (100 * $minCpu / $mw.Elapsed.TotalMilliseconds), ((Get-FrameLines) - $f0), ($p.WorkingSet64 / 1MB)
    # SW_SHOWNOACTIVATE: restored at its own on-screen position, never focused (no SetWindowPos, no input).
    [LauncherPerf.Win]::ShowWindow($h, 4) | Out-Null
    if ([LauncherPerf.Win]::IsIconic($h)) { throw 'STOP: launcher window still minimized after restore' }
    $rr = New-Object LauncherPerf.Win+RECT; [LauncherPerf.Win]::GetWindowRect($h, [ref]$rr) | Out-Null
    "window rect: $($rr.L),$($rr.T) to $($rr.R),$($rr.B)"
    Start-Sleep -Seconds $Settle
    $early = Save-Capture $h (Join-Path $Out 'early.png')
    "capture early: $early"
    if ($early -notlike 'ok*') { throw "STOP: early capture $early" }
    $p.Refresh(); $f1 = Get-FrameLines
    $cpu0 = $p.TotalProcessorTime.TotalMilliseconds; $wall0 = [Diagnostics.Stopwatch]::StartNew()
    $peak = 0L; $samples = @(); $children = @{}
    for ($i = 1; $i -le $Seconds; $i++) {
        Start-Sleep -Seconds 1
        if ($p.HasExited) { throw "STOP: the launcher exited during sampling (code $($p.ExitCode))" }
        $p.Refresh()
        $peak = [Math]::Max($peak, $p.WorkingSet64)
        $samples += $p.TotalProcessorTime.TotalMilliseconds
        Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)" | ForEach-Object { $children["$($_.ProcessId) $($_.Name)"] = 1 }
    }
    $cpuMs = $p.TotalProcessorTime.TotalMilliseconds - $cpu0; $wallMs = $wall0.Elapsed.TotalMilliseconds
    $perSec = @(for ($i = 1; $i -lt $samples.Count; $i++) { ($samples[$i] - $samples[$i - 1]) / 10.0 })
    $late = Save-Capture $h (Join-Path $Out 'late.png')
    'idle {0:N0} s: average CPU {1:N2} % of one core (per-second min {2:N2} / max {3:N2}), peak working set {4:N1} MB (process peak {5:N1} MB), threads {6}, handles {7}' -f `
        ($wallMs / 1000), (100 * $cpuMs / $wallMs), ($perSec | Measure-Object -Minimum).Minimum, ($perSec | Measure-Object -Maximum).Maximum,
        ($peak / 1MB), ($p.PeakWorkingSet64 / 1MB), $p.Threads.Count, $p.HandleCount
    "animated frames logged while idle on screen: $((Get-FrameLines) - $f1)"
    "child processes seen: $(if ($children.Count) { $children.Keys -join ', ' } else { 'none' })"
    "capture late: $late"
    if ($late -notlike 'ok*') { throw "STOP: late capture $late" }
} finally {
    foreach ($n in 'SKATE_LAUNCHER_NO_SELF', 'SKATE_LAUNCHER_DIR', 'CI', 'SKATE_LAUNCHER_FRAMELOG') { Remove-Item "env:$n" -ErrorAction SilentlyContinue }
    if (-not $p.HasExited) {
        # WM_CLOSE plays the power-off (OFF_TIME, ui.rs:1505-1518) before the window closes.
        $cw = [Diagnostics.Stopwatch]::StartNew()
        $p.CloseMainWindow() | Out-Null
        if (-not $p.WaitForExit(15000)) { Stop-Process -Id $p.Id -Force; $p.WaitForExit(5000) | Out-Null; 'closed by force after 15 s' }
        else { 'closed cleanly in {0:N2} s (exit {1})' -f $cw.Elapsed.TotalSeconds, $p.ExitCode }
    }
    foreach ($n in @($name, 'SkateLauncher') | Select-Object -Unique) {
        Get-Process $n -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $Exe } | ForEach-Object { "leftover $($_.Id) still running" }
    }
}
