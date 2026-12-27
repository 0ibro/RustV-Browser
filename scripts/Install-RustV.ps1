[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$MsiPath,
    [Parameter(Mandatory = $true)][string]$InstallDir,
    [Parameter(Mandatory = $true)][string]$PolicyPath,
    [Parameter(Mandatory = $true)][string]$AutoConfigPath,
    [Parameter(Mandatory = $true)][string]$RustVCfgPath,
    [switch]$ImportOriginalProfile
)
$ErrorActionPreference = 'Stop'
try {
    if (-not (Test-Path -LiteralPath $MsiPath -PathType Leaf)) { throw "Firefox MSI was not found: $MsiPath" }
    if (-not (Test-Path -LiteralPath $PolicyPath -PathType Leaf)) { throw "RustV policy file was not found: $PolicyPath" }
    if (-not (Test-Path -LiteralPath $AutoConfigPath -PathType Leaf)) { throw "RustV AutoConfig bootstrap was not found: $AutoConfigPath" }
    if (-not (Test-Path -LiteralPath $RustVCfgPath -PathType Leaf)) { throw "RustV transparency UI script was not found: $RustVCfgPath" }

    $rustvDataDir = Join-Path $InstallDir '_RustV'
    New-Item -ItemType Directory -Path $rustvDataDir -Force | Out-Null
    $profileMode = if ($ImportOriginalProfile) { 'import' } else { 'fresh' }
    [IO.File]::WriteAllText((Join-Path $rustvDataDir 'profile-mode.txt'), $profileMode, [Text.Encoding]::ASCII)

    $signature = Get-AuthenticodeSignature -FilePath $MsiPath
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Mozilla') {
        throw "The Firefox installer does not have a valid Mozilla signature."
    }

    $policy = Get-Content -LiteralPath $PolicyPath -Raw | ConvertFrom-Json
    $prefs = $policy.policies.Preferences
    if ($prefs.'dom.ipc.processCount'.Value -ne 2 -or
        $prefs.'dom.ipc.processPrelaunch.fission.number'.Value -ne 1 -or
        $prefs.'browser.tabs.unloadOnLowMemory'.Value -ne $true -or
        $prefs.'network.prefetch-next'.Value -ne $false -or
        $prefs.'network.dns.disablePrefetch'.Value -ne $true -or
        $prefs.'media.av1.enabled'.Value -ne $false -or
        $prefs.'media.mediasource.vp9.enabled'.Value -ne $false) {
        throw "The RustV low-memory and low-CPU preferences are missing or have unexpected values."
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

    # Install the privileged RustV chrome button after the Mozilla MSI has finished.
    # This control changes only Firefox's page browser elements; it does not fade the
    # title bar, navigation toolbar, or tab strip.
    $autoConfigDirectory = Join-Path $InstallDir 'defaults\pref'
    New-Item -ItemType Directory -Path $autoConfigDirectory -Force | Out-Null
    Copy-Item -LiteralPath $AutoConfigPath -Destination (Join-Path $autoConfigDirectory 'rustv.js') -Force
    Copy-Item -LiteralPath $RustVCfgPath -Destination (Join-Path $InstallDir 'rustv.cfg') -Force

    $bootstrapText = Get-Content -LiteralPath (Join-Path $autoConfigDirectory 'rustv.js') -Raw
    if ($bootstrapText -notmatch 'general.config.filename' -or $bootstrapText -notmatch 'rustv.cfg') {
        throw 'RustV Firefox AutoConfig bootstrap verification failed.'
    }
    $rustvConfigText = Get-Content -LiteralPath (Join-Path $InstallDir 'rustv.cfg') -Raw
    if ($rustvConfigText -notmatch 'rustv-opacity-button' -or $rustvConfigText -notmatch 'rustv.content.opacity') {
        throw 'RustV Firefox transparency UI verification failed.'
    }

    $distributionDir = Join-Path $InstallDir 'distribution'
    New-Item -ItemType Directory -Path $distributionDir -Force | Out-Null
    $targetPolicy = Join-Path $distributionDir 'policies.json'
    Copy-Item -LiteralPath $PolicyPath -Destination $targetPolicy -Force
    $installedPolicy = Get-Content -LiteralPath $targetPolicy -Raw | ConvertFrom-Json
    $installedPrefs = $installedPolicy.policies.Preferences
    if ($installedPrefs.'dom.ipc.processCount'.Value -ne 2 -or
        $installedPrefs.'dom.ipc.processPrelaunch.fission.number'.Value -ne 1 -or
        $installedPrefs.'browser.tabs.unloadOnLowMemory'.Value -ne $true -or
        $installedPrefs.'network.prefetch-next'.Value -ne $false -or
        $installedPrefs.'network.dns.disablePrefetch'.Value -ne $true -or
        $installedPrefs.'media.av1.enabled'.Value -ne $false -or
        $installedPrefs.'media.mediasource.vp9.enabled'.Value -ne $false) {
        throw 'Firefox policy verification failed after copying policies.json.'
    }

    Write-Host 'Firefox is installed and the RustV low-memory / low-CPU profile is in place.'
    if ($ImportOriginalProfile) {
        Write-Host 'The profile manager will offer profiles from the installed Mozilla Firefox, if found.'
    } else {
        Write-Host 'The profile manager will create a clean RustV profile automatically.'
    }
    Write-Host 'The original Firefox profile is never modified or uploaded.'
    exit 0
}
catch {
    Write-Error $_
    exit 1
}
