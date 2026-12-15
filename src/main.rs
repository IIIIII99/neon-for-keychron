#![windows_subsystem = "windows"]

mod config;
mod hid;
mod icon;
mod notify;
mod popup;

use config::{
    is_autostart_enabled, load_cached_state, load_settings, save_cached_state, set_autostart,
    settings_path, CachedState, Settings,
};
use hid::{
    current_lock_led_flags, handle_raw_input, query_usb_battery_async, register_consumer_raw_input,
    send_bt_command_async, HidEvent, Transport, NK_CMD_RGB_BRIGHTNESS, NK_CMD_RGB_MODE_NEXT,
    NK_CMD_RGB_TOGGLE, WM_APP_USB_READING,
};
use icon::create_battery_tray_icon;
use popup::{
    create_popup_window, toggle_popup_near_tray, update_popup_snapshot, PopupSnapshot,
    ACTION_PING_SYNC, ACTION_RGB_BRIGHT, ACTION_RGB_DIM, ACTION_RGB_NEXT_MODE, ACTION_RGB_TOGGLE,
    WM_APP_POPUP_ACTION,
};
use std::cell::RefCell;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO,
    NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DispatchMessageW, GetCursorPos, GetMessageW, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SetForegroundWindow, TrackPopupMenu, TranslateMessage, HICON,
    MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, SW_SHOWNORMAL, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, WM_APP, WM_COMMAND, WM_DESTROY, WM_DEVICECHANGE, WM_INPUT, WM_LBUTTONUP,
    WM_NULL, WM_RBUTTONUP, WNDCLASSW,
};

const WM_APP_TRAY: u32 = WM_APP + 1;
const TRAY_UID: u32 = 1;

const IDM_REFRESH: usize = 1001;
const IDM_RELOAD_SETTINGS: usize = 1002;
const IDM_AUTOSTART: usize = 1003;
const IDM_OPEN_SETTINGS: usize = 1004;
const IDM_EXIT: usize = 1005;

struct AppState {
    owner_hwnd: HWND,
    popup_hwnd: HWND,
    tray_icon: Option<HICON>,
    taskbar_created_msg: u32,
    settings: Settings,
    percent: Option<u8>,
    voltage_mv: Option<u16>,
    charging: bool,
    transport: Transport,
    last_update: String,
    rgb_enabled: Option<bool>,
    rgb_brightness: Option<u8>,
    rgb_mode: Option<u8>,
    low_notified: bool,
    crit_notified: bool,
    last_charging_known: Option<bool>,
    last_devchange_ms: u64,
}

struct TraySyncPayload {
    owner_hwnd: HWND,
    popup_hwnd: HWND,
    hicon: HICON,
    tooltip: String,
    snapshot: PopupSnapshot,
    add: bool,
}

struct BalloonPayload {
    owner_hwnd: HWND,
    title: String,
    body: String,
    warning: bool,
}

struct BusPayload {
    settings: Settings,
    percent: u8,
    voltage_mv: Option<u16>,
    charging: bool,
    transport: &'static str,
}

struct UpdateSideEffects {
    tray: TraySyncPayload,
    bus: Option<BusPayload>,
    balloons: Vec<BalloonPayload>,
}

thread_local! {
    static STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

fn now_hhmm() -> String {
    unsafe {
        let st = windows::Win32::System::SystemInformation::GetLocalTime();
        format!("{:02}:{:02}", st.wHour, st.wMinute)
    }
}

fn fill_wide_buf(dst: &mut [u16], text: &str) {
    dst.fill(0);
    for (i, ch) in text.encode_utf16().take(dst.len().saturating_sub(1)).enumerate() {
        dst[i] = ch;
    }
}

fn make_tooltip(st: &AppState) -> String {
    match st.percent {
        Some(p) => {
            let mut s = format!("Neon for Keychron · {}%", p);
            if st.charging {
                s.push_str(" (Charging)");
            }
            if let Some(mv) = st.voltage_mv {
                s.push_str(&format!(" · {:.2}V", mv as f32 / 1000.0));
            }
            s.push_str(&format!(" · {}", st.transport.label()));
            s
        }
        None => "Neon for Keychron · waiting for reading".to_string(),
    }
}

fn persist_state(st: &AppState) {
    save_cached_state(&CachedState {
        percent: st.percent,
        voltage_mv: st.voltage_mv,
        charging: st.charging,
        transport: st.transport.bus_str().to_string(),
        last_update: st.last_update.clone(),
        rgb_enabled: st.rgb_enabled,
        rgb_brightness: st.rgb_brightness,
        rgb_mode: st.rgb_mode,
    });
}

/// Prepares the tray icon & popup payload while `STATE` is borrowed; caller MUST drop the
/// `RefCell` borrow before invoking `commit_tray_sync` to avoid Win32 re-entrancy panics.
fn prepare_tray_sync(st: &mut AppState, add: bool) -> TraySyncPayload {
    let new_icon = create_battery_tray_icon(st.percent, st.charging);
    if let Some(old) = st.tray_icon.take() {
        unsafe {
            let _ = DestroyIcon(old);
        }
    }
    st.tray_icon = new_icon;

    TraySyncPayload {
        owner_hwnd: st.owner_hwnd,
        popup_hwnd: st.popup_hwnd,
        hicon: st.tray_icon.unwrap_or_default(),
        tooltip: make_tooltip(st),
        snapshot: PopupSnapshot {
            percent: st.percent,
            voltage_mv: st.voltage_mv,
            charging: st.charging,
            transport: st.transport,
            last_update: st.last_update.clone(),
            rgb_enabled: st.rgb_enabled,
            rgb_brightness: st.rgb_brightness,
            rgb_mode: st.rgb_mode,
        },
        add,
    }
}

fn commit_tray_sync(payload: TraySyncPayload) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: payload.owner_hwnd,
        uID: TRAY_UID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        hIcon: payload.hicon,
        ..Default::default()
    };
    fill_wide_buf(&mut nid.szTip, &payload.tooltip);

    unsafe {
        let _ = Shell_NotifyIconW(if payload.add { NIM_ADD } else { NIM_MODIFY }, &nid);
    }
    update_popup_snapshot(payload.popup_hwnd, payload.snapshot);
}

