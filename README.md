# Neon for Keychron

> [!WARNING]
> **UNOFFICIAL OPEN-SOURCE PROJECT — NOT A KEYCHRON PRODUCT.**
> **Neon for Keychron is an independent, community-developed open-source project. It is NOT made by, affiliated with, endorsed by, sponsored by, or supported by Keychron. "Keychron" and "K8 Pro" are trademarks of their respective owners and are used strictly to identify compatible hardware.**
>
> **OPEN-SOURCE "AS IS" — NO LIABILITY FOR BRICKED HARDWARE.**
> **This software, its scripts, and the optional QMK firmware source patch are released as open source (MIT / GPL-2.0-or-later) with NO WARRANTY of any kind. Flashing custom firmware carries inherent risk. Neither the author nor any contributors take any responsibility or liability for bricked keyboards, hardware damage, voided warranties, or data loss. You audit, build, install, and flash everything strictly at your own risk.**

[![Platform: Windows 10/11](https://img.shields.io/badge/platform-Windows%2010%2F11-0078D4?style=flat-square)](#)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust%20%2B%20Win32-dea584?style=flat-square)](#)
[![Binary Size](https://img.shields.io/badge/binary-~265%20KB-27272a?style=flat-square)](#)
[![Idle CPU](https://img.shields.io/badge/idle%20CPU-0.0%25-10b981?style=flat-square)](#)
[![License: MIT / GPLv2](https://img.shields.io/badge/license-MIT%20%2F%20GPLv2-3f3f46?style=flat-square)](LICENSE)

An unofficial, lightweight, open-source native Windows tray utility (**pure Rust + Win32**, Matte Dark UI, `~265 KB` binary, `~11 MB` RAM, `0.0%` idle CPU) for **real-time battery telemetry** and **wireless RGB control** on the **Keychron K8 Pro ANSI RGB** over **Bluetooth** and **USB** — powered by an open-source bidirectional **NK-BT-LINK** QMK protocol.

<p align="center">
  <img src="docs/assets/demo.gif" alt="Neon for Keychron Demo — Matte Dark Tray Popup, Wireless RGB & Battery Telemetry" width="760" />
</p>

---

## Why This Exists

Windows does not display Bluetooth battery levels for the Keychron K8 Pro (its Classic Bluetooth **CKBT51** module exposes neither BLE GATT Battery Service `0x180F` nor BT Raw HID).

**Neon for Keychron** solves this with zero polling and without breaking VIA:

- **Live tray battery badge** — crisp 32×32 pixel-art percentage icon with semantic colors (white / amber `<25%` / red `<15%` / emerald when charging).
- **Matte Dark popup** — battery `%`, cell voltage (`mV`), connection badge (`BT` / `USB`), and wireless buttons (`RGB ON/OFF`, brightness `-`/`+`, effect mode `M#`, and `↻` instant BT sync).
- **Zero-polling architecture** — event-driven via `WM_INPUT` (`0.0%` idle CPU, no WebView/Electron).
- **100% offline & auditable** — no internet access, no admin privileges, no keylogging, no precompiled binaries shipped.
- **VIA preserved** — `usevia.app` continues working over USB for macros, remaps, and lighting.

---

## How NK-BT-LINK Works

```text
Keychron K8 Pro (STM32L432 + CKBT51)             Windows (neon-for-keychron.exe)
────────────────────────────────────             ───────────────────────────────
  Uplink (BT / USB Consumer Control 0x000C:0x0001)
  ───────────────────────────────────────────►   WM_INPUT (RIDEV_INPUTSINK)
    0x0300  Battery % + Charging bit               Updates tray icon & popup
    0x0400  Voltage (mV)                           Saves state.json cache
    0x0500  RGB ON/OFF + Brightness                Optional low-battery toast
    0x0600  RGB Effect Mode / 0x0700 Hue

  Downlink (BT Keyboard PDO Col01, no admin)
  ◄───────────────────────────────────────────   IOCTL_KEYBOARD_SET_INDICATORS
    16-bit frame [0xA | cmd | param | XOR CRC]     CLK=ScrollLock, DATA=Kana
    Decoded in QMK led_update_user(led_t)          Preserves NumLock/CapsLock
    Commands: PING, RGB toggle, brightness, mode   Never toggles Windows VK_*

  USB On-Demand (Raw HID 0xFF60:0x0061)
  ◄──────────────────────────────────────────►   Command 0xAC (500 ms timeout)
```

---

## How to Install?

This repository is intentionally **source-only** (no prebuilt `.exe` files and no original or precompiled Keychron firmware `.bin` files are distributed). You can install it using the **Agentic Installer** (recommended) or build it manually.

### Option 1: Agentic Install (Recommended — Audit First with Your AI Agent)

#### What is "Agentic Install"?
Instead of downloading an unknown `.exe` or blindly running install scripts from the internet, **Agentic Install** lets your own AI coding agent (**Claude Code**, **Codex**, **Cursor**, **Antigravity**, **T3 Code**, **Windsurf**, etc.) act as a personal security auditor and installer:

1. **Read-Only Security Audit:** Your agent reads the entire codebase (~2,200 lines of pure Rust across 6 modules in `src/`, the PowerShell scripts in `tools/`, and the QMK patch in `firmware/qmk-patch/`) and checks every security invariant (zero networking, zero keylogging, strict `VID_3434/PID_0280` filtering, no admin/UAC elevation).
2. **Human Approval Gate:** The agent presents a PASS/FAIL audit report to you and **waits for your explicit approval** before running any build or install step.
3. **Hardware Pre-Flight & Local Build:** After you approve, the agent checks that your Keychron K8 Pro (`VID_3434 / PID_0280`) is detected, compiles `neon-for-keychron.exe` locally from the exact source code it just audited, and installs it into `%LOCALAPPDATA%\Programs\NeonForKeychron\`.
4. **Safe Firmware Workflow (Optional & Backup-First):** If you also want the custom QMK firmware, the agent clones Keychron's official open-source QMK repo, applies our patch from `firmware/qmk-patch/`, compiles the firmware locally, **dumps a verified 256 KB backup of your stock flash first**, and only flashes after your explicit confirmation.

#### How to run Agentic Install
Clone or download this repository, open it in your AI coding agent, and paste this prompt:

> *"Read `AGENT_INSTALL.md`, audit the entire source code, scripts, and QMK patch for security and privacy, report your PASS/FAIL findings to me, and wait for my explicit approval before building, installing, or flashing anything."*

Full machine-readable & human-auditable runbook: [`AGENT_INSTALL.md`](AGENT_INSTALL.md).

---

### Option 2: Manual Build from Source (Windows)

Requires [Rust (`cargo`)](https://rustup.rs/) with the Windows MSVC toolchain:

```powershell
git clone https://github.com/IIIIII99/neon-for-keychron.git
cd neon-for-keychron
.\tools\install.ps1
```

This compiles `--release` locally, installs to `%LOCALAPPDATA%\Programs\NeonForKeychron\neon-for-keychron.exe`, and launches the tray app.

---

## QMK Firmware (Build from Source — Keychron K8 Pro ANSI RGB Only)

> **Important:**
> - Only for **Keychron K8 Pro ANSI RGB** (`VID_3434 / PID_0280`, STM32L432). Do **not** flash onto ISO, white-backlight, or other Keychron models.
> - **No original or precompiled Keychron firmware files are distributed in this repository.** You compile the firmware yourself from Keychron's official open-source QMK repository plus our auditable patch in [`firmware/qmk-patch/`](firmware/qmk-patch/README.md).

1. **Build the custom firmware** using [QMK MSYS](https://msys.qmk.fm/) (see [`firmware/qmk-patch/README.md`](firmware/qmk-patch/README.md)):
   ```bash
   git clone --branch wireless_playground --depth 1 https://github.com/Keychron/qmk_firmware.git
   cd qmk_firmware
   git submodule update --init --recursive
   git apply /path/to/neon-for-keychron/firmware/qmk-patch/k8_pro_usb_battery.patch
   cp -r /path/to/neon-for-keychron/firmware/qmk-patch/keymaps/neon_lab keyboards/keychron/k8_pro/ansi/rgb/keymaps/
   make keychron/k8_pro/ansi/rgb:neon_lab -j4
   ```
2. **Enter STM32 DFU mode (`0483:df11`):** switch the keyboard toggle to **Cable**, unplug USB-C, hold **`Esc`**, and plug USB-C back in.
3. **Mandatory — back up your stock firmware first (256 KB):**
   ```powershell
   New-Item -ItemType Directory -Force -Path firmware\backup | Out-Null
   dfu-util -a 0 -d 0483:df11 -s 0x08000000:262144 -U firmware\backup\my_k8_pro_stock_backup.bin
   ```
4. **Flash your newly compiled firmware:**
   ```powershell
   dfu-util -a 0 -d 0483:df11 -s 0x08000000:leave -D path\to\keychron_k8_pro_ansi_rgb_neon_lab.bin
   ```
5. **Restore your stock backup at any time (in DFU mode):**
   ```powershell
   .\tools\restore-backup.ps1 -BinPath firmware\backup\my_k8_pro_stock_backup.bin
   ```

---

## Usage

- **Left-click tray icon:** toggle the Matte Dark status & wireless RGB popup.
- **Right-click tray icon:**
  - `Refresh (BT / USB)` — query USB `0xAC` or send wireless BT `PING`.
  - `Reload settings` — reload `%APPDATA%\neon-for-keychron\settings.json`.
  - `Start with Windows` — toggle `HKCU\...\Run\NeonForKeychron`.
  - `Settings (settings.json)` — open configuration file.
  - `Exit` — close the app cleanly.
- **Keyboard shortcut:** press `Fn + B` on the K8 Pro to immediately push battery + RGB telemetry over Bluetooth.

### Configuration (`%APPDATA%\neon-for-keychron\settings.json`)

```json
{
  "version": 1,
  "low_battery_threshold": 20,
  "critical_battery_threshold": 10,
  "notify_low_battery": true,
  "notify_charging_change": true,
  "neon_island_bus_enabled": false,
  "neon_island_pipe": "\\\\.\\pipe\\neon-island"
}
```

---

## Security & Privacy

- **Zero network code:** `Cargo.toml` depends exclusively on `serde`, `serde_json`, and `windows`.
- **No keylogging:** `WM_INPUT` registers only Consumer Control (`0x000C:0x0001`), strictly filtered to `VID_3434 / PID_0280`.
- **No admin privileges:** Runs entirely in user space (`%LOCALAPPDATA%` & `%APPDATA%`).
- **Local IPC opt-in:** Named-pipe event emitter (`src/notify.rs`) is disabled by default, strictly validates `\\.\pipe\<name>` (rejecting `..`, slashes, and file paths), and writes asynchronously with a 150 ms overlapped timeout.
- **Known protocol boundary (BT downlink):** The NK-BT-LINK Bluetooth downlink uses `IOCTL_KEYBOARD_SET_INDICATORS` with a 4-bit magic nibble and 4-bit XOR checksum and is **unauthenticated** within the local Windows user session. Any process running in the same user session could toggle keyboard RGB or request status. To prevent flash wear, **no BT downlink command writes to STM32 EEPROM/flash** (e.g., NKRO toggle is RAM-only).
- **100% source-only public repo:** No opaque `.exe` or `.bin` blobs; `tools/install.ps1` remaps local home paths (`--remap-path-prefix`) during release builds.

---

## License

- **Windows application (`src/`, `tools/`, `docs/`):** **MIT License** — see [`LICENSE`](LICENSE).
- **QMK firmware patch (`firmware/qmk-patch/`):** **GPL-2.0-or-later** — see [`LICENSE`](LICENSE) and the full verbatim GPLv2 text in [`firmware/qmk-patch/LICENSE-GPL-2.0.txt`](firmware/qmk-patch/LICENSE-GPL-2.0.txt).

---

## Legal Notice & Disclaimer

**Neon for Keychron is an independent, unofficial open-source community project and is NOT a product of Keychron. It is not affiliated with, endorsed by, sponsored by, or supported by Keychron. "Keychron", "K8 Pro", and related names are trademarks of their respective owners and are used solely for nominative identification of compatible hardware.**

**All software, scripts, documentation, and QMK source patches in this repository are provided "AS IS", without warranty of any kind, express or implied (including, without limitation, warranties of merchantability, fitness for a particular purpose, and non-infringement). Flashing custom firmware to a keyboard carries inherent risk, including temporary or permanent bricking if flashed to an incompatible model or interrupted mid-transfer. Always verify your exact hardware model (`Keychron K8 Pro ANSI RGB`, `VID_3434 / PID_0280`) and back up your stock flash before making any changes. Neither the author nor any contributors accept any liability or responsibility for bricked devices, hardware damage, voided manufacturer warranties, or data loss. Use strictly at your own risk.**
