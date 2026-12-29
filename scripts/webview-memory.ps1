# Measures what Flickdash really keeps resident while hidden, including the
# WebView2 helper processes (msedgewebview2.exe) its web view spawns.
#
# WebView2 helpers are children of the app process (or of each other), so
# this script walks the process tree instead of guessing by name only: every
# msedgewebview2.exe whose ancestor is the Flickdash process we started is
# counted. WorkingSet and PrivateMemorySize are reported per process and
# summed; the PowerShell numbers are not the same counters as macOS
# `footprint`, so compare Windows against Windows.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File scripts\webview-memory.ps1
#   powershell -ExecutionPolicy Bypass -File scripts\webview-memory.ps1 -Seconds 20 -Json
param(
    [string]$Binary = "src-tauri\target\release\flickdash.exe",
    [int]$Seconds = 20,
    [switch]$Json
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not [System.IO.Path]::IsPathRooted($Binary)) {
    $Binary = Join-Path $root $Binary
}
if (-not (Test-Path -LiteralPath $Binary)) {
    Write-Error "binary $Binary is missing; build it first"
    exit 1
}

$work = Join-Path $env:TEMP ("flickdash-webview-memory." + [System.Guid]::NewGuid().ToString("N").Substring(0, 8))
New-Item -ItemType Directory -Path $work | Out-Null
$log = Join-Path $work "samples.csv"
"state,app_working_set_kb,app_private_kb,webview2_count,webview2_working_set_kb,webview2_private_kb,total_working_set_kb,total_private_kb,webview2_pids" | Set-Content -LiteralPath $log -Encoding ascii

$saved = @{}
foreach ($name in "FLICKDASH_DATA_DIR", "FLICKDASH_CLIPBOARD", "FLICKDASH_SECRET_STORE") {
    $saved[$name] = [Environment]::GetEnvironmentVariable($name, "Process")
}
$env:FLICKDASH_DATA_DIR = Join-Path $work "data"
$env:FLICKDASH_CLIPBOARD = "memory"
$env:FLICKDASH_SECRET_STORE = "memory"

$app = Start-Process -FilePath $Binary -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work "stdout.log") -RedirectStandardError (Join-Path $work "stderr.log")

function Get-ChildProcessIds([int]$Parent) {
    $children = Get-CimInstance Win32_Process -Filter "ParentProcessId=$Parent" -ErrorAction SilentlyContinue
    $ids = @()
    foreach ($child in $children) {
        $ids += [int]$child.ProcessId
        $ids += Get-ChildProcessIds ([int]$child.ProcessId)
    }
    return $ids
}

function Get-WebView2Ids([int]$AppPid) {
    $ids = Get-ChildProcessIds $AppPid
    $result = @()
    foreach ($id in $ids) {
        $p = Get-Process -Id $id -ErrorAction SilentlyContinue
        if ($p -and $p.ProcessName -eq "msedgewebview2") {
            $result += $p.Id
        }
    }
    return ($result | Sort-Object -Unique)
}

function Measure-State([string]$Label) {
    $appProc = Get-Process -Id $app.Id -ErrorAction SilentlyContinue
    if (-not $appProc) { return }
    $appWs = [long]($appProc.WorkingSet64 / 1KB)
    $appPr = [long]($appProc.PrivateMemorySize64 / 1KB)
    $wvIds = Get-WebView2Ids $app.Id
    $wvWs = 0; $wvPr = 0; $count = 0; $joined = @()
    foreach ($id in $wvIds) {
        $p = Get-Process -Id $id -ErrorAction SilentlyContinue
        if (-not $p) { continue }
        $count++
        $wvWs += [long]($p.WorkingSet64 / 1KB)
        $wvPr += [long]($p.PrivateMemorySize64 / 1KB)
        $joined += $id
    }
    $row = "{0},{1},{2},{3},{4},{5},{6},{7},{8}" -f $Label, $appWs, $appPr, $count, $wvWs, $wvPr, ($appWs + $wvWs), ($appPr + $wvPr), ($joined -join " ")
    Add-Content -LiteralPath $log -Value $row -Encoding ascii
    if (-not $Json) {
        Write-Host ("{0,-14} app ws {1,8} KB private {2,8} KB | webview2 {3} procs, ws {4,8} KB private {5,8} KB | total ws {6,8} KB private {7,8} KB" -f $Label, $appWs, $appPr, $count, $wvWs, $wvPr, ($appWs + $wvWs), ($appPr + $wvPr))
    }
}

Write-Host "app_pid=$($app.Id) work=$work"
Start-Sleep -Seconds $Seconds
if ($app.HasExited) {
    $errText = Get-Content -LiteralPath (Join-Path $work "stderr.log") -Raw -ErrorAction SilentlyContinue
    Write-Error "app exited early (code $($app.ExitCode)). WebView2 usually needs an interactive desktop session, not SSH. stderr: $errText"
    exit 1
}
Measure-State "hidden"

Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
$left = Get-ChildProcessIds $app.Id
Write-Host "child processes still alive after exit: $($left.Count)"

foreach ($name in $saved.Keys) {
    [Environment]::SetEnvironmentVariable($name, $saved[$name], "Process")
}

if ($Json) {
    Get-Content -LiteralPath $log
} else {
    Write-Host "samples: $log"
}
