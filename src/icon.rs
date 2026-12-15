use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

/// 5x7 crisp bitmap font for digits 0-9 and '-'
const FONT_5X7: [[u8; 7]; 11] = [
    // '0'
    [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
    // '1'
    [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
    // '2'
    [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
    // '3'
    [0b01110, 0b10001, 0b00001, 0b00110, 0b00001, 0b10001, 0b01110],
    // '4'
    [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
    // '5'
    [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
    // '6'
    [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
    // '7'
    [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
    // '8'
    [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
    // '9'
    [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
    // '-' (index 10)
    [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
];

/// Compact 3x7 font for "100" so all 3 digits fit crisply in 32x32
const FONT_3X7_ONE: [u8; 7] = [0b010, 0b110, 0b010, 0b010, 0b010, 0b010, 0b111];
const FONT_3X7_ZERO: [u8; 7] = [0b111, 0b101, 0b101, 0b101, 0b101, 0b101, 0b111];

#[inline]
fn set_px(buf: &mut [u8], x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
    if !(0..32).contains(&x) || !(0..32).contains(&y) {
        return;
    }
    let idx = ((y as usize) * 32 + (x as usize)) * 4;
    buf[idx] = b;
    buf[idx + 1] = g;
    buf[idx + 2] = r;
    buf[idx + 3] = a;
}

fn draw_glyph_5x7(buf: &mut [u8], glyph_idx: usize, ox: i32, oy: i32, scale: i32, col: (u8, u8, u8)) {
    let g = FONT_5X7[glyph_idx];
    for (row, &bits) in g.iter().enumerate() {
        for c in 0..5 {
            if (bits >> (4 - c)) & 1 != 0 {
                for dy in 0..scale {
                    for dx in 0..scale {
                        set_px(buf, ox + c * scale + dx, oy + (row as i32) * scale + dy, col.0, col.1, col.2, 255);
                    }
                }
            }
        }
    }
}

fn draw_glyph_3x7(buf: &mut [u8], g: [u8; 7], ox: i32, oy: i32, scale: i32, col: (u8, u8, u8)) {
    for (row, &bits) in g.iter().enumerate() {
        for c in 0..3 {
            if (bits >> (2 - c)) & 1 != 0 {
                for dy in 0..scale {
                    for dx in 0..scale {
                        set_px(buf, ox + c * scale + dx, oy + (row as i32) * scale + dy, col.0, col.1, col.2, 255);
                    }
                }
            }
        }
    }
}

/// Renders a 32x32 Matte Dark squircle tray icon with crisp percentage numerals (Option A).
pub fn create_battery_tray_icon(percent: Option<u8>, charging: bool) -> Option<HICON> {
    let mut bgra = vec![0u8; 32 * 32 * 4];

    // Matte Dark squircle (#18181c interior, #3a3a42 1px border, corner radius ~7px)
    let (border_col, text_col) = match percent {
        None => ((0x3a, 0x3a, 0x42), (0xa1, 0xa1, 0xaa)),
        Some(_) if charging => ((0x34, 0xd3, 0x99), (0xec, 0xfd, 0xf5)),
        Some(p) if p < 15 => ((0xef, 0x44, 0x44), (0xf8, 0x71, 0x71)),
        Some(p) if p < 25 => ((0xf5, 0x9e, 0x0b), (0xfb, 0xbf, 0x24)),
        Some(_) => ((0x3a, 0x3a, 0x42), (0xf4, 0xf4, 0xf5)),
    };

    let r_corner = 6.5f32;
    for y in 0..32 {
        for x in 0..32 {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let cx = fx.clamp(1.0 + r_corner, 31.0 - r_corner);
            let cy = fy.clamp(1.0 + r_corner, 31.0 - r_corner);
            let dist = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
            if dist <= r_corner {
                if dist >= r_corner - 1.25 {
                    set_px(&mut bgra, x, y, border_col.0, border_col.1, border_col.2, 255);
                } else {
                    set_px(&mut bgra, x, y, 0x18, 0x18, 0x1c, 255);
                }
            }
        }
    }

    // Subtle bottom emerald accent bar when charging
    if charging {
        for x in 8..24 {
            set_px(&mut bgra, x, 27, 0x34, 0xd3, 0x99, 255);
            set_px(&mut bgra, x, 28, 0x34, 0xd3, 0x99, 255);
        }
    }

    match percent {
        None => {
            // "--"
            draw_glyph_5x7(&mut bgra, 10, 5, 9, 2, text_col);
            draw_glyph_5x7(&mut bgra, 10, 17, 9, 2, text_col);
        }
        Some(100) => {
            // "100" compact 3x7 @ scale 2 -> 3*(6) + 2*2 = 22px wide, centered at x=5, y=9
            draw_glyph_3x7(&mut bgra, FONT_3X7_ONE, 5, 9, 2, text_col);
            draw_glyph_3x7(&mut bgra, FONT_3X7_ZERO, 13, 9, 2, text_col);
            draw_glyph_3x7(&mut bgra, FONT_3X7_ZERO, 21, 9, 2, text_col);
        }
        Some(p) if p >= 10 => {
            let tens = (p / 10) as usize;
            let ones = (p % 10) as usize;
            // Two 5x7 @ scale 2 = 10px each + 2px gap = 22px, centered at x=5, y=9
            draw_glyph_5x7(&mut bgra, tens, 5, 9, 2, text_col);
            draw_glyph_5x7(&mut bgra, ones, 17, 9, 2, text_col);
        }
        Some(p) => {
            // Single digit centered at x=11, y=9
            draw_glyph_5x7(&mut bgra, p as usize, 11, 9, 2, text_col);
        }
    }

    unsafe {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: 32,
                biHeight: -32, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let hbm_color = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            let _ = DeleteObject(hbm_color);
            return None;
        }
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());

        let mask = [0u8; 32 * 4];
        let hbm_mask = CreateBitmap(32, 32, 1, 1, Some(mask.as_ptr() as *const _));

        let ii = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let icon = CreateIconIndirect(&ii).ok();
        let _ = DeleteObject(hbm_color);
        let _ = DeleteObject(hbm_mask);
        icon
    }
}
