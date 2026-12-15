use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use windows::core::GUID;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetHidGuid, HidD_GetPreparsedData,
    HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS,
};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_IO_PENDING, HWND, LPARAM, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING,
};
use windows::Win32::System::IO::{CancelIo, DeviceIoControl, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL, VK_NUMLOCK};
use windows::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, RegisterRawInputDevices, HRAWINPUT, RAWINPUT,
    RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_INPUTSINK, RIDI_DEVICEINFO, RIDI_DEVICENAME,
    RID_DEVICE_INFO, RID_INPUT, RIM_TYPEHID,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const KEYCHRON_VID: u32 = 0x3434;
pub const K8_PRO_ANSI_RGB_PID: u32 = 0x0280;

/// Custom QMK Consumer Usage encoding (USB HID Consumer Page 0x0C Reserved range 0x02AE..0xFFFF)
pub const USAGE_PREFIX_MASK: u16 = 0xFF00;
pub const USAGE_BATTERY_PREFIX: u16 = 0x0300;
pub const USAGE_VOLTAGE_PREFIX: u16 = 0x0400;
pub const USAGE_RGB_STATE_PREFIX: u16 = 0x0500;
pub const USAGE_RGB_MODE_PREFIX: u16 = 0x0600;
pub const USAGE_RGB_HUE_PREFIX: u16 = 0x0700;

/// Custom QMK USB Raw HID command (on Usage Page 0xFF60, Usage 0x61)
pub const RAW_HID_CMD_BATTERY: u8 = 0xAC;

/// NK-BT-LINK Downlink commands (PC -> K8 Pro over BT via IOCTL_KEYBOARD_SET_INDICATORS)
pub const NK_CMD_PING_STATUS: u8 = 0x1;
pub const NK_CMD_RGB_TOGGLE: u8 = 0x2;
pub const NK_CMD_RGB_BRIGHTNESS: u8 = 0x5;
pub const NK_CMD_RGB_MODE_NEXT: u8 = 0x6;

pub const WM_APP_USB_READING: u32 = WM_APP + 3;

const IOCTL_KEYBOARD_SET_INDICATORS: u32 = 0x000B_0008;
const GUID_DEVINTERFACE_KEYBOARD: GUID = GUID::from_u128(0x884b96c3_56ef_11d1_bc8c_00a0c91405dd);

static BT_TX_BUSY: AtomicBool = AtomicBool::new(false);
static USB_RX_BUSY: AtomicBool = AtomicBool::new(false);