fn prepare_bus_payload(st: &AppState) -> Option<BusPayload> {
    st.percent.map(|pct| BusPayload {
        settings: st.settings.clone(),
        percent: pct,
        voltage_mv: st.voltage_mv,
        charging: st.charging,
        transport: st.transport.bus_str(),
    })
}

fn commit_bus_payload(bus: Option<BusPayload>) {
    if let Some(b) = bus {
        notify::emit_neon_bus_battery(
            &b.settings,
            b.percent,
            b.voltage_mv,
            b.charging,
            b.transport,
        );
    }
}

fn send_balloon(b: &BalloonPayload) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: b.owner_hwnd,
        uID: TRAY_UID,
        uFlags: NIF_INFO,
        dwInfoFlags: if b.warning { NIIF_WARNING } else { NIIF_INFO },
        ..Default::default()
    };
    fill_wide_buf(&mut nid.szInfoTitle, &b.title);
    fill_wide_buf(&mut nid.szInfo, &b.body);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

fn commit_side_effects(fx: UpdateSideEffects) {
    commit_tray_sync(fx.tray);
    commit_bus_payload(fx.bus);
    for b in &fx.balloons {
        send_balloon(b);
    }
}

fn apply_battery_update(
    st: &mut AppState,
    percent: u8,
    voltage_mv: Option<u16>,
    charging: bool,
    transport: Transport,
) -> UpdateSideEffects {
    st.percent = Some(percent);
    if voltage_mv.is_some() {
        st.voltage_mv = voltage_mv;
    }
    st.charging = charging;
    st.transport = transport;
    st.last_update = now_hhmm();

    let tray = prepare_tray_sync(st, false);
    persist_state(st);
    let bus = prepare_bus_payload(st);
    let mut balloons = Vec::new();

    if st.settings.notify_charging_change {
        if let Some(prev_ch) = st.last_charging_known {
            if prev_ch != charging {
                let body = if charging {
                    format!("K8 Pro charging ({}%)", percent)
                } else {
                    format!("K8 Pro unplugged ({}%)", percent)
                };
                balloons.push(BalloonPayload {
                    owner_hwnd: st.owner_hwnd,
                    title: "Neon for Keychron".to_string(),
                    body,
                    warning: false,
                });
            }
        }
    }
    st.last_charging_known = Some(charging);

    if st.settings.notify_low_battery && !charging {
        if percent <= st.settings.critical_battery_threshold && !st.crit_notified {
            st.crit_notified = true;
            st.low_notified = true;
            balloons.push(BalloonPayload {
                owner_hwnd: st.owner_hwnd,
                title: "Neon for Keychron — Critical Battery".to_string(),
                body: format!("Keychron K8 Pro is at {}%. Connect USB-C.", percent),
                warning: true,
            });
        } else if percent <= st.settings.low_battery_threshold && !st.low_notified {
            st.low_notified = true;
            balloons.push(BalloonPayload {
                owner_hwnd: st.owner_hwnd,
                title: "Neon for Keychron — Low Battery".to_string(),
                body: format!("Keychron K8 Pro battery is at {}%.", percent),
                warning: true,
            });
        }
    }
    if percent > st.settings.low_battery_threshold + 5 || charging {
        st.low_notified = false;
        st.crit_notified = false;
    }

    UpdateSideEffects {
        tray,
        bus,
        balloons,
    }
}

