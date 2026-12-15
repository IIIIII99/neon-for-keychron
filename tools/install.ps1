param(
    [switch]$NoLaunch,
    [string]$CopyArtifactsTo = ""
)

$ErrorActionPreference = "Stop"
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if (Test-Path $cargoBin) {
    $env:Path = "$cargoBin;$env:Path"
}

$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

Write-Host "Building neon-keychron (release)..."
cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$built = Join-Path $repo "target\release\neon-keychron.exe"
$installDir = Join-Path $env:LOCALAPPDATA "Programs\NeonKeychron"
$installExe = Join-Path $installDir "neon-keychron.exe"

New-Item -ItemType Directory -Force -Path $installDir | Out-Null
Stop-Process -Name neon-keychron -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

Copy-Item -Force $built $installExe
Write-Host "Installed: $installExe ($([Math]::Round((Get-Item $installExe).Length / 1KB, 1)) KB)"

if ($CopyArtifactsTo -and (Test-Path $CopyArtifactsTo)) {
    Copy-Item -Force $built (Join-Path $CopyArtifactsTo "neon-keychron.exe")
    $fw = Join-Path $repo "firmware\keychron_k8_pro_ansi_rgb_neon_battery.bin"
    if (Test-Path $fw) {
        Copy-Item -Force $fw (Join-Path $CopyArtifactsTo "keychron_k8_pro_ansi_rgb_neon_battery.bin")
    }
    Write-Host "Copied release artifacts to $CopyArtifactsTo"
}

if (-not $NoLaunch) {
    Start-Process -FilePath $installExe
    Start-Sleep -Seconds 1
    Get-Process neon-keychron -ErrorAction SilentlyContinue | Select-Object Name, Id, @{N='RAM_MB';E={[Math]::Round($_.WorkingSet64/1MB,2)}}, CPU
}
