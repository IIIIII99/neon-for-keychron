use crate::hid::Transport;
use std::cell::{Cell, RefCell};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint,
    FillRect, InvalidateRect, RoundRect, SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY,
    DEFAULT_CHARSET, DEFAULT_PITCH, DT_CENTER, DT_LEFT, DT_RIGHT, DT_SINGLELINE, DT_VCENTER,
    FW_BOLD, FW_MEDIUM, FW_NORMAL, FW_SEMIBOLD, HFONT, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, LoadCursorW, PostMessageW, RegisterClassW,
    SetForegroundWindow, SetWindowPos, ShowWindow, SystemParametersInfoW, CS_HREDRAW, CS_VREDRAW,
    HWND_TOPMOST, IDC_ARROW, SPI_GETWORKAREA, SWP_SHOWWINDOW, SW_HIDE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_LBUTTONUP, WM_PAINT,
    WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub const WM_APP_POPUP_ACTION: u32 = WM_APP + 2;
pub const ACTION_RGB_TOGGLE: usize = 1;
pub const ACTION_RGB_DIM: usize = 2;
pub const ACTION_RGB_BRIGHT: usize = 3;
pub const ACTION_RGB_NEXT_MODE: usize = 4;
pub const ACTION_PING_SYNC: usize = 5;

#[derive(Debug, Clone)]
pub struct PopupSnapshot {
    pub percent: Option<u8>,
    pub voltage_mv: Option<u16>,
    pub charging: bool,
    pub transport: Transport,
    pub last_update: String,
    pub rgb_enabled: Option<bool>,
    pub rgb_brightness: Option<u8>,
    pub rgb_mode: Option<u8>,
}

impl Default for PopupSnapshot {
    fn default() -> Self {
        Self {
            percent: None,
            voltage_mv: None,
            charging: false,
            transport: Transport::Unknown,
            last_update: "waiting...".to_string(),
            rgb_enabled: None,
            rgb_brightness: None,
            rgb_mode: None,
        }
    }
}

thread_local! {
    static SNAPSHOT: RefCell<PopupSnapshot> = RefCell::new(PopupSnapshot::default());
    static OWNER_HWND: RefCell<HWND> = RefCell::new(HWND::default());
    static LAST_DEACTIVATE_MS: Cell<u64> = const { Cell::new(0) };
}

const POPUP_W: i32 = 284;
const POPUP_H: i32 = 210;

// Hit rects for wireless RGB / Sync control bar (y = 120..148)
const BTN_RGB_TOG: RECT = RECT { left: 18, top: 122, right: 92, bottom: 148 };
const BTN_RGB_DIM: RECT = RECT { left: 98, top: 122, right: 124, bottom: 148 };
const BTN_RGB_BRI: RECT = RECT { left: 158, top: 122, right: 184, bottom: 148 };
const BTN_RGB_MOD: RECT = RECT { left: 190, top: 122, right: 234, bottom: 148 };
const BTN_SYNC: RECT = RECT { left: 240, top: 122, right: 266, bottom: 148 };

fn pt_in(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

fn make_font(name: PCWSTR, height: i32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            0,
            CLEARTYPE_QUALITY.0 as u32,
            DEFAULT_PITCH.0 as u32,
            name,
        )
    }
}

fn draw_text(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    text: &str,
    rect: &mut RECT,
    font: HFONT,
    color: COLORREF,
    flags: windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT,
) {
    unsafe {
        let old = SelectObject(hdc, font);
        SetTextColor(hdc, color);
        SetBkMode(hdc, TRANSPARENT);
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        DrawTextW(hdc, &mut wide, rect, flags);
        SelectObject(hdc, old);
    }
}