fn trigger_refresh_async(owner_hwnd: HWND) {
    let bus = STATE.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|g| g.as_ref().and_then(prepare_bus_payload))
    });
    commit_bus_payload(bus);
    query_usb_battery_async(owner_hwnd, true, current_lock_led_flags());
}

fn show_context_menu(hwnd: HWND) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let autostart = is_autostart_enabled();
        let _ = AppendMenuW(menu, MF_STRING, IDM_REFRESH, w!("Refresh (BT / USB)"));
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            IDM_RELOAD_SETTINGS,
            w!("Reload settings"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | if autostart { MF_CHECKED } else { MF_UNCHECKED },
            IDM_AUTOSTART,
            w!("Start with Windows"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            IDM_OPEN_SETTINGS,
            w!("Settings (settings.json)"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, IDM_EXIT, w!("Exit"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
}

unsafe extern "system" fn owner_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let is_taskbar_created = STATE.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|g| g.as_ref().map(|s| s.taskbar_created_msg != 0 && msg == s.taskbar_created_msg))
            .unwrap_or(false)
    });
    if is_taskbar_created {
        let payload = STATE.with(|cell| {
            cell.try_borrow_mut()
                .ok()
                .and_then(|mut g| g.as_mut().map(|st| prepare_tray_sync(st, true)))
        });
        if let Some(p) = payload {
            commit_tray_sync(p);
        }
        return LRESULT(0);
    }

    match msg {
        WM_INPUT => {
            if let Some(ev) = handle_raw_input(lparam.0) {
                let fx = STATE.with(|cell| {
                    let Ok(mut guard) = cell.try_borrow_mut() else {
                        return None;
                    };
                    let st = guard.as_mut()?;
                    match ev {
                        HidEvent::Battery {
                            percent,
                            charging,
                            transport,
                        } => Some(apply_battery_update(st, percent, None, charging, transport)),
                        HidEvent::Voltage {
                            voltage_mv,
                            transport,
                        } => {
                            st.voltage_mv = Some(voltage_mv);
                            st.transport = transport;
                            st.last_update = now_hhmm();
                            let tray = prepare_tray_sync(st, false);
                            persist_state(st);
                            let bus = prepare_bus_payload(st);
                            Some(UpdateSideEffects {
                                tray,
                                bus,
                                balloons: Vec::new(),
                            })
                        }
                        HidEvent::RgbState {
                            enabled,
                            brightness_pct,
                            transport,
                        } => {
                            st.rgb_enabled = Some(enabled);
                            st.rgb_brightness = Some(brightness_pct);
                            st.transport = transport;
                            let tray = prepare_tray_sync(st, false);
                            persist_state(st);
                            Some(UpdateSideEffects {
                                tray,
                                bus: None,
                                balloons: Vec::new(),
                            })
                        }
                        HidEvent::RgbMode { mode, transport } => {
                            st.rgb_mode = Some(mode);
                            st.transport = transport;
                            let tray = prepare_tray_sync(st, false);
                            persist_state(st);
                            Some(UpdateSideEffects {
                                tray,
                                bus: None,
                                balloons: Vec::new(),
                            })
                        }
                        HidEvent::RgbHue { transport, .. } => {
                            st.transport = transport;
                            None
                        }
                    }
                });
                if let Some(side_fx) = fx {
                    commit_side_effects(side_fx);
                }
            }
            LRESULT(0)
        }
        WM_APP_USB_READING => {
            let percent = (wparam.0 & 0xFF) as u8;
            let charging = ((wparam.0 >> 8) & 1) != 0;
            let voltage_mv = lparam.0 as u16;
            let fx = STATE.with(|cell| {
                let Ok(mut guard) = cell.try_borrow_mut() else {
                    return None;
                };
                let st = guard.as_mut()?;
                Some(apply_battery_update(
                    st,
                    percent,
                    Some(voltage_mv),
                    charging,
                    Transport::Usb,
                ))
            });
            if let Some(side_fx) = fx {
                commit_side_effects(side_fx);
            }
            LRESULT(0)
        }
        WM_DEVICECHANGE => {
            let should_query = STATE.with(|cell| {
                let Ok(mut guard) = cell.try_borrow_mut() else {
                    return false;
                };
                let Some(st) = guard.as_mut() else {
                    return false;
                };
                let now = GetTickCount64();
                if now.saturating_sub(st.last_devchange_ms) < 500 {
                    return false;
                }
                st.last_devchange_ms = now;
                true
            });
            if should_query {
                query_usb_battery_async(hwnd, false, 0);
            }
            LRESULT(0)
        }
        WM_APP_POPUP_ACTION => {
            let act = wparam.0;
            let base_flags = current_lock_led_flags();
            let cur_brightness = STATE.with(|cell| {
                cell.try_borrow()
                    .ok()
                    .and_then(|g| g.as_ref().and_then(|st| st.rgb_brightness))
            });
            match act {
                ACTION_RGB_TOGGLE => send_bt_command_async(NK_CMD_RGB_TOGGLE, 0, base_flags),
                ACTION_RGB_DIM => {
                    let cur = cur_brightness.unwrap_or(100);
                    let step = ((cur as u16 * 15) / 100).saturating_sub(2) as u8;
                    send_bt_command_async(NK_CMD_RGB_BRIGHTNESS, step, base_flags);
                }
                ACTION_RGB_BRIGHT => {
                    let cur = cur_brightness.unwrap_or(50);
                    let step = (((cur as u16 * 15) / 100) + 2).min(15) as u8;
                    send_bt_command_async(NK_CMD_RGB_BRIGHTNESS, step, base_flags);
                }
                ACTION_RGB_NEXT_MODE => send_bt_command_async(NK_CMD_RGB_MODE_NEXT, 0, base_flags),
                ACTION_PING_SYNC => trigger_refresh_async(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_TRAY => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            match ev {
                WM_LBUTTONUP => {
                    let popup_hwnd = STATE.with(|cell| {
                        cell.try_borrow()
                            .ok()
                            .and_then(|g| g.as_ref().map(|st| st.popup_hwnd))
                    });
                    if let Some(ph) = popup_hwnd {
                        toggle_popup_near_tray(ph);
                    }
                }
                WM_RBUTTONUP => {
                    show_context_menu(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            match cmd {
                IDM_REFRESH => {
                    trigger_refresh_async(hwnd);
                }
                IDM_RELOAD_SETTINGS => {
                    let bus = STATE.with(|cell| {
                        let Ok(mut guard) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let st = guard.as_mut()?;
                        st.settings = load_settings();
                        prepare_bus_payload(st)
                    });
                    commit_bus_payload(bus);
                }
                IDM_AUTOSTART => {
                    let cur = is_autostart_enabled();
                    let _ = set_autostart(!cur);
                }
                IDM_OPEN_SETTINGS => {
                    let p = settings_path();
                    let wide: Vec<u16> = p
                        .to_string_lossy()
                        .encode_utf16()
                        .chain(std::iter::once(0))
                        .collect();
                    let _ = ShellExecuteW(
                        hwnd,
                        w!("open"),
                        PCWSTR(wide.as_ptr()),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        SW_SHOWNORMAL,
                    );
                }
                IDM_EXIT => {
                    PostQuitMessage(0);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let cleanup = STATE.with(|cell| {
                cell.try_borrow_mut()
                    .ok()
                    .and_then(|mut g| g.take())
                    .map(|mut st| (st.owner_hwnd, st.tray_icon.take()))
            });
            if let Some((oh, icon)) = cleanup {
                let nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: oh,
                    uID: TRAY_UID,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                if let Some(h) = icon {
                    let _ = DestroyIcon(h);
                }
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() {
    unsafe {
        let _mutex = CreateMutexW(None, true, w!("Local\\neon-for-keychron"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }

        let hinst = match GetModuleHandleW(None) {
            Ok(h) => h,
            Err(_) => return,
        };

        let class_name = w!("NeonForKeychronOwner");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(owner_wndproc),
            hInstance: hinst.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let Ok(owner_hwnd) = CreateWindowExW(
            Default::default(),
            class_name,
            w!("Neon for Keychron"),
            Default::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            None,
        ) else {
            return;
        };

        let Some(popup_hwnd) = create_popup_window(owner_hwnd) else {
            return;
        };

        let _ = register_consumer_raw_input(owner_hwnd);
        let taskbar_created_msg = RegisterWindowMessageW(w!("TaskbarCreated"));
        let settings = load_settings();
        let cached = load_cached_state().unwrap_or_default();

        let init_payload = STATE.with(|cell| {
            let mut st = AppState {
                owner_hwnd,
                popup_hwnd,
                tray_icon: None,
                taskbar_created_msg,
                settings,
                percent: cached.percent,
                voltage_mv: cached.voltage_mv,
                charging: cached.charging,
                transport: Transport::from_str(&cached.transport),
                last_update: if cached.last_update.is_empty() {
                    "waiting...".to_string()
                } else {
                    cached.last_update
                },
                rgb_enabled: cached.rgb_enabled,
                rgb_brightness: cached.rgb_brightness,
                rgb_mode: cached.rgb_mode,
                low_notified: false,
                crit_notified: false,
                last_charging_known: None,
                last_devchange_ms: 0,
            };
            let payload = prepare_tray_sync(&mut st, true);
            *cell.borrow_mut() = Some(st);
            payload
        });
        commit_tray_sync(init_payload);
        trigger_refresh_async(owner_hwnd);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
