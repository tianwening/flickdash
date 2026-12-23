param(
    [string]$RunnerRoot = (Join-Path $env:LOCALAPPDATA 'Flickdash-Runner'),
    [string]$Proxy = ''
)
$ErrorActionPreference = 'Stop'

if (-not (Test-Path (Join-Path $RunnerRoot '.runner'))) {
    throw "Runner is not registered yet: $RunnerRoot"
}

# 1) Stop any foreground runner using the same directory.
$existing = Get-CimInstance Win32_Process -Filter "Name='Runner.Listener.exe'" |
    Where-Object { $_.CommandLine -like "*$RunnerRoot*" }
foreach ($proc in $existing) {
    Stop-Process -Id $proc.ProcessId -Force
    Write-Host "Stopped foreground runner (PID $($proc.ProcessId))."
}

# 2) Optionally write the proxy into the runner .env; git/cargo/npm child processes inherit it.
if ($Proxy) {
    Set-Content -Path (Join-Path $RunnerRoot '.env') -Value @(
        "HTTP_PROXY=$Proxy",
        "HTTPS_PROXY=$Proxy",
        "ALL_PROXY=$Proxy",
        "http_proxy=$Proxy",
        "https_proxy=$Proxy"
    ) -Encoding Ascii
    Write-Host "Wrote proxy to .env: $Proxy"
}

# 3) Create a hidden launcher that starts run.cmd without a console window.
$launcher = Join-Path $RunnerRoot 'start-hidden.ps1'
Set-Content -Path $launcher -Value @(
    "`$root = '$RunnerRoot'",
    'Start-Process -FilePath "$root\run.cmd" -WorkingDirectory $root -WindowStyle Hidden'
) -Encoding Ascii
Write-Host "Created hidden launcher: $launcher"

# 4) Register a scheduled task that starts the runner at logon.
$action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument (
    "-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File `"$launcher`""
)
$trigger = New-ScheduledTaskTrigger -AtLogOn
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
Register-ScheduledTask -TaskName 'Flickdash Actions Runner' -Action $action -Trigger $trigger -Settings $settings -Force | Out-Null
Write-Host 'Scheduled task registered: auto-start at logon (hidden window).'

# 5) Start it now and verify the listener is up.
Start-ScheduledTask -TaskName 'Flickdash Actions Runner'
Start-Sleep -Seconds 4
$task = Get-ScheduledTask -TaskName 'Flickdash Actions Runner'
$running = Get-CimInstance Win32_Process -Filter "Name='Runner.Listener.exe'" |
    Where-Object { $_.CommandLine -like "*$RunnerRoot*" }
if ($running) {
    Write-Host "Done: runner is running in background (PID $($running.ProcessId)); it will auto-start at logon."
} else {
    Write-Host "Task started but runner is not ready yet (state: $($task.State))."
}