fn draw_chip_button(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    label: &str,
    font: HFONT,
    text_col: COLORREF,
    active_border: Option<COLORREF>,
) {
    unsafe {
        let fill = CreateSolidBrush(rgb(0x18, 0x18, 0x1c));
        let pen = CreatePen(PS_SOLID, 1, active_border.unwrap_or_else(|| rgb(0x2a, 0x2a, 0x32)));
        let ob = SelectObject(hdc, fill);
        let op = SelectObject(hdc, pen);
        let _ = RoundRect(hdc, rect.left, rect.top, rect.right, rect.bottom, 6, 6);
        SelectObject(hdc, ob);
        SelectObject(hdc, op);
        let _ = DeleteObject(fill);
        let _ = DeleteObject(pen);

        let mut r = rect;
        draw_text(
            hdc,
            label,
            &mut r,
            font,
            text_col,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
    }
}

unsafe extern "system" fn popup_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                LAST_DEACTIVATE_MS.with(|t| t.set(GetTickCount64()));
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let action = if pt_in(&BTN_RGB_TOG, x, y) {
                Some(ACTION_RGB_TOGGLE)
            } else if pt_in(&BTN_RGB_DIM, x, y) {
                Some(ACTION_RGB_DIM)
            } else if pt_in(&BTN_RGB_BRI, x, y) {
                Some(ACTION_RGB_BRIGHT)
            } else if pt_in(&BTN_RGB_MOD, x, y) {
                Some(ACTION_RGB_NEXT_MODE)
            } else if pt_in(&BTN_SYNC, x, y) {
                Some(ACTION_PING_SYNC)
            } else {
                None
            };
            if let Some(act) = action {
                OWNER_HWND.with(|o| {
                    let owner = *o.borrow();
                    if !owner.0.is_null() {
                        let _ = PostMessageW(owner, WM_APP_POPUP_ACTION, WPARAM(act), LPARAM(0));
                    }
                });
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let snap = SNAPSHOT.with(|s| s.borrow().clone());

            let bg_brush = CreateSolidBrush(rgb(0x11, 0x11, 0x14));
            let full = RECT {
                left: 0,
                top: 0,
                right: POPUP_W,
                bottom: POPUP_H,
            };
            FillRect(hdc, &full, bg_brush);
            let _ = DeleteObject(bg_brush);

            let f_title = make_font(w!("Segoe UI Variable Display"), 13, FW_SEMIBOLD.0 as i32);
            let f_big = make_font(w!("Segoe UI Variable Display"), 36, FW_BOLD.0 as i32);
            let f_sub = make_font(w!("Segoe UI Variable Text"), 12, FW_MEDIUM.0 as i32);
            let f_meta = make_font(w!("Consolas"), 11, FW_NORMAL.0 as i32);
            let f_pill = make_font(w!("Consolas"), 10, FW_SEMIBOLD.0 as i32);

            // Header
            let mut r_title = RECT {
                left: 18,
                top: 14,
                right: 200,
                bottom: 34,
            };
            draw_text(
                hdc,
                "Neon for Keychron",
                &mut r_title,
                f_title,
                rgb(0xf4, 0xf4, 0xf5),
                DT_LEFT | DT_SINGLELINE | DT_VCENTER,
            );

            // Transport pill
            let pill_col = match snap.transport {
                Transport::Bluetooth => rgb(0xf4, 0xf4, 0xf5),
                Transport::Usb => rgb(0x34, 0xd3, 0x99),
                Transport::Unknown => rgb(0x71, 0x71, 0x7a),
            };
            draw_chip_button(
                hdc,
                RECT {
                    left: 212,
                    top: 14,
                    right: 266,
                    bottom: 34,
                },
                snap.transport.label(),
                f_pill,
                pill_col,
                None,
            );

            // Big percentage
            let pct_text = match snap.percent {
                Some(p) => format!("{}%", p),
                None => "--%".to_string(),
            };
            let accent_col = match snap.percent {
                None => rgb(0xa1, 0xa1, 0xaa),
                Some(_) if snap.charging => rgb(0x34, 0xd3, 0x99),
                Some(p) if p < 15 => rgb(0xf8, 0x71, 0x71),
                Some(p) if p < 25 => rgb(0xfb, 0xbf, 0x24),
                Some(_) => rgb(0xf4, 0xf4, 0xf5),
            };
            let mut r_big = RECT {
                left: 18,
                top: 44,
                right: 150,
                bottom: 88,
            };
            draw_text(
                hdc,
                &pct_text,
                &mut r_big,
                f_big,
                accent_col,
                DT_LEFT | DT_SINGLELINE | DT_VCENTER,
            );

            // Status label
            let status_text = match snap.percent {
                None => "No data",
                Some(_) if snap.charging => "Charging",
                Some(p) if p < 15 => "Critical battery",
                Some(p) if p < 25 => "Low battery",
                Some(_) => "On battery",
            };
            let mut r_stat = RECT {
                left: 130,
                top: 56,
                right: 266,
                bottom: 78,
            };
            draw_text(
                hdc,
                status_text,
                &mut r_stat,
                f_sub,
                rgb(0xa1, 0xa1, 0xaa),
                DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
            );

            // Battery progress bar
            let bar_x = 18;
            let bar_y = 98;
            let bar_w = 248;
            let bar_h = 6;
            let track_b = CreateSolidBrush(rgb(0x22, 0x22, 0x28));
            let track_p = CreatePen(PS_SOLID, 1, rgb(0x22, 0x22, 0x28));
            let ob = SelectObject(hdc, track_b);
            let op = SelectObject(hdc, track_p);
            let _ = RoundRect(hdc, bar_x, bar_y, bar_x + bar_w, bar_y + bar_h, 4, 4);
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            let _ = DeleteObject(track_b);
            let _ = DeleteObject(track_p);

            if let Some(p) = snap.percent {
                let fill_w = ((bar_w as u32 * p.min(100) as u32) / 100).max(4) as i32;
                let fill_b = CreateSolidBrush(accent_col);
                let fill_p = CreatePen(PS_SOLID, 1, accent_col);
                let ob2 = SelectObject(hdc, fill_b);
                let op2 = SelectObject(hdc, fill_p);
                let _ = RoundRect(hdc, bar_x, bar_y, bar_x + fill_w, bar_y + bar_h, 4, 4);
                SelectObject(hdc, ob2);
                SelectObject(hdc, op2);
                let _ = DeleteObject(fill_b);
                let _ = DeleteObject(fill_p);
            }

            // Wireless RGB & Sync controls row
            let (rgb_label, rgb_col, rgb_border) = match snap.rgb_enabled {
                Some(true) => ("RGB ON", rgb(0x34, 0xd3, 0x99), Some(rgb(0x20, 0x5c, 0x45))),
                Some(false) => ("RGB OFF", rgb(0xa1, 0xa1, 0xaa), None),
                None => ("RGB", rgb(0xd4, 0xd4, 0xd8), None),
            };
            draw_chip_button(hdc, BTN_RGB_TOG, rgb_label, f_pill, rgb_col, rgb_border);
            draw_chip_button(hdc, BTN_RGB_DIM, "-", f_sub, rgb(0xd4, 0xd4, 0xd8), None);

            let bri_txt = match snap.rgb_brightness {
                Some(b) => format!("{}%", b),
                None => "--".to_string(),
            };
            let mut r_bri = RECT {
                left: 124,
                top: 122,
                right: 158,
                bottom: 148,
            };
            draw_text(
                hdc,
                &bri_txt,
                &mut r_bri,
                f_pill,
                rgb(0xa1, 0xa1, 0xaa),
                DT_CENTER | DT_SINGLELINE | DT_VCENTER,
            );

            draw_chip_button(hdc, BTN_RGB_BRI, "+", f_sub, rgb(0xd4, 0xd4, 0xd8), None);
            let mode_txt = match snap.rgb_mode {
                Some(m) => format!("M{}", m),
                None => "Mode".to_string(),
            };
            draw_chip_button(hdc, BTN_RGB_MOD, &mode_txt, f_pill, rgb(0xd4, 0xd4, 0xd8), None);
            draw_chip_button(hdc, BTN_SYNC, "↻", f_sub, rgb(0xf4, 0xf4, 0xf5), None);

            // Divider line
            let div_b = CreateSolidBrush(rgb(0x20, 0x20, 0x26));
            let r_div = RECT {
                left: 18,
                top: 164,
                right: 266,
                bottom: 165,
            };
            FillRect(hdc, &r_div, div_b);
            let _ = DeleteObject(div_b);

            // Footer metadata
            let volt_str = match snap.voltage_mv {
                Some(mv) => format!("{:.2} V ({} mV)", mv as f32 / 1000.0, mv),
                None => "K8 Pro ANSI RGB".to_string(),
            };
            let mut r_volt = RECT {
                left: 18,
                top: 174,
                right: 176,
                bottom: 194,
            };
            draw_text(
                hdc,
                &volt_str,
                &mut r_volt,
                f_meta,
                rgb(0x71, 0x71, 0x7a),
                DT_LEFT | DT_SINGLELINE | DT_VCENTER,
            );

            let mut r_time = RECT {
                left: 170,
                top: 174,
                right: 266,
                bottom: 194,
            };
            draw_text(
                hdc,
                &snap.last_update,
                &mut r_time,
                f_meta,
                rgb(0x71, 0x71, 0x7a),
                DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
            );

            let _ = DeleteObject(f_title);
            let _ = DeleteObject(f_big);
            let _ = DeleteObject(f_sub);
            let _ = DeleteObject(f_meta);
            let _ = DeleteObject(f_pill);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn create_popup_window(owner: HWND) -> Option<HWND> {
    OWNER_HWND.with(|o| *o.borrow_mut() = owner);
    unsafe {
        let hinst = GetModuleHandleW(None).ok()?;
        let class_name = w!("NeonForKeychronPopup");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(popup_wndproc),
            hInstance: hinst.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class_name,
            w!("Neon for Keychron"),
            WS_POPUP,
            0,
            0,
            POPUP_W,
            POPUP_H,
            None,
            None,
            hinst,
            None,
        )
        .ok()?;

        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const _,
            std::mem::size_of_val(&pref) as u32,
        );

        // Matte Dark 1px border (#27272a -> COLORREF 0x002A2727)
        let border_color: u32 = 0x002A_2727;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_color as *const _ as *const _,
            std::mem::size_of_val(&border_color) as u32,
        );

        Some(hwnd)
    }
}

pub fn update_popup_snapshot(hwnd: HWND, snap: PopupSnapshot) {
    SNAPSHOT.with(|s| *s.borrow_mut() = snap);
    unsafe {
        let _ = InvalidateRect(hwnd, None, true);
    }
}

pub fn toggle_popup_near_tray(hwnd: HWND) {
    unsafe {
        if windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_HIDE);
            return;
        }
        // Prevent the classic tray toggle race where clicking the tray icon first fires
        // WM_ACTIVATE(WA_INACTIVE) to hide the popup and then WM_LBUTTONUP immediately reopens it.
        let now = GetTickCount64();
        let last_hide = LAST_DEACTIVATE_MS.with(|t| t.get());
        if now.saturating_sub(last_hide) < 250 {
            return;
        }
        let mut wa = RECT::default();
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut wa as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        let x = wa.right - POPUP_W - 12;
        let y = wa.bottom - POPUP_H - 12;
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, POPUP_W, POPUP_H, SWP_SHOWWINDOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(hwnd, None, true);
    }
}
