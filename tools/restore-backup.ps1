param(
    [string]$BinPath = "",
    [switch]$Force
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$backupDir = Join-Path $repo "firmware\backup"
$expectedSize = 262144  # 256 KB full STM32L432 flash dump

if (-not $BinPath) {
    $candidates = @()
    if (Test-Path $backupDir) {
        $candidates = Get-ChildItem -Path $backupDir -Filter "*.bin" | Sort-Object LastWriteTime -Descending
    }
    if ($candidates.Count -gt 0) {
        $BinPath = $candidates[0].FullName
        Write-Host "Selected backup image: $BinPath"
    } else {
        Write-Error "No .bin backup image found in $backupDir. Pass -BinPath <path-to-backup.bin>."
        exit 1
    }
}

if (-not (Test-Path $BinPath)) {
    Write-Error "Firmware image not found: $BinPath"
    exit 1
}

$fileItem = Get-Item $BinPath
$sha256 = (Get-FileHash -Path $BinPath -Algorithm SHA256).Hash

Write-Host "Image path : $($fileItem.FullName)"
Write-Host "Image size : $($fileItem.Length) bytes (expected stock dump: $expectedSize bytes)"
Write-Host "SHA256     : $sha256"

if ($fileItem.Length -ne $expectedSize -and -not $Force) {
    Write-Error "Refusing to flash: image size ($($fileItem.Length) B) does not match a full 256 KB ($expectedSize B) stock flash backup. Verify the file and re-run with -Force if intentional."
    exit 1
}

$dfuCmd = Get-Command dfu-util -ErrorAction SilentlyContinue
$dfu = if ($dfuCmd) {
    $dfuCmd.Source
} else {
    @(
        "C:\QMK_MSYS\opt\qmk\bin\dfu-util.exe",
        "C:\QMK_MSYS\mingw64\bin\dfu-util.exe",
        "C:\QMK_MSYS\ucrt64\bin\dfu-util.exe",
        "C:\QMK_MSYS\usr\bin\dfu-util.exe"
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
}

if (-not $dfu) {
    Write-Error "dfu-util.exe not found in PATH or C:\QMK_MSYS. Install QMK MSYS or dfu-util first."
    exit 1
}

Write-Host ""
Write-Host "Checking STM32 DFU devices (VID 0483:DF11)..."
& $dfu -l

if (-not $Force) {
    Write-Host ""
    $confirm = Read-Host "Type FLASH to write this image to Keychron K8 Pro (STM32 DFU 0483:df11)"
    if ($confirm -cne "FLASH") {
        Write-Host "Aborted by user."
        exit 1
    }
}

Write-Host "Flashing backup image: $($fileItem.FullName)"
& $dfu -a 0 -d 0483:df11 -s 0x08000000:leave -D $fileItem.FullName
if ($LASTEXITCODE -ne 0) {
    Write-Error "dfu-util exited with error code $LASTEXITCODE"
    exit $LASTEXITCODE
}
Write-Host "Done! The keyboard will reboot with the restored firmware."