/// Reads the current NumLock/CapsLock indicator mask on the UI thread (which owns a Win32
/// message queue, ensuring `GetKeyState` reflects up-to-date lock states).
pub fn current_lock_led_flags() -> u16 {
    unsafe {
        let mut flags: u16 = 0;
        if (GetKeyState(VK_NUMLOCK.0 as i32) & 1) != 0 {
            flags |= 0x0002;
        }
        if (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 {
            flags |= 0x0004;
        }
        flags
    }
}

#[repr(C)]
#[derive(Default)]
struct KeyboardIndicatorParameters {
    unit_id: u16,
    led_flags: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Unknown,
    Bluetooth,
    Usb,
}

impl Transport {
    pub fn label(self) -> &'static str {
        match self {
            Transport::Bluetooth => "BT",
            Transport::Usb => "USB",
            Transport::Unknown => "Offline",
        }
    }

    pub fn bus_str(self) -> &'static str {
        match self {
            Transport::Bluetooth => "bluetooth",
            Transport::Usb => "usb",
            Transport::Unknown => "unknown",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "bluetooth" => Transport::Bluetooth,
            "usb" => Transport::Usb,
            _ => Transport::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum HidEvent {
    Battery {
        percent: u8,
        charging: bool,
        transport: Transport,
    },
    Voltage {
        voltage_mv: u16,
        transport: Transport,
    },
    RgbState {
        enabled: bool,
        brightness_pct: u8,
        transport: Transport,
    },
    RgbMode {
        mode: u8,
        transport: Transport,
    },
    RgbHue {
        _hue: u8,
        transport: Transport,
    },
}

pub fn register_consumer_raw_input(hwnd: HWND) -> bool {
    let rid = RAWINPUTDEVICE {
        usUsagePage: 0x000C, // Consumer Devices
        usUsage: 0x0001,     // Consumer Control
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    };
    unsafe {
        RegisterRawInputDevices(&[rid], std::mem::size_of::<RAWINPUTDEVICE>() as u32).is_ok()
    }
}

pub fn handle_raw_input(lparam: isize) -> Option<HidEvent> {
    let hraw = HRAWINPUT(lparam as *mut std::ffi::c_void);
    let mut size: u32 = 0;
    let header_size = std::mem::size_of::<RAWINPUTHEADER>() as u32;

    unsafe {
        if GetRawInputData(hraw, RID_INPUT, None, &mut size, header_size) != 0 || size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        if GetRawInputData(
            hraw,
            RID_INPUT,
            Some(buf.as_mut_ptr() as *mut _),
            &mut size,
            header_size,
        ) != size
        {
            return None;
        }

        let raw = &*(buf.as_ptr() as *const RAWINPUT);
        if raw.header.dwType != RIM_TYPEHID.0 {
            return None;
        }

        let mut info = RID_DEVICE_INFO {
            cbSize: std::mem::size_of::<RID_DEVICE_INFO>() as u32,
            ..Default::default()
        };
        let mut info_size = info.cbSize;
        if GetRawInputDeviceInfoW(
            raw.header.hDevice,
            RIDI_DEVICEINFO,
            Some(&mut info as *mut _ as *mut _),
            &mut info_size,
        ) == u32::MAX
        {
            return None;
        }
        if info.dwType != RIM_TYPEHID {
            return None;
        }
        let hid_info = info.Anonymous.hid;
        if hid_info.dwVendorId != KEYCHRON_VID
            || hid_info.dwProductId != K8_PRO_ANSI_RGB_PID
            || hid_info.usUsagePage != 0x000C
        {
            return None;
        }

        let mut name_len: u32 = 0;
        GetRawInputDeviceInfoW(raw.header.hDevice, RIDI_DEVICENAME, None, &mut name_len);
        let transport = if name_len > 0 && name_len < 1024 {
            let mut wbuf = vec![0u16; name_len as usize];
            if GetRawInputDeviceInfoW(
                raw.header.hDevice,
                RIDI_DEVICENAME,
                Some(wbuf.as_mut_ptr() as *mut _),
                &mut name_len,
            ) != u32::MAX
            {
                let path = String::from_utf16_lossy(&wbuf).to_ascii_lowercase();
                if path.contains("00001124") || path.contains("bthenum") {
                    Transport::Bluetooth
                } else {
                    Transport::Usb
                }
            } else {
                Transport::Bluetooth
            }
        } else {
            Transport::Bluetooth
        };

        let hid = &raw.data.hid;
        let report_size = hid.dwSizeHid as usize;
        let report_count = hid.dwCount as usize;
        if report_size < 3 || report_count == 0 {
            return None;
        }

        let data_ptr = hid.bRawData.as_ptr();
        let data_offset = data_ptr as usize - buf.as_ptr() as usize;
        let total_bytes = report_count.checked_mul(report_size)?;
        if data_offset.checked_add(total_bytes).is_none_or(|end| end > buf.len()) {
            return None;
        }
        for i in 0..report_count {
            let rec = std::slice::from_raw_parts(data_ptr.add(i * report_size), report_size);
            let code = u16::from_le_bytes([rec[1], rec[2]]);
            match code & USAGE_PREFIX_MASK {
                USAGE_BATTERY_PREFIX => {
                    let charging = (code & 0x0080) != 0;
                    let pct = (code & 0x007F) as u8;
                    if pct <= 100 {
                        return Some(HidEvent::Battery {
                            percent: pct,
                            charging,
                            transport,
                        });
                    }
                }
                USAGE_VOLTAGE_PREFIX => {
                    let steps = (code & 0x00FF) as u16;
                    let mv = 2500u16.saturating_add(steps.saturating_mul(10));
                    if (2500..=5050).contains(&mv) {
                        return Some(HidEvent::Voltage {
                            voltage_mv: mv,
                            transport,
                        });
                    }
                }
                USAGE_RGB_STATE_PREFIX => {
                    let enabled = (code & 0x0080) != 0;
                    let val7 = (code & 0x007F) as u16;
                    let brightness_pct = ((val7 * 100 + 63) / 127).min(100) as u8;
                    return Some(HidEvent::RgbState {
                        enabled,
                        brightness_pct,
                        transport,
                    });
                }
                USAGE_RGB_MODE_PREFIX => {
                    return Some(HidEvent::RgbMode {
                        mode: (code & 0x003F) as u8,
                        transport,
                    });
                }
                USAGE_RGB_HUE_PREFIX => {
                    return Some(HidEvent::RgbHue {
                        _hue: (code & 0x00FF) as u8,
                        transport,
                    });
                }
                _ => {}
            }
        }
    }
    None
}

fn find_bt_k8_keyboard_path() -> Option<Vec<u16>> {
    unsafe {
        let dev_info = SetupDiGetClassDevsW(
            Some(&GUID_DEVINTERFACE_KEYBOARD),
            None,
            None,
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
        .ok()?;

        let mut found = None;
        let mut idx = 0u32;
        loop {
            let mut iface_data = SP_DEVICE_INTERFACE_DATA {
                cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInterfaces(
                dev_info,
                None,
                &GUID_DEVINTERFACE_KEYBOARD,
                idx,
                &mut iface_data,
            )
            .is_err()
            {
                break;
            }
            idx += 1;

            let mut req_size = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(
                dev_info,
                &iface_data,
                None,
                0,
                Some(&mut req_size),
                None,
            );
            if req_size == 0 {
                continue;
            }
            let mut detail_buf = vec![0u8; req_size as usize];
            let detail = &mut *(detail_buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W);
            detail.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(
                dev_info,
                &iface_data,
                Some(detail),
                req_size,
                None,
                None,
            )
            .is_err()
            {
                continue;
            }

            let path_ptr = detail.DevicePath.as_ptr();
            let mut len = 0usize;
            while *path_ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(path_ptr, len);
            let lower = String::from_utf16_lossy(slice).to_ascii_lowercase();
            if lower.contains("00001124")
                && lower.contains("3434")
                && lower.contains("0280")
                && lower.contains("col01")
            {
                let mut wide = slice.to_vec();
                wide.push(0);
                found = Some(wide);
                break;
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(dev_info);
        found
    }
}

/// Sends a 16-bit NK-BT-LINK command frame over Bluetooth asynchronously on a background thread
/// so the UI thread never blocks. Uses CLK=ScrollLock(0x0001) and DATA=Kana(0x0008) directly on
/// the K8 Pro BT PDO without affecting Windows global key states.
/// `base_flags` must be captured on the UI thread via `current_lock_led_flags()`.
pub fn send_bt_command_async(cmd: u8, param: u8, base_flags: u16) {
    if BT_TX_BUSY
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    std::thread::spawn(move || {
        let _guard = BusyResetGuard;
        let Some(wide_path) = find_bt_k8_keyboard_path() else {
            return;
        };

        let c = (cmd & 0x0F) as u16;
        let p = (param & 0x0F) as u16;
        let magic = 0x000Au16;
        let crc = (magic ^ c ^ p) & 0x000F;
        let frame = (magic << 12) | (c << 8) | (p << 4) | crc;

        unsafe {
            let Ok(handle) = CreateFileW(
                windows::core::PCWSTR(wide_path.as_ptr()),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                Default::default(),
                None,
            ) else {
                return;
            };

            let delay = Duration::from_millis(25);
            let mut returned = 0u32;

            let idle = KeyboardIndicatorParameters {
                unit_id: 0,
                led_flags: base_flags,
            };
            let _ = DeviceIoControl(
                handle,
                IOCTL_KEYBOARD_SET_INDICATORS,
                Some(&idle as *const _ as *const _),
                std::mem::size_of::<KeyboardIndicatorParameters>() as u32,
                None,
                0,
                Some(&mut returned),
                None,
            );
            std::thread::sleep(delay);

            let mut clk = false;
            for bit in (0..16).rev() {
                clk = !clk;
                let data = ((frame >> bit) & 1) != 0;
                let mut flags = base_flags;
                if clk {
                    flags |= 0x0001; // ScrollLock = CLK
                }
                if data {
                    flags |= 0x0008; // Kana = DATA
                }
                let pkt = KeyboardIndicatorParameters {
                    unit_id: 0,
                    led_flags: flags,
                };
                let _ = DeviceIoControl(
                    handle,
                    IOCTL_KEYBOARD_SET_INDICATORS,
                    Some(&pkt as *const _ as *const _),
                    std::mem::size_of::<KeyboardIndicatorParameters>() as u32,
                    None,
                    0,
                    Some(&mut returned),
                    None,
                );
                std::thread::sleep(delay);
            }

            let _ = DeviceIoControl(
                handle,
                IOCTL_KEYBOARD_SET_INDICATORS,
                Some(&idle as *const _ as *const _),
                std::mem::size_of::<KeyboardIndicatorParameters>() as u32,
                None,
                0,
                Some(&mut returned),
                None,
            );
            let _ = CloseHandle(handle);
        }
    });
}

struct BusyResetGuard;
impl Drop for BusyResetGuard {
    fn drop(&mut self) {
        BT_TX_BUSY.store(false, Ordering::SeqCst);
    }
}

struct UsbBusyResetGuard;
impl Drop for UsbBusyResetGuard {
    fn drop(&mut self) {
        USB_RX_BUSY.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Copy)]
pub struct UsbBatteryReading {
    pub percent: u8,
    pub voltage_mv: u16,
    pub charging: bool,
}

/// Runs `query_usb_battery()` off the UI thread so `WM_DEVICECHANGE` bursts and Refresh clicks
/// never stall the tray UI. Posts `WM_APP_USB_READING` back to `owner_hwnd` on success, or
/// optionally falls back to an async Bluetooth `PING` frame.
pub fn query_usb_battery_async(owner_hwnd: HWND, fallback_bt_ping: bool, base_flags: u16) {
    if USB_RX_BUSY
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    let hwnd_raw = owner_hwnd.0 as usize;
    std::thread::spawn(move || {
        let _guard = UsbBusyResetGuard;
        if let Some(reading) = query_usb_battery() {
            let wparam = (reading.percent as usize) | ((reading.charging as usize) << 8);
            let lparam = reading.voltage_mv as isize;
            unsafe {
                let _ = PostMessageW(
                    HWND(hwnd_raw as *mut std::ffi::c_void),
                    WM_APP_USB_READING,
                    WPARAM(wparam),
                    LPARAM(lparam),
                );
            }
        } else if fallback_bt_ping {
            send_bt_command_async(NK_CMD_PING_STATUS, 0, base_flags);
        }
    });
}

/// On-demand USB Raw HID query (0xAC) with hard 500 ms overlapped timeout so it never hangs
/// even if the keyboard is flashed with stock firmware.
pub fn query_usb_battery() -> Option<UsbBatteryReading> {
    unsafe {
        let hid_guid = HidD_GetHidGuid();
        let dev_info = SetupDiGetClassDevsW(
            Some(&hid_guid),
            None,
            None,
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
        .ok()?;

        let mut result = None;
        let mut idx = 0u32;
        loop {
            let mut iface_data = SP_DEVICE_INTERFACE_DATA {
                cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInterfaces(dev_info, None, &hid_guid, idx, &mut iface_data).is_err()
            {
                break;
            }
            idx += 1;

            let mut req_size = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(
                dev_info,
                &iface_data,
                None,
                0,
                Some(&mut req_size),
                None,
            );
            if req_size == 0 {
                continue;
            }

            let mut detail_buf = vec![0u8; req_size as usize];
            let detail = &mut *(detail_buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W);
            detail.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;

            if SetupDiGetDeviceInterfaceDetailW(
                dev_info,
                &iface_data,
                Some(detail),
                req_size,
                None,
                None,
            )
            .is_err()
            {
                continue;
            }

            let path_ptr = detail.DevicePath.as_ptr();
            let mut len = 0usize;
            while *path_ptr.add(len) != 0 {
                len += 1;
            }
            let path_str = String::from_utf16_lossy(std::slice::from_raw_parts(path_ptr, len))
                .to_ascii_lowercase();
            if !path_str.contains("vid_3434") || !path_str.contains("pid_0280") {
                continue;
            }

            let handle = match CreateFileW(
                windows::core::PCWSTR(path_ptr),
                0xC000_0000,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                None,
            ) {
                Ok(h) => h,
                Err(_) => continue,
            };

            let mut attrs = HIDD_ATTRIBUTES {
                Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32,
                ..Default::default()
            };
            let mut is_raw_hid = false;
            if HidD_GetAttributes(handle, &mut attrs).as_bool()
                && attrs.VendorID as u32 == KEYCHRON_VID
                && attrs.ProductID as u32 == K8_PRO_ANSI_RGB_PID
            {
                let mut pp =
                    windows::Win32::Devices::HumanInterfaceDevice::PHIDP_PREPARSED_DATA::default();
                if HidD_GetPreparsedData(handle, &mut pp).as_bool() {
                    let mut caps = HIDP_CAPS::default();
                    if HidP_GetCaps(pp, &mut caps).is_ok()
                        && caps.UsagePage == 0xFF60
                        && caps.Usage == 0x0061
                        && caps.OutputReportByteLength >= 33
                        && caps.InputReportByteLength >= 33
                    {
                        is_raw_hid = true;
                    }
                    let _ = HidD_FreePreparsedData(pp);
                }
            }

            if is_raw_hid {
                if let Ok(evt) = CreateEventW(None, true, false, None) {
                    let mut ov_w = OVERLAPPED {
                        hEvent: evt,
                        ..Default::default()
                    };
                    let mut out_buf = [0u8; 33];
                    out_buf[1] = RAW_HID_CMD_BATTERY;
                    let mut written = 0u32;
                    let w_ok = WriteFile(handle, Some(&out_buf), Some(&mut written), Some(&mut ov_w))
                        .is_ok()
                        || (GetLastError() == ERROR_IO_PENDING
                            && WaitForSingleObject(evt, 500) == WAIT_OBJECT_0
                            && GetOverlappedResult(handle, &ov_w, &mut written, false).is_ok());

                    if w_ok {
                        let mut ov_r = OVERLAPPED {
                            hEvent: evt,
                            ..Default::default()
                        };
                        let mut in_buf = [0u8; 33];
                        let mut read = 0u32;
                        let r_ok = ReadFile(handle, Some(&mut in_buf), Some(&mut read), Some(&mut ov_r))
                            .is_ok()
                            || (GetLastError() == ERROR_IO_PENDING
                                && WaitForSingleObject(evt, 500) == WAIT_OBJECT_0
                                && GetOverlappedResult(handle, &ov_r, &mut read, false).is_ok());

                        if !r_ok {
                            let _ = CancelIo(handle);
                            let mut ignored = 0u32;
                            let _ = GetOverlappedResult(handle, &ov_r, &mut ignored, true);
                        } else if read >= 7 && in_buf[1] == RAW_HID_CMD_BATTERY && in_buf[2] <= 100 {
                            let pct = in_buf[2];
                            let mv = u16::from_le_bytes([in_buf[3], in_buf[4]]);
                            let charging = in_buf[5] != 0;
                            result = Some(UsbBatteryReading {
                                percent: pct,
                                voltage_mv: mv,
                                charging,
                            });
                        }
                    } else {
                        let _ = CancelIo(handle);
                        let mut ignored = 0u32;
                        let _ = GetOverlappedResult(handle, &ov_w, &mut ignored, true);
                    }
                    let _ = CloseHandle(evt);
                }
            }

            let _ = CloseHandle(handle);
            if result.is_some() {
                break;
            }
        }

        let _ = SetupDiDestroyDeviceInfoList(dev_info);
        result
    }
}
