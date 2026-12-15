param(
    [string]$BinPath = ""
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$backupDir = Join-Path $repo "firmware\backup"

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

Write-Host "Checking STM32 DFU devices (VID 0483:DF11)..."
& $dfu -l
Write-Host ""
Write-Host "Flashing backup image: $BinPath"
& $dfu -a 0 -d 0483:df11 -s 0x08000000:leave -D $BinPath
if ($LASTEXITCODE -ne 0) {
    Write-Error "dfu-util exited with error code $LASTEXITCODE"
    exit $LASTEXITCODE
}
Write-Host "Done! The keyboard will reboot with the restored firmware."
