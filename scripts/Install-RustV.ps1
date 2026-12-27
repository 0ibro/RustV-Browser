[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$MsiPath,
    [Parameter(Mandatory = $true)][string]$InstallDir,
    [Parameter(Mandatory = $true)][string]$PolicyPath
)
$ErrorActionPreference = 'Stop'
try {
    if (-not (Test-Path -LiteralPath $MsiPath -PathType Leaf)) { throw "Firefox MSI was not found: $MsiPath" }
    if (-not (Test-Path -LiteralPath $PolicyPath -PathType Leaf)) { throw "RustV policy file was not found: $PolicyPath" }
    $signature = Get-AuthenticodeSignature -FilePath $MsiPath
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Mozilla') {
        throw "The Firefox installer does not have a valid Mozilla signature."
    }
    $arguments = @(
        '/i',
        ('"{0}"' -f $MsiPath),
        ('INSTALL_DIRECTORY_PATH="{0}"' -f $InstallDir),
        'DESKTOP_SHORTCUT=false',
        'TASKBAR_SHORTCUT=false',
        'START_MENU_SHORTCUT=false',
        'REMOVE_DISTRIBUTION_DIR=false',
        '/quiet',
        '/norestart'
    )
    Write-Host 'Installing the official Mozilla Firefox package...'
    $process = Start-Process -FilePath (Join-Path $env:WINDIR 'System32\msiexec.exe') -ArgumentList $arguments -Wait -PassThru
    if ($process.ExitCode -notin @(0, 3010, 1641)) {
        throw "Firefox MSI installation failed with exit code $($process.ExitCode)."
    }
    $firefoxExe = Join-Path $InstallDir 'firefox.exe'
    if (-not (Test-Path -LiteralPath $firefoxExe -PathType Leaf)) {
        throw "Firefox installation finished, but firefox.exe was not found."
    }
    $policy = Get-Content -LiteralPath $PolicyPath -Raw | ConvertFrom-Json
    if (-not $policy.policies.Preferences.'dom.ipc.processCount') {
        throw 'The RustV performance policy is invalid or incomplete.'
    }
    $distributionDir = Join-Path $InstallDir 'distribution'
    New-Item -ItemType Directory -Path $distributionDir -Force | Out-Null
    $targetPolicy = Join-Path $distributionDir 'policies.json'
    Copy-Item -LiteralPath $PolicyPath -Destination $targetPolicy -Force
    $installedPolicy = Get-Content -LiteralPath $targetPolicy -Raw | ConvertFrom-Json
    if (-not $installedPolicy.policies.Preferences.'dom.ipc.processCount') {
        throw 'Firefox policy verification failed after copying policies.json.'
    }
    Write-Host 'Firefox is installed and the RustV performance policy is in place.'
    exit 0
}
catch {
    Write-Error $_
    exit 1
}
