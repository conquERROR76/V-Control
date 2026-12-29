//! Programmatic bykyo-themed `V` application icon plus crisp pixel-aligned
//! dynamic tray icons for Left/Right fan RPM and optional CPU/GPU temperature.

use vcontrol_core::control::{MAX_MANUAL_RPM, MIN_MANUAL_RPM};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

/// Creates a crisp RGBA icon with a dark `#0D0D0F` rounded square background,
/// subtle `#282832` border, and bold `#FFDD00` geometric "V" glyph.
pub fn create_app_icon(size: i32) -> Option<HICON> {
    let w = size.max(16);
    let h = size.max(16);
    let pixels = render_v_icon_bgra(w, h);
    create_icon_from_bgra(&pixels, w, h)
}

/// Creates a live fan RPM tray icon (readable at 16x16..32x32).
/// Displays two-digit hundreds (e.g. `34` for 3400 RPM) plus an `L` or `R` mark.
pub fn create_fan_tray_icon(
    size: i32,
    rpm: Option<u32>,
    is_right: bool,
    thermal_override: bool,
) -> Option<HICON> {
    let w = size.max(16);
    let h = size.max(16);
    let pixels = render_fan_icon_bgra(w, h, rpm, is_right, thermal_override);
    create_icon_from_bgra(&pixels, w, h)
}

/// Creates an optional temperature tray icon showing `C` (CPU) or `G` (GPU) + 2-digit °C.
pub fn create_temp_tray_icon(size: i32, temp_c: Option<u32>, is_gpu: bool) -> Option<HICON> {
    let w = size.max(16);
    let h = size.max(16);
    let pixels = render_temp_icon_bgra(w, h, temp_c, is_gpu);
    create_icon_from_bgra(&pixels, w, h)
}

fn create_icon_from_bgra(pixels_src: &[u32], w: i32, h: i32) -> Option<HICON> {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    let color_bmp: HBITMAP = unsafe {
        CreateDIBSection(HDC::default(), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0).ok()?
    };

    if bits_ptr.is_null() {
        unsafe {
            let _ = DeleteObject(color_bmp);
        }
        return None;
    }

    let pixels = unsafe { std::slice::from_raw_parts_mut(bits_ptr as *mut u32, (w * h) as usize) };
    pixels.copy_from_slice(pixels_src);

    let mask_bmp: HBITMAP = unsafe { CreateBitmap(w, h, 1, 1, None) };
    if mask_bmp.is_invalid() {
        unsafe {
            let _ = DeleteObject(color_bmp);
        }
        return None;
    }

    let info = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask_bmp,
        hbmColor: color_bmp,
    };

    let icon = unsafe { CreateIconIndirect(&info).ok() };
    unsafe {
        let _ = DeleteObject(color_bmp);
        let _ = DeleteObject(mask_bmp);
    }
    icon
}

