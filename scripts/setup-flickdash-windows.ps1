$ErrorActionPreference = 'Stop'
$repo = 'tianwening/flickdash'
$root = Join-Path $env:LOCALAPPDATA 'Flickdash-Runner'
$version = '2.338.2'
$digest = 'a1f17aa987fc8158bc7521d284912267a0d01b7c2c4684b33c86783b5e8221cc'
if ([Environment]::Is64BitOperatingSystem -eq $false -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
    throw 'Use an x64 Windows PC and 64-bit PowerShell.'
}
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
if ((New-Object Security.Principal.WindowsPrincipal($identity)).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run as a normal user. Approve individual installer prompts when needed.'
}
function Update-ToolPath {
    $machine = [Environment]::GetEnvironmentVariable('Path', 'Machine')
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $env:Path = "$env:USERPROFILE\.cargo\bin;$machine;$userPath;$env:Path"
}
function Install-Tool([string]$PackageId, [string]$Options = '') {
    if (!(Get-Command winget.exe -ErrorAction SilentlyContinue)) {
        throw 'Install App Installer from Microsoft Store first (winget).'
    }
    Write-Host "Installing $PackageId"
    $arguments = @('install', '--source', 'winget', '--exact', '--id', $PackageId)
    if ($Options) { $arguments += @('--override', $Options) }
    & winget.exe @arguments
    if ($LASTEXITCODE -ne 0) { throw "Verify $PackageId installation, restart Windows if requested, then run again." }
    Update-ToolPath
}
function Find-Compiler {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path $vswhere) {
        & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    }
}
function Find-Sdk {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path $vswhere) {
        & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.Windows10SDK.* -property installationPath
    }
}
Update-ToolPath
if (!(Find-Compiler)) {
    Install-Tool 'Microsoft.VisualStudio.2022.BuildTools' '--wait --passive --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended'
}
if (!(Find-Compiler)) { throw 'Enable Desktop development with C++ and Windows SDK in Visual Studio Installer.' }
foreach ($tool in @{'git.exe'='Git.Git'; 'gh.exe'='GitHub.cli'; 'node.exe'='OpenJS.NodeJS.LTS'; 'rustup.exe'='Rustlang.Rustup'}.GetEnumerator()) {
    if (!(Get-Command $tool.Key -ErrorAction SilentlyContinue)) { Install-Tool $tool.Value }
}
& node.exe -e "if (+process.versions.node.split('.')[0] < 22) process.exit(1)"
if ($LASTEXITCODE -ne 0) { throw 'Upgrade Node.js to the current LTS (22+).' }
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-msvc'
& rustup.exe toolchain install $env:RUSTUP_TOOLCHAIN --profile minimal
if ($LASTEXITCODE -ne 0) { throw 'Rust MSVC toolchain setup failed.' }
& rustup.exe component add --toolchain $env:RUSTUP_TOOLCHAIN clippy rustfmt
if ($LASTEXITCODE -ne 0) { throw 'Installing the clippy and rustfmt components failed.' }
& rustup.exe target add --toolchain $env:RUSTUP_TOOLCHAIN 'x86_64-pc-windows-msvc'
if ($LASTEXITCODE -ne 0) { throw 'Adding the Windows MSVC target failed.' }
# The workflows lint the platform crate for the Windows target, so the default
# toolchain of this machine has to be the one the runner uses.
& rustup.exe default $env:RUSTUP_TOOLCHAIN
if ($LASTEXITCODE -ne 0) { throw 'Setting the default Rust toolchain failed.' }
if (!(Find-Sdk)) {
    Write-Warning 'No Windows SDK was found in the Visual Studio installation. Install the "Windows 11 SDK" component if a build fails on missing Windows.h.'
}
if (!(Get-Command python.exe -ErrorAction SilentlyContinue) -and !(Get-Command py.exe -ErrorAction SilentlyContinue)) {
    Write-Warning 'Python was not found. It is only needed when a native node module has to be built.'
}
$gitRoot = Split-Path (Split-Path (Get-Command git.exe).Source)
$env:Path = "$gitRoot\bin;$env:Path"
Get-Command bash.exe, npm.cmd, cargo.exe, gh.exe | Select-Object Name, Source
$installedTargets = & rustup.exe target list --installed
if ($installedTargets -notcontains 'x86_64-pc-windows-msvc') {
    throw "The default toolchain does not have the x86_64-pc-windows-msvc target installed."
}
& cargo.exe clippy --version
& node.exe --version
New-Item -ItemType Directory -Force -Path $root | Out-Null
Set-Location $root
if (!(Test-Path '.runner')) {
    $archive = "actions-runner-win-x64-$version.zip"
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    if (!(Test-Path $archive) -or (Get-FileHash $archive).Hash -ne $digest) {
        Invoke-WebRequest -UseBasicParsing "https://github.com/actions/runner/releases/download/v$version/$archive" -OutFile $archive
    }
    if ((Get-FileHash $archive -Algorithm SHA256).Hash -ne $digest) { throw 'Runner SHA256 mismatch.' }
    Expand-Archive -LiteralPath $archive -DestinationPath $root -Force
    $url = "https://github.com/$repo/settings/actions/runners/new?arch=x64&os=win"
    Start-Process $url
    Write-Host 'Copy ONLY the short-lived registration token after --token on the GitHub page. Do not use a PAT.'
    $token = Read-Host 'Runner registration token' -AsSecureString
    if (!$token.Length) { throw 'Registration token required.' }
    try {
        $env:ACTIONS_RUNNER_INPUT_TOKEN = [Net.NetworkCredential]::new('', $token).Password
        & .\config.cmd --unattended --url "https://github.com/$repo" --name "flickdash-win-$env:COMPUTERNAME" --labels flickdash-win --work _work
        if ($LASTEXITCODE -ne 0) { throw 'Registration failed. Request a fresh registration token.' }
    } finally {
        $env:ACTIONS_RUNNER_INPUT_TOKEN = $null
        $token.Dispose()
    }
}
Write-Host "Runner registered in $root with label 'flickdash-win'."
Write-Host "Run '.\run.cmd' in $root to start listening for jobs."
