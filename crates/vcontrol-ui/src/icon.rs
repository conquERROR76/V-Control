//! Programmatic bykyo-themed `V` application icon plus crisp pixel-aligned
//! dynamic tray icons for Left/Right fan RPM and optional CPU/GPU temperature.

use vcontrol_core::control::{MAX_MANUAL_RPM, MIN_MANUAL_RPM};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

/// Creates a crisp RGBA icon of the official V-Control 37B-3 rotor-shield logo.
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

const LOGO_SRC_SIZE: usize = 64;
const LOGO_SRC_BGRA: &[u8] = include_bytes!("../assets/logo-64.bgra");

#[inline]
fn sample_logo_premul(x: usize, y: usize) -> (f32, f32, f32, f32) {
    let idx = (y * LOGO_SRC_SIZE + x) * 4;
    let b = LOGO_SRC_BGRA[idx] as f32 / 255.0;
    let g = LOGO_SRC_BGRA[idx + 1] as f32 / 255.0;
    let r = LOGO_SRC_BGRA[idx + 2] as f32 / 255.0;
    let a = LOGO_SRC_BGRA[idx + 3] as f32 / 255.0;
    (r * a, g * a, b * a, a)
}

/// Renders the antialiased official V-Control 37B-3 logo into a straight-alpha BGRA buffer.
pub fn render_v_icon_bgra(w: i32, h: i32) -> Vec<u32> {
    let dw = w.max(1) as usize;
    let dh = h.max(1) as usize;
    let mut pixels = vec![0u32; dw * dh];

    if dw == LOGO_SRC_SIZE && dh == LOGO_SRC_SIZE {
        let (chunks, _) = LOGO_SRC_BGRA.as_chunks::<4>();
        for (dst, &chunk) in pixels.iter_mut().zip(chunks) {
            *dst = u32::from_le_bytes(chunk);
        }
        return pixels;
    }

    let sx_scale = LOGO_SRC_SIZE as f32 / dw as f32;
    let sy_scale = LOGO_SRC_SIZE as f32 / dh as f32;

    for y in 0..dh {
        let y0 = y as f32 * sy_scale;
        let y1 = (y + 1) as f32 * sy_scale;
        for x in 0..dw {
            let x0 = x as f32 * sx_scale;
            let x1 = (x + 1) as f32 * sx_scale;

            let (r_p, g_p, b_p, a) = if sx_scale >= 1.0 && sy_scale >= 1.0 {
                // Area-box downsampling in premultiplied alpha space for crisp small icons.
                let ix0 = (x0.floor() as usize).min(LOGO_SRC_SIZE - 1);
                let ix1 = ((x1.ceil() as usize).max(ix0 + 1)).min(LOGO_SRC_SIZE);
                let iy0 = (y0.floor() as usize).min(LOGO_SRC_SIZE - 1);
                let iy1 = ((y1.ceil() as usize).max(iy0 + 1)).min(LOGO_SRC_SIZE);
                let mut rp = 0.0f32;
                let mut gp = 0.0f32;
                let mut bp = 0.0f32;
                let mut aa = 0.0f32;
                let mut w_sum = 0.0f32;
                for sy in iy0..iy1 {
                    let wy = ((sy + 1) as f32).min(y1) - (sy as f32).max(y0);
                    for sx in ix0..ix1 {
                        let wx = ((sx + 1) as f32).min(x1) - (sx as f32).max(x0);
                        let wt = (wx * wy).max(0.0);
                        let (sr, sg, sb, sa) = sample_logo_premul(sx, sy);
                        rp += sr * wt;
                        gp += sg * wt;
                        bp += sb * wt;
                        aa += sa * wt;
                        w_sum += wt;
                    }
                }
                if w_sum > 0.0 {
                    (rp / w_sum, gp / w_sum, bp / w_sum, aa / w_sum)
                } else {
                    (0.0, 0.0, 0.0, 0.0)
                }
            } else {
                // Bilinear upsampling in premultiplied alpha space.
                let fx = ((x as f32 + 0.5) * sx_scale - 0.5).clamp(0.0, (LOGO_SRC_SIZE - 1) as f32);
                let fy = ((y as f32 + 0.5) * sy_scale - 0.5).clamp(0.0, (LOGO_SRC_SIZE - 1) as f32);
                let ix0 = fx.floor() as usize;
                let iy0 = fy.floor() as usize;
                let ix1 = (ix0 + 1).min(LOGO_SRC_SIZE - 1);
                let iy1 = (iy0 + 1).min(LOGO_SRC_SIZE - 1);
                let tx = fx - ix0 as f32;
                let ty = fy - iy0 as f32;
                let c00 = sample_logo_premul(ix0, iy0);
                let c10 = sample_logo_premul(ix1, iy0);
                let c01 = sample_logo_premul(ix0, iy1);
                let c11 = sample_logo_premul(ix1, iy1);
                let w00 = (1.0 - tx) * (1.0 - ty);
                let w10 = tx * (1.0 - ty);
                let w01 = (1.0 - tx) * ty;
                let w11 = tx * ty;
                (
                    c00.0 * w00 + c10.0 * w10 + c01.0 * w01 + c11.0 * w11,
                    c00.1 * w00 + c10.1 * w10 + c01.1 * w01 + c11.1 * w11,
                    c00.2 * w00 + c10.2 * w10 + c01.2 * w01 + c11.2 * w11,
                    c00.3 * w00 + c10.3 * w10 + c01.3 * w01 + c11.3 * w11,
                )
            };

            let alpha = a.clamp(0.0, 1.0);
            let (r, g, b) = if alpha > 0.001 {
                (
                    (r_p / alpha).clamp(0.0, 1.0),
                    (g_p / alpha).clamp(0.0, 1.0),
                    (b_p / alpha).clamp(0.0, 1.0),
                )
            } else {
                (0.0, 0.0, 0.0)
            };

            let ab = (alpha * 255.0).round() as u32;
            let rb = (r * 255.0).round() as u32;
            let gb = (g * 255.0).round() as u32;
            let bb = (b * 255.0).round() as u32;
            pixels[y * dw + x] = (ab << 24) | (rb << 16) | (gb << 8) | bb;
        }
    }
    pixels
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

        let app32 = render_v_icon_bgra(32, 32);
        assert_eq!(app32.len(), 1024);
        assert_eq!(app32[0] >> 24, 0); // transparent corner
        let center = app32[16 * 32 + 16];
        assert!((center >> 24) > 200); // opaque yellow V center
        assert!(((center >> 16) & 0xFF) > 200 && ((center >> 8) & 0xFF) > 180);
    }
}