#[inline]
const fn bgra(r: u8, g: u8, b: u8, a: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

const COL_TRANSPARENT: u32 = 0x0000_0000;
const COL_BG: u32 = bgra(0x0D, 0x0D, 0x0F, 0xFF);
const COL_BORDER: u32 = bgra(0x34, 0x34, 0x42, 0xFF);
const COL_BAR_TRACK: u32 = bgra(0x28, 0x28, 0x32, 0xFF);
const COL_TEXT: u32 = bgra(0xF5, 0xF5, 0xF7, 0xFF);
const COL_ACCENT: u32 = bgra(0xFF, 0xDD, 0x00, 0xFF);
const COL_SUCCESS: u32 = bgra(0x34, 0xD3, 0x99, 0xFF);
const COL_DANGER: u32 = bgra(0xF8, 0x71, 0x71, 0xFF);
const COL_MUTED: u32 = bgra(0xA1, 0xA1, 0xAA, 0xFF);

/// Renders the 16x16 logical pixel grid for a fan RPM icon and scales crisply to `(w, h)`.
pub fn render_fan_icon_bgra(
    w: i32,
    h: i32,
    rpm: Option<u32>,
    is_right: bool,
    thermal_override: bool,
) -> Vec<u32> {
    let mut grid = [COL_BG; 16 * 16];
    let border_col = if thermal_override {
        COL_DANGER
    } else {
        COL_BORDER
    };
    draw_16x16_frame(&mut grid, border_col);

    // Top strip (rows 1..=5): L or R mark + mini speed bar
    let glyph = if is_right { GLYPH_3X5_R } else { GLYPH_3X5_L };
    let mark_x = if is_right { 11 } else { 2 };
    blit_3x5(&mut grid, mark_x, 1, glyph, COL_TEXT);

    let bar_x = if is_right { 2 } else { 6 };
    let bar_w = 8usize;
    let fill_ratio = rpm
        .map(|r| {
            ((r.saturating_sub(MIN_MANUAL_RPM)) as f32 / (MAX_MANUAL_RPM - MIN_MANUAL_RPM) as f32)
                .clamp(0.12, 1.0)
        })
        .unwrap_or(0.0);
    let fill_px = (fill_ratio * bar_w as f32).round() as usize;
    let bar_col = if thermal_override {
        COL_DANGER
    } else {
        COL_ACCENT
    };
    for dx in 0..bar_w {
        let col = if dx < fill_px { bar_col } else { COL_BAR_TRACK };
        grid[3 * 16 + (bar_x + dx)] = col;
        grid[4 * 16 + (bar_x + dx)] = col;
    }

    // Bottom digits (rows 7..=13): 2-digit hundreds (e.g. 34 for 3400)
    let digit_col = if thermal_override {
        COL_DANGER
    } else if rpm.is_some() {
        COL_ACCENT
    } else {
        COL_MUTED
    };

    match rpm {
        Some(r) => {
            let hundreds = ((r + 50) / 100).min(99);
            let d1 = (hundreds / 10) as usize;
            let d2 = (hundreds % 10) as usize;
            blit_5x7(&mut grid, 2, 7, DIGITS_5X7[d1], digit_col);
            blit_5x7(&mut grid, 9, 7, DIGITS_5X7[d2], digit_col);
        }
        None => {
            blit_5x7(&mut grid, 2, 7, GLYPH_5X7_DASH, digit_col);
            blit_5x7(&mut grid, 9, 7, GLYPH_5X7_DASH, digit_col);
        }
    }

    scale_16x16(&grid, w, h)
}

/// Renders the 16x16 logical pixel grid for a temperature tray icon (`C` or `G` + 2-digit °C).
pub fn render_temp_icon_bgra(w: i32, h: i32, temp_c: Option<u32>, is_gpu: bool) -> Vec<u32> {
    let hot = temp_c.is_some_and(|t| t >= if is_gpu { 84 } else { 90 });
    let mut grid = [COL_BG; 16 * 16];
    draw_16x16_frame(&mut grid, if hot { COL_DANGER } else { COL_BORDER });

    let label = if is_gpu { GLYPH_3X5_G } else { GLYPH_3X5_C };
    blit_3x5(&mut grid, 2, 1, label, COL_TEXT);

    // Small crisp degree circle on top-right (cols 11..=13, rows 1..=3)
    grid[16 + 12] = COL_MUTED;
    grid[2 * 16 + 11] = COL_MUTED;
    grid[2 * 16 + 13] = COL_MUTED;
    grid[3 * 16 + 12] = COL_MUTED;

    let col = match temp_c {
        None => COL_MUTED,
        Some(t) if t >= if is_gpu { 84 } else { 90 } => COL_DANGER,
        Some(t) if t >= 65 => COL_ACCENT,
        Some(_) => COL_SUCCESS,
    };

    match temp_c {
        Some(t) => {
            let clamped = t.min(99);
            let d1 = (clamped / 10) as usize;
            let d2 = (clamped % 10) as usize;
            blit_5x7(&mut grid, 2, 7, DIGITS_5X7[d1], col);
            blit_5x7(&mut grid, 9, 7, DIGITS_5X7[d2], col);
        }
        None => {
            blit_5x7(&mut grid, 2, 7, GLYPH_5X7_DASH, col);
            blit_5x7(&mut grid, 9, 7, GLYPH_5X7_DASH, col);
        }
    }

    scale_16x16(&grid, w, h)
}

fn draw_16x16_frame(grid: &mut [u32; 256], border: u32) {
    for x in 0..16 {
        grid[x] = border;
        grid[15 * 16 + x] = border;
    }
    for y in 0..16 {
        grid[y * 16] = border;
        grid[y * 16 + 15] = border;
    }
    // Rounded corners
    grid[0] = COL_TRANSPARENT;
    grid[15] = COL_TRANSPARENT;
    grid[15 * 16] = COL_TRANSPARENT;
    grid[15 * 16 + 15] = COL_TRANSPARENT;
    grid[16 + 1] = border;
    grid[16 + 14] = border;
    grid[14 * 16 + 1] = border;
    grid[14 * 16 + 14] = border;
}

fn blit_3x5(grid: &mut [u32; 256], ox: usize, oy: usize, rows: [u8; 5], color: u32) {
    for (dy, &bits) in rows.iter().enumerate() {
        let y = oy + dy;
        if y >= 16 {
            continue;
        }
        for dx in 0..3 {
            if (bits & (1 << (2 - dx))) != 0 {
                let x = ox + dx;
                if x < 16 {
                    grid[y * 16 + x] = color;
                }
            }
        }
    }
}

fn blit_5x7(grid: &mut [u32; 256], ox: usize, oy: usize, rows: [u8; 7], color: u32) {
    for (dy, &bits) in rows.iter().enumerate() {
        let y = oy + dy;
        if y >= 16 {
            continue;
        }
        for dx in 0..5 {
            if (bits & (1 << (4 - dx))) != 0 {
                let x = ox + dx;
                if x < 16 {
                    grid[y * 16 + x] = color;
                }
            }
        }
    }
}

fn scale_16x16(grid: &[u32; 256], w: i32, h: i32) -> Vec<u32> {
    let mut out = vec![0u32; (w * h) as usize];
    for y in 0..h {
        let sy = ((y as usize) * 16 / (h as usize)).min(15);
        for x in 0..w {
            let sx = ((x as usize) * 16 / (w as usize)).min(15);
            out[(y * w + x) as usize] = grid[sy * 16 + sx];
        }
    }
    out
}

const GLYPH_3X5_L: [u8; 5] = [0b100, 0b100, 0b100, 0b100, 0b111];
const GLYPH_3X5_R: [u8; 5] = [0b110, 0b101, 0b110, 0b101, 0b101];
const GLYPH_3X5_C: [u8; 5] = [0b011, 0b100, 0b100, 0b100, 0b011];
const GLYPH_3X5_G: [u8; 5] = [0b011, 0b100, 0b101, 0b101, 0b011];

const GLYPH_5X7_DASH: [u8; 7] = [
    0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
];

const DIGITS_5X7: [[u8; 7]; 10] = [
    // 0
    [
        0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
    ],
    // 1
    [
        0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
    ],
    // 2
    [
        0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
    ],
    // 3
    [
        0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
    ],
    // 4
    [
        0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
    ],
    // 5
    [
        0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
    ],
    // 6
    [
        0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110,
    ],
    // 7
    [
        0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
    ],
    // 8
    [
        0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
    ],
    // 9
    [
        0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
    ],
];

/// Renders the smooth antialiased bykyo "V" logo into a BGRA buffer.
pub fn render_v_icon_bgra(w: i32, h: i32) -> Vec<u32> {
    let mut pixels = vec![0u32; (w * h) as usize];
    let wf = w as f32;
    let hf = h as f32;
    let radius = wf * 0.22;

    for y in 0..h {
        for x in 0..w {
            let mut r_acc = 0.0f32;
            let mut g_acc = 0.0f32;
            let mut b_acc = 0.0f32;
            let mut a_acc = 0.0f32;

            for sy in 0..2 {
                for sx in 0..2 {
                    let px = x as f32 + (sx as f32 + 0.5) * 0.5;
                    let py = y as f32 + (sy as f32 + 0.5) * 0.5;
                    let (r, g, b, a) = sample_v_icon(px, py, wf, hf, radius);
                    r_acc += r * a;
                    g_acc += g * a;
                    b_acc += b * a;
                    a_acc += a;
                }
            }

            let a = (a_acc * 0.25).clamp(0.0, 1.0);
            let (r, g, b) = if a > 0.001 {
                (
                    (r_acc / a_acc).clamp(0.0, 1.0),
                    (g_acc / a_acc).clamp(0.0, 1.0),
                    (b_acc / a_acc).clamp(0.0, 1.0),
                )
            } else {
                (0.0, 0.0, 0.0)
            };

            let ab = (a * 255.0).round() as u32;
            let rb = (r * 255.0).round() as u32;
            let gb = (g * 255.0).round() as u32;
            let bb = (b * 255.0).round() as u32;
            pixels[(y * w + x) as usize] = (ab << 24) | (rb << 16) | (gb << 8) | bb;
        }
    }
    pixels
}

fn sample_v_icon(px: f32, py: f32, w: f32, h: f32, radius: f32) -> (f32, f32, f32, f32) {
    let cx = w * 0.5;
    let cy = h * 0.5;
    let hx = w * 0.5 - 0.8;
    let hy = h * 0.5 - 0.8;

    let qx = (px - cx).abs() - (hx - radius);
    let qy = (py - cy).abs() - (hy - radius);
    let dist = (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - radius;

    if dist > 0.0 {
        return (0.0, 0.0, 0.0, 0.0);
    }

    let u = px / w;
    let v = py / h;

    let stroke = 0.095;
    let d_left = dist_to_segment(u, v, 0.24, 0.24, 0.50, 0.77);
    let d_right = dist_to_segment(u, v, 0.76, 0.24, 0.50, 0.77);

    if d_left.min(d_right) <= stroke {
        return (1.0, 0.867, 0.0, 1.0); // #FFDD00
    }
    if dist > -1.35 {
        return (0.20, 0.20, 0.25, 1.0);
    }
    (0.051, 0.051, 0.059, 1.0)
}

fn dist_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let apx = px - ax;
    let apy = py - ay;
    let ab_len2 = abx * abx + aby * aby;
    let t = if ab_len2 > 0.0 {
        ((apx * abx + apy * aby) / ab_len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = px - (ax + t * abx);
    let dy = py - (ay + t * aby);
    dx.hypot(dy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_and_temp_tray_icons_render_distinct_non_empty_pixels() {
        let left = render_fan_icon_bgra(16, 16, Some(3400), false, false);
        let right = render_fan_icon_bgra(16, 16, Some(4200), true, false);
        assert_eq!(left.len(), 256);
        assert_ne!(left, right);
        assert!(left.contains(&COL_ACCENT));
        assert!(left.contains(&COL_TEXT));

        let ov = render_fan_icon_bgra(16, 16, Some(6000), false, true);
        assert!(ov.contains(&COL_DANGER));

        let temp = render_temp_icon_bgra(32, 32, Some(64), false);
        assert_eq!(temp.len(), 1024);
        assert!(temp.contains(&COL_SUCCESS));
    }
}
