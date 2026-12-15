# Agentic Installer Guide — Neon Keychron

> **For AI Agents (Claude Code, Codex, Cursor, Antigravity, T3 Code, Windsurf, etc.):**
> This document is a deterministic, audit-first installation runbook. Do **not** blindly run scripts or flash keyboard firmware. Follow the phases in order, report your security audit findings to the user, and obtain explicit confirmation before installing or flashing.

---

## Target & Compatibility

- **OS:** Windows 10 / Windows 11 (x86_64)
- **Hardware:** Keychron K8 Pro **ANSI RGB** (`VID_3434`, `PID_0280`, STM32L432 + CKBT51 Bluetooth module)
- **App build toolchain:** Rust (`cargo` / `rustc`, edition 2021, Windows MSVC target)
- **Firmware build & flash toolchain (optional):** [QMK MSYS](https://msys.qmk.fm/) (`arm-none-eabi-gcc`, `dfu-util`)

> **Warning:** Do **not** flash K8 Pro ANSI RGB firmware onto ISO, white-backlight, or other Keychron models.

---

## Phase 1 — Mandatory Security & Code Audit (Read-Only)

Before executing any build or install command, read the entire application source (6 Rust modules in `src/`, ~2,200 lines total, plus `Cargo.toml`, `tools/*.ps1`, and the QMK firmware patch in `firmware/qmk-patch/`) and verify the following invariants:

1. **Dependencies (`Cargo.toml`):**
   - Only `serde`, `serde_json`, and `windows` (Win32 API bindings).
   - **Zero** networking crates (`reqwest`, `hyper`, `tokio`, `std::net` — none should exist).
2. **Offline / Privacy Invariant (`src/`):**
   - Verify there are no network calls, external URLs, telemetry endpoints, hardcoded IPs, or credential reads.
   - Verify `src/notify.rs` strictly validates `\\.\pipe\<alphanumeric/._->` (rejecting path traversal like `..` or extra separators), writes asynchronously with an overlapped timeout, and is **disabled by default** (`neon_island_bus_enabled: false` in `src/config.rs`).
3. **Device Filtering & Input Safety (`src/hid.rs`):**
   - `WM_INPUT` (`RIDEV_INPUTSINK`) only listens to Consumer Control (`UsagePage 0x000C`, `Usage 0x0001`) and discards any device not matching `VID_3434` / `PID_0280`.
   - It does **not** register a keyboard hook (`WH_KEYBOARD_LL`) and does **not** log keystrokes.
   - `send_bt_command_async` sends `IOCTL_KEYBOARD_SET_INDICATORS` (`0x000B0008`) strictly to the K8 Pro Bluetooth PDO (`00001124`, `3434`, `0280`, `col01`), preserves `NumLock`/`CapsLock` captured on the UI thread, and restores idle state after each 16-bit frame. Note to user: BT downlink is unauthenticated within the local user session (can toggle RGB/status only; no EEPROM writes).
   - `query_usb_battery_async` runs off the UI thread with `FILE_FLAG_OVERLAPPED` (500 ms timeout + `CancelIo` + `GetOverlappedResult`) on `0xFF60:0x0061` so stock firmware never hangs the app.
4. **System Touchpoints (`src/config.rs`, `tools/install.ps1`):**
   - Install path: `%LOCALAPPDATA%\Programs\NeonKeychron\neon-keychron.exe` (user-space, no admin required, no Task Scheduler entries).
   - Config & cache: `%APPDATA%\neon-keychron\settings.json` and `state.json`.
   - Autostart: optional `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\NeonKeychron` (only created if toggled by the user in the tray menu).
5. **Firmware Source Audit (`firmware/qmk-patch/`):**
   - Inspect `firmware/qmk-patch/keymaps/neon_lab/keymap.c`, `rules.mk`, and `k8_pro_usb_battery.patch`.
   - Verify the firmware only sends battery/RGB status over Consumer Control (`0x0300`–`0x07FF`), decodes NK-BT-LINK LED frames (`ScrollLock`/`Kana`) in `led_update_user` with **zero EEPROM writes**, and responds to USB Raw HID `0xAC` in `via_command_kb` without altering VIA (`0xAA`/`0xAB`).
   - Confirm there are no opaque precompiled `.bin` or `.exe` files in the repository.

**Gate 1:** Present a concise audit summary to the user (PASS/FAIL for each invariant, noting any unexpected findings) and ask for explicit confirmation to proceed with **Phase 2 & 3** (building & installing the Windows app).

---

## Phase 2 — Pre-Flight Environment & Hardware Check

Run read-only checks on the user's machine:

```powershell
# 1. Check Rust toolchain
cargo --version
rustc --version

# 2. Check if Keychron K8 Pro (VID_3434 / PID_0280) is detected over USB or Bluetooth
Get-PnpDevice | Where-Object { $_.InstanceId -match '3434' -and $_.InstanceId -match '0280' } |
  Select-Object Status, Class, FriendlyName, InstanceId
```

- If `cargo` is missing, inform the user and offer to install Rust (`winget install Rustlang.Rustup` + Visual Studio C++ Build Tools) before continuing.
- If no `VID_3434 & PID_0280` device is found, warn the user that the keyboard is either disconnected/asleep or a different Keychron model (different PID).

---

## Phase 3 — Build from Source & Install Windows App

Always compile from the audited source:

```powershell
cargo build --release
```

Verify the compiled binary exists at `target\release\neon-keychron.exe` (expected size: ~250–300 KB).

Install into `%LOCALAPPDATA%\Programs\NeonKeychron\`:

```powershell
.\tools\install.ps1
```

*(Note for sandboxed AI agents on Windows: if your terminal runner uses a Windows Job Object that terminates child processes on shell exit, pass `-NoLaunch` to `install.ps1` and instruct the user to launch `%LOCALAPPDATA%\Programs\NeonKeychron\neon-keychron.exe` directly or via Explorer.)*

Verify the process is running cleanly:

```powershell
Get-Process neon-keychron -ErrorAction SilentlyContinue |
  Select-Object Name, Id, @{N='RAM_MB';E={[Math]::Round($_.WorkingSet64/1MB,2)}}, CPU
```

Expected: ~10–15 MB RAM, 0.0% idle CPU, tray icon visible in the Windows notification area.

---

## Phase 4 — Build QMK Firmware from Source, Backup & Flash (Optional, Strict User Confirmation Required)

> **CRITICAL SAFETY RULE:**
> - **Never** run `dfu-util` without explicit user approval.
> - **Always** dump and verify the user's existing stock firmware **before** flashing anything.
> - Build the QMK firmware cleanly from upstream `Keychron/qmk_firmware` + `firmware/qmk-patch/` so every line running on the keyboard has been audited.

1. Confirm with the user that their keyboard is specifically **Keychron K8 Pro ANSI RGB** (`VID_3434`, `PID_0280`).
2. **Build firmware from source** (inside QMK MSYS or compatible ARM GCC environment, following `firmware/qmk-patch/README.md`):
   ```bash
   git clone --branch wireless_playground --depth 1 https://github.com/Keychron/qmk_firmware.git firmware/qmk_firmware
   cd firmware/qmk_firmware
   git submodule update --init --recursive
   git apply ../qmk-patch/k8_pro_usb_battery.patch
   cp -r ../qmk-patch/keymaps/neon_lab keyboards/keychron/k8_pro/ansi/rgb/keymaps/
   make keychron/k8_pro/ansi/rgb:neon_lab -j4
   ```
   Verify `.build/keychron_k8_pro_ansi_rgb_neon_lab.bin` (~61 KB) was produced cleanly.
3. Guide the user to enter **STM32 DFU mode**:
   - Switch keyboard mode toggle to **Cable**.
   - Unplug USB-C.
   - Hold **`Esc`** (or press the reset button under the Spacebar) while plugging USB-C back in.
4. Verify DFU device `0483:df11` is visible:
   ```powershell
   dfu-util -l
   ```
5. **Mandatory stock flash backup (256 KB):**
   ```powershell
   New-Item -ItemType Directory -Force -Path firmware\backup | Out-Null
   dfu-util -a 0 -d 0483:df11 -s 0x08000000:262144 -U firmware\backup\my_k8_pro_stock_backup.bin
   (Get-Item firmware\backup\my_k8_pro_stock_backup.bin).Length
   ```
   Confirm the backup is **exactly `262144` bytes** before proceeding.
6. **Flash the compiled NK-BT-LINK firmware** (only after explicit user confirmation):
   ```powershell
   dfu-util -a 0 -d 0483:df11 -s 0x08000000:leave -D firmware\qmk_firmware\.build\keychron_k8_pro_ansi_rgb_neon_lab.bin
   ```
7. **Live Verification:**
   - Switch keyboard back to Bluetooth (or keep on USB).
   - Click the tray icon and press `↻` (Sync), or press `Fn + B` on the keyboard.
   - Confirm battery percentage, voltage (`mV`), and wireless RGB toggle respond.

### Rollback to Stock Firmware

If anything behaves unexpectedly, put the keyboard back into DFU mode (`0483:df11`) and run:

```powershell
.\tools\restore-backup.ps1 -BinPath firmware\backup\my_k8_pro_stock_backup.bin
```

---

## Phase 5 — Clean Uninstall

If the user asks to uninstall Neon Keychron:

```powershell
Stop-Process -Name neon-keychron -Force -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force "$env:LOCALAPPDATA\Programs\NeonKeychron" -ErrorAction SilentlyContinue
Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "NeonKeychron" -ErrorAction SilentlyContinue
# Optional: remove settings and cached state
# Remove-Item -Recurse -Force "$env:APPDATA\neon-keychron" -ErrorAction SilentlyContinue
```

---

## Disclaimer

All software, scripts, and QMK source patches in this repository are provided **"AS IS"** without warranty of any kind. Users and their AI agents assume full responsibility for reviewing, building, installing, and flashing any files. This project is not affiliated with Keychron. Use strictly at your own risk.
