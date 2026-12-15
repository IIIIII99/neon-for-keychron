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

# Strip local user profile paths from panic strings in the compiled binary
if (-not $env:RUSTFLAGS) {
    $env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=."
}

Write-Host "Building neon-for-keychron (release)..."
cargo build --release --locked
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$built = Join-Path $repo "target\release\neon-for-keychron.exe"
$installDir = Join-Path $env:LOCALAPPDATA "Programs\NeonForKeychron"
$installExe = Join-Path $installDir "neon-for-keychron.exe"

New-Item -ItemType Directory -Force -Path $installDir | Out-Null
Stop-Process -Name neon-for-keychron, neon-keychron -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

Copy-Item -Force $built $installExe
Write-Host "Installed: $installExe ($([Math]::Round((Get-Item $installExe).Length / 1KB, 1)) KB)"

if ($CopyArtifactsTo -and (Test-Path $CopyArtifactsTo)) {
    Copy-Item -Force $built (Join-Path $CopyArtifactsTo "neon-for-keychron.exe")
    Write-Host "Copied release binary to $CopyArtifactsTo"
}

if (-not $NoLaunch) {
    Start-Process -FilePath $installExe
    Start-Sleep -Seconds 1
    Get-Process neon-for-keychron -ErrorAction SilentlyContinue | Select-Object Name, Id, @{N='RAM_MB';E={[Math]::Round($_.WorkingSet64/1MB,2)}}, CPU
}
