# QMK Firmware Source Patch (Keychron K8 Pro ANSI RGB)

This directory contains **only** the open-source QMK modifications (licensed under **GPL-2.0-or-later**; see [`LICENSE-GPL-2.0.txt`](LICENSE-GPL-2.0.txt)). No original or precompiled Keychron firmware binaries are distributed in this public repository.

## Included Files

- `k8_pro_usb_battery.patch` — adds Raw HID command `0xAC` in `via_command_kb()` (`keyboards/keychron/k8_pro/k8_pro.c`) for on-demand USB battery/voltage reading while keeping VIA v12 (`0xAA`/`0xAB` untouched).
- `keymaps/neon_lab/keymap.c` & `rules.mk` — implements the bidirectional **NK-BT-LINK** Bluetooth telemetry & RGB control protocol with `VIA_ENABLE = yes`.
- `LICENSE-GPL-2.0.txt` — full verbatim text of the GNU General Public License v2.0.

## Building from Source (QMK MSYS / Linux / macOS)

1. Clone Keychron's official open-source QMK fork (tested on branch `wireless_playground`, commit `666862c`):
   ```bash
   git clone --branch wireless_playground --depth 1 https://github.com/Keychron/qmk_firmware.git
   cd qmk_firmware
   git submodule update --init --recursive
   ```
2. Apply the USB Raw HID patch and copy the `neon_lab` keymap:
   ```bash
   git apply /path/to/neon-keychron/firmware/qmk-patch/k8_pro_usb_battery.patch
   cp -r /path/to/neon-keychron/firmware/qmk-patch/keymaps/neon_lab keyboards/keychron/k8_pro/ansi/rgb/keymaps/
   ```
3. Compile:
   ```bash
   make keychron/k8_pro/ansi/rgb:neon_lab -j4
   ```
   Output binary: `.build/keychron_k8_pro_ansi_rgb_neon_lab.bin`.

## Disclaimer

Flashing custom firmware carries inherent risk. Verify your exact keyboard model (**Keychron K8 Pro ANSI RGB**, `VID_3434 / PID_0280`, STM32L432) and dump a full 256 KB backup of your stock flash before flashing. Use strictly at your own risk.
