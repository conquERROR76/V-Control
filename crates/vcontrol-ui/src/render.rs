//! Ultra-lightweight native Win32 renderer: 32-bit antialiased SDF software surface
//! combined with native GDI ClearType `Segoe UI` text and atomic `BitBlt`.
//! Avoids loading Direct3D/DXGI/WARP/GPU driver DLLs so process RAM stays minimal.

use vcontrol_core::catalog::Advice;
use vcontrol_core::control::{CPU_OVERRIDE_C, GPU_OVERRIDE_C, MIN_MANUAL_RPM};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
    ExcludeClipRect, GetDC, GetTextExtentPoint32W, IntersectClipRect, ReleaseDC, SelectClipRgn,
    SelectObject, SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_TOP, DT_VCENTER,
    DT_WORDBREAK, FF_SWISS, HBITMAP, HDC, HFONT, HGDIOBJ, HRGN, OUT_DEFAULT_PRECIS, SRCCOPY,
    TRANSPARENT,
};

use crate::i18n;
use crate::icon;
use crate::layout::{
    ActionId, BannerLayout, ButtonItem, ButtonStyle, CurveFanPanel, FansPageLayout, GpuPageLayout,
    KeyboardPageLayout, ModalLayout, PageLayout, ProfilesPageLayout, Rect, SettingsPageLayout,
    SliderItem, StatusPageLayout, TextInputItem, UiLayout, UnbloatPageLayout, CURVE_TEMP_MAX,
    CURVE_TEMP_MIN, SCROLLBAR_W,
};
use crate::settings::{TrayMode, TrayTempDisplay};
use crate::state::{AppState, ConnectionState, FanModeTab, ToastKind};
use crate::theme::{self, Color};
use crate::win_util::{to_wide_null, PowerSource};

#[derive(Debug, Clone, Copy)]
pub struct PaintTarget {
    pub hwnd: HWND,
    pub pixel_w: u32,
    pub pixel_h: u32,
    pub dpi: f32,
}

struct FontSet {
    dpi: f32,
    brand: HFONT,
    section: HFONT,
    body_bold: HFONT,
    body_wrap: HFONT,
    small: HFONT,
    small_bold: HFONT,
    badge: HFONT,
    button: HFONT,
    metric_label: HFONT,
    metric_value: HFONT,
}

impl FontSet {
    fn new(dpi: f32) -> Self {
        let scale = (dpi / 96.0).max(1.0);
        let face = to_wide_null(theme::FONT_FAMILY);
        let make = |dip_px: f32, weight: i32| -> HFONT {
            let h = -(dip_px * scale).round() as i32;
            unsafe {
                CreateFontW(
                    h,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET.0 as u32,
                    OUT_DEFAULT_PRECIS.0 as u32,
                    CLIP_DEFAULT_PRECIS.0 as u32,
                    CLEARTYPE_QUALITY.0 as u32,
                    (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
                    PCWSTR(face.as_ptr()),
                )
            }
        };

        Self {
            dpi,
            brand: make(21.0, 700),
            section: make(15.5, 600),
            body_bold: make(14.0, 600),
            body_wrap: make(13.5, 400),
            small: make(12.5, 400),
            small_bold: make(12.5, 600),
            badge: make(11.5, 600),
            button: make(13.0, 600),
            metric_label: make(12.0, 400),
            metric_value: make(18.5, 600),
        }
    }
}

impl Drop for FontSet {
    fn drop(&mut self) {
        let fonts = [
            self.brand,
            self.section,
            self.body_bold,
            self.body_wrap,
            self.small,
            self.small_bold,
            self.badge,
            self.button,
            self.metric_label,
            self.metric_value,
        ];
        unsafe {
            for f in fonts {
                if !f.is_invalid() {
                    let _ = DeleteObject(HGDIOBJ(f.0));
                }
            }
        }
    }
}

struct BackBuffer {
    dc: HDC,
    bitmap: HBITMAP,
    old_obj: HGDIOBJ,
    bits: *mut u32,
    w: u32,
    h: u32,
}

impl BackBuffer {
    fn create(w: u32, h: u32) -> Option<Self> {
        let w = w.max(1);
        let h = h.max(1);
        unsafe {
            let screen_dc = GetDC(HWND::default());
            let dc = CreateCompatibleDC(screen_dc);
            let _ = ReleaseDC(HWND::default(), screen_dc);
            if dc.is_invalid() {
                return None;
            }

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut ptr, None, 0).ok()?;
            if ptr.is_null() {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
                let _ = DeleteDC(dc);
                return None;
            }
            let old_obj = SelectObject(dc, HGDIOBJ(bitmap.0));
            let _ = SetBkMode(dc, TRANSPARENT);
            Some(Self {
                dc,
                bitmap,
                old_obj,
                bits: ptr as *mut u32,
                w,
                h,
            })
        }
    }

    fn pixels_mut(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }
}

impl Drop for BackBuffer {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.dc, self.old_obj);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

#[derive(Clone, Copy)]
struct ClipPx {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

struct Canvas<'a> {
    buf: &'a mut BackBuffer,
    scale: f32,
    offset_y_dip: f32,
    clip: ClipPx,
}

impl<'a> Canvas<'a> {
    fn new(buf: &'a mut BackBuffer, dpi: f32) -> Self {
        let clip = ClipPx {
            x0: 0,
            y0: 0,
            x1: buf.w as i32,
            y1: buf.h as i32,
        };
        Self {
            buf,
            scale: (dpi / 96.0).max(1.0),
            offset_y_dip: 0.0,
            clip,
        }
    }

    fn clear(&mut self, color: Color) {
        let (r, g, b) = color.to_rgb_u8();
        let packed = 0xFF00_0000 | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
        self.buf.pixels_mut().fill(packed);
    }

    fn set_content_clip(&mut self, clip_dip: Rect, offset_y_dip: f32) {
        let s = self.scale;
        let x0 = (clip_dip.x * s).floor() as i32;
        let y0 = (clip_dip.y * s).floor() as i32;
        let x1 = (clip_dip.right() * s).ceil() as i32;
        let y1 = (clip_dip.bottom() * s).ceil() as i32;
        self.clip = ClipPx {
            x0: x0.clamp(0, self.buf.w as i32),
            y0: y0.clamp(0, self.buf.h as i32),
            x1: x1.clamp(0, self.buf.w as i32),
            y1: y1.clamp(0, self.buf.h as i32),
        };
        self.offset_y_dip = offset_y_dip;
        unsafe {
            let _ = SelectClipRgn(self.buf.dc, HRGN::default());
            let _ = IntersectClipRect(
                self.buf.dc,
                self.clip.x0,
                self.clip.y0,
                self.clip.x1,
                self.clip.y1,
            );
        }
    }

    fn reset_clip(&mut self) {
        self.clip = ClipPx {
            x0: 0,
            y0: 0,
            x1: self.buf.w as i32,
            y1: self.buf.h as i32,
        };
        self.offset_y_dip = 0.0;
        unsafe {
            let _ = SelectClipRgn(self.buf.dc, HRGN::default());
            let _ = ExcludeClipRect(self.buf.dc, 0, 0, 0, 0);
        }
    }

    fn to_px_rect(&self, r: Rect) -> (f32, f32, f32, f32) {
        let s = self.scale;
        (
            r.x * s,
            (r.y + self.offset_y_dip) * s,
            r.right() * s,
            (r.bottom() + self.offset_y_dip) * s,
        )
    }

    fn fill_rect(&mut self, r: Rect, color: Color) {
        let (fx0, fy0, fx1, fy1) = self.to_px_rect(r);
        let x0 = (fx0.floor() as i32).max(self.clip.x0);
        let y0 = (fy0.floor() as i32).max(self.clip.y0);
        let x1 = (fx1.ceil() as i32).min(self.clip.x1);
        let y1 = (fy1.ceil() as i32).min(self.clip.y1);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let (sr, sg, sb) = color.to_rgb_u8();
        let sa = color.a.clamp(0.0, 1.0);
        let w = self.buf.w as usize;
        let pixels = self.buf.pixels_mut();

        if sa >= 0.999 {
            let packed = 0xFF00_0000 | ((sr as u32) << 16) | ((sg as u32) << 8) | (sb as u32);
            for y in y0..y1 {
                let row = (y as usize) * w;
                pixels[row + (x0 as usize)..row + (x1 as usize)].fill(packed);
            }
        } else {
            for y in y0..y1 {
                let row = (y as usize) * w;
                for x in x0..x1 {
                    blend_pixel(&mut pixels[row + x as usize], sr, sg, sb, sa);
                }
            }
        }
    }

    fn fill_rounded(&mut self, r: Rect, radius_dip: f32, color: Color) {
        let (fx0, fy0, fx1, fy1) = self.to_px_rect(r);
        let rad = (radius_dip * self.scale)
            .min((fx1 - fx0) * 0.5)
            .min((fy1 - fy0) * 0.5);
        let x0 = (fx0.floor() as i32 - 1).max(self.clip.x0);
        let y0 = (fy0.floor() as i32 - 1).max(self.clip.y0);
        let x1 = (fx1.ceil() as i32 + 1).min(self.clip.x1);
        let y1 = (fy1.ceil() as i32 + 1).min(self.clip.y1);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let cx = (fx0 + fx1) * 0.5;
        let cy = (fy0 + fy1) * 0.5;
        let hx = (fx1 - fx0) * 0.5;
        let hy = (fy1 - fy0) * 0.5;
        let (sr, sg, sb) = color.to_rgb_u8();
        let base_a = color.a.clamp(0.0, 1.0);
        let w = self.buf.w as usize;
        let pixels = self.buf.pixels_mut();

        for y in y0..y1 {
            let py = y as f32 + 0.5;
            let dy = (py - cy).abs() - (hy - rad);
            let row = (y as usize) * w;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let dx = (px - cx).abs() - (hx - rad);
                let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - rad;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.001 {
                    blend_pixel(&mut pixels[row + x as usize], sr, sg, sb, cov * base_a);
                }
            }
        }
    }

    fn stroke_rounded(&mut self, r: Rect, radius_dip: f32, color: Color, stroke_dip: f32) {
        let (fx0, fy0, fx1, fy1) = self.to_px_rect(r);
        let stroke = (stroke_dip * self.scale).max(1.0);
        let half_s = stroke * 0.5;
        let rad = (radius_dip * self.scale)
            .min((fx1 - fx0) * 0.5)
            .min((fy1 - fy0) * 0.5);
        let x0 = (fx0.floor() as i32 - 1).max(self.clip.x0);
        let y0 = (fy0.floor() as i32 - 1).max(self.clip.y0);
        let x1 = (fx1.ceil() as i32 + 1).min(self.clip.x1);
        let y1 = (fy1.ceil() as i32 + 1).min(self.clip.y1);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let cx = (fx0 + fx1) * 0.5;
        let cy = (fy0 + fy1) * 0.5;
        let hx = (fx1 - fx0) * 0.5 - half_s;
        let hy = (fy1 - fy0) * 0.5 - half_s;
        let inner_rad = (rad - half_s).max(0.0);
        let (sr, sg, sb) = color.to_rgb_u8();
        let base_a = color.a.clamp(0.0, 1.0);
        let w = self.buf.w as usize;
        let pixels = self.buf.pixels_mut();

        for y in y0..y1 {
            let py = y as f32 + 0.5;
            let dy = (py - cy).abs() - (hy - inner_rad);
            let row = (y as usize) * w;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let dx = (px - cx).abs() - (hx - inner_rad);
                let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - inner_rad;
                let ring = dist.abs() - half_s;
                let cov = (0.5 - ring).clamp(0.0, 1.0);
                if cov > 0.001 {
                    blend_pixel(&mut pixels[row + x as usize], sr, sg, sb, cov * base_a);
                }
            }
        }
    }

    fn fill_circle(&mut self, cx_dip: f32, cy_dip: f32, r_dip: f32, color: Color) {
        let cx = cx_dip * self.scale;
        let cy = (cy_dip + self.offset_y_dip) * self.scale;
        let rad = r_dip * self.scale;
        let x0 = ((cx - rad - 1.5).floor() as i32).max(self.clip.x0);
        let y0 = ((cy - rad - 1.5).floor() as i32).max(self.clip.y0);
        let x1 = ((cx + rad + 1.5).ceil() as i32).min(self.clip.x1);
        let y1 = ((cy + rad + 1.5).ceil() as i32).min(self.clip.y1);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let (sr, sg, sb) = color.to_rgb_u8();
        let base_a = color.a.clamp(0.0, 1.0);
        let w = self.buf.w as usize;
        let pixels = self.buf.pixels_mut();

        for y in y0..y1 {
            let py = y as f32 + 0.5;
            let row = (y as usize) * w;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let dist = (px - cx).hypot(py - cy) - rad;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.001 {
                    blend_pixel(&mut pixels[row + x as usize], sr, sg, sb, cov * base_a);
                }
            }
        }
    }

    fn draw_hline(&mut self, x0_dip: f32, x1_dip: f32, y_dip: f32, color: Color) {
        self.fill_rect(
            Rect::new(x0_dip, y_dip, x1_dip - x0_dip, 1.0 / self.scale),
            color,
        );
    }

    fn draw_dashed_hline(&mut self, x0_dip: f32, x1_dip: f32, y_dip: f32, color: Color) {
        let mut x = x0_dip;
        while x < x1_dip {
            let end = (x + 5.0).min(x1_dip);
            self.fill_rect(Rect::new(x, y_dip, end - x, 1.0), color);
            x += 9.0;
        }
    }

    fn draw_dashed_vline(&mut self, x_dip: f32, y0_dip: f32, y1_dip: f32, color: Color) {
        let mut y = y0_dip;
        while y < y1_dip {
            let end = (y + 5.0).min(y1_dip);
            self.fill_rect(Rect::new(x_dip, y, 1.0, end - y), color);
            y += 9.0;
        }
    }

    fn draw_segment(&mut self, a: (f32, f32), b: (f32, f32), width_dip: f32, color: Color) {
        let ax = a.0 * self.scale;
        let ay = (a.1 + self.offset_y_dip) * self.scale;
        let bx = b.0 * self.scale;
        let by = (b.1 + self.offset_y_dip) * self.scale;
        let half_w = (width_dip * self.scale * 0.5).max(0.75);

        let x0 = ((ax.min(bx) - half_w - 1.5).floor() as i32).max(self.clip.x0);
        let y0 = ((ay.min(by) - half_w - 1.5).floor() as i32).max(self.clip.y0);
        let x1 = ((ax.max(bx) + half_w + 1.5).ceil() as i32).min(self.clip.x1);
        let y1 = ((ay.max(by) + half_w + 1.5).ceil() as i32).min(self.clip.y1);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let abx = bx - ax;
        let aby = by - ay;
        let ab_len2 = abx * abx + aby * aby;
        let (sr, sg, sb) = color.to_rgb_u8();
        let base_a = color.a.clamp(0.0, 1.0);
        let w = self.buf.w as usize;
        let pixels = self.buf.pixels_mut();

        for y in y0..y1 {
            let py = y as f32 + 0.5;
            let row = (y as usize) * w;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let t = if ab_len2 > 0.0 {
                    (((px - ax) * abx + (py - ay) * aby) / ab_len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let dist = (px - (ax + t * abx)).hypot(py - (ay + t * aby)) - half_w;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.001 {
                    blend_pixel(&mut pixels[row + x as usize], sr, sg, sb, cov * base_a);
                }
            }
        }
    }

    fn blit_bgra(&mut self, r: Rect, src: &[u32], src_w: usize, src_h: usize) {
        if src_w == 0 || src_h == 0 || src.len() < src_w * src_h {
            return;
        }
        let (fx0, fy0, fx1, fy1) = self.to_px_rect(r);
        let x0 = (fx0.floor() as i32).max(self.clip.x0);
        let y0 = (fy0.floor() as i32).max(self.clip.y0);
        let x1 = (fx1.ceil() as i32).min(self.clip.x1);
        let y1 = (fy1.ceil() as i32).min(self.clip.y1);
        let dw = (fx1 - fx0).max(1.0);
        let dh = (fy1 - fy0).max(1.0);
        let w = self.buf.w as usize;
        let pixels = self.buf.pixels_mut();

        for y in y0..y1 {
            let sy = (((y as f32 - fy0) / dh) * src_h as f32)
                .floor()
                .clamp(0.0, (src_h - 1) as f32) as usize;
            let row = (y as usize) * w;
            for x in x0..x1 {
                let sx = (((x as f32 - fx0) / dw) * src_w as f32)
                    .floor()
                    .clamp(0.0, (src_w - 1) as f32) as usize;
                let sp = src[sy * src_w + sx];
                let sa = ((sp >> 24) & 0xFF) as f32 / 255.0;
                if sa > 0.001 {
                    let sr = ((sp >> 16) & 0xFF) as u8;
                    let sg = ((sp >> 8) & 0xFF) as u8;
                    let sb = (sp & 0xFF) as u8;
                    blend_pixel(&mut pixels[row + x as usize], sr, sg, sb, sa);
                }
            }
        }
    }

    fn measure_text_dip(&self, text: &str, font: HFONT) -> f32 {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut sz = SIZE::default();
        unsafe {
            let prev = SelectObject(self.buf.dc, HGDIOBJ(font.0));
            let _ = GetTextExtentPoint32W(self.buf.dc, &wide, &mut sz);
            let _ = SelectObject(self.buf.dc, prev);
        }
        (sz.cx as f32 / self.scale).ceil()
    }

    fn draw_text(&mut self, text: &str, font: HFONT, r: Rect, color: Color, flags: u32) {
        let (fx0, fy0, fx1, fy1) = self.to_px_rect(r);
        let mut rc = RECT {
            left: fx0.round() as i32,
            top: fy0.round() as i32,
            right: fx1.round() as i32,
            bottom: fy1.round() as i32,
        };
        if rc.right <= self.clip.x0
            || rc.left >= self.clip.x1
            || rc.bottom <= self.clip.y0
            || rc.top >= self.clip.y1
        {
            return;
        }
        let flags = if text.chars().any(|c| ('؀'..='ۿ').contains(&c)) {
            flags | windows::Win32::Graphics::Gdi::DT_RTLREADING.0
        } else {
            flags
        };
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let prev = SelectObject(self.buf.dc, HGDIOBJ(font.0));
            SetTextColor(self.buf.dc, COLORREF(color.to_colorref()));
            let _ = DrawTextW(
                self.buf.dc,
                &mut wide,
                &mut rc,
                windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT(flags | DT_NOPREFIX.0),
            );
            let _ = SelectObject(self.buf.dc, prev);
        }
    }
}

#[inline]
fn blend_pixel(dst: &mut u32, sr: u8, sg: u8, sb: u8, alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    if a >= 0.999 {
        *dst = 0xFF00_0000 | ((sr as u32) << 16) | ((sg as u32) << 8) | (sb as u32);
        return;
    }
    let inv = 1.0 - a;
    let d = *dst;
    let dr = ((d >> 16) & 0xFF) as f32;
    let dg = ((d >> 8) & 0xFF) as f32;
    let db = (d & 0xFF) as f32;
    let or = (sr as f32 * a + dr * inv).round() as u32;
    let og = (sg as f32 * a + dg * inv).round() as u32;
    let ob = (sb as f32 * a + db * inv).round() as u32;
    *dst = 0xFF00_0000 | (or << 16) | (og << 8) | ob;
}

const TXT_LEFT_CENTER: u32 = DT_LEFT.0 | DT_VCENTER.0 | DT_SINGLELINE.0 | DT_END_ELLIPSIS.0;
const TXT_CENTER: u32 = DT_CENTER.0 | DT_VCENTER.0 | DT_SINGLELINE.0 | DT_END_ELLIPSIS.0;
const TXT_RIGHT_CENTER: u32 = DT_RIGHT.0 | DT_VCENTER.0 | DT_SINGLELINE.0 | DT_END_ELLIPSIS.0;
const TXT_LEFT_TOP: u32 = DT_LEFT.0 | DT_TOP.0 | DT_SINGLELINE.0 | DT_END_ELLIPSIS.0;
const TXT_WRAP: u32 = DT_LEFT.0 | DT_TOP.0 | DT_WORDBREAK.0;

pub struct Renderer {
    fonts: Option<FontSet>,
    backbuffer: Option<BackBuffer>,
}

impl Renderer {
    pub fn new() -> windows::core::Result<Self> {
        Ok(Self {
            fonts: None,
            backbuffer: None,
        })
    }

    pub fn drop_render_target(&mut self) {
        self.backbuffer = None;
        self.fonts = None;
    }

    pub fn resize(&mut self, pixel_w: u32, pixel_h: u32, dpi: f32) {
        if let Some(bb) = &self.backbuffer {
            if bb.w != pixel_w || bb.h != pixel_h {
                self.backbuffer = None;
            }
        }
        if let Some(f) = &self.fonts {
            if (f.dpi - dpi).abs() > 0.5 {
                self.fonts = None;
            }
        }
    }

    pub fn paint(
        &mut self,
        target: PaintTarget,
        state: &AppState,
        layout: &UiLayout,
        hovered: Option<&ActionId>,
    ) -> windows::core::Result<()> {
        let w = target.pixel_w.max(1);
        let h = target.pixel_h.max(1);

        if self
            .backbuffer
            .as_ref()
            .is_none_or(|b| b.w != w || b.h != h)
        {
            self.backbuffer = BackBuffer::create(w, h);
        }
        if self
            .fonts
            .as_ref()
            .is_none_or(|f| (f.dpi - target.dpi).abs() > 0.5)
        {
            self.fonts = Some(FontSet::new(target.dpi));
        }

        let (Some(buf), Some(fonts)) = (self.backbuffer.as_mut(), self.fonts.as_ref()) else {
            return Ok(());
        };

        {
            let mut c = Canvas::new(buf, target.dpi);
            c.clear(theme::BG);

            // 1. Scrollable content
            c.set_content_clip(
                layout.content_viewport,
                layout.content_viewport.y - layout.scroll_y,
            );

            if let Some(banner) = &layout.demo_banner {
                draw_banner(&mut c, fonts, banner, hovered);
            }
            if let Some(banner) = &layout.connection_banner {
                draw_banner(&mut c, fonts, banner, hovered);
            }
            if let Some(banner) = &layout.toast_banner {
                draw_banner(&mut c, fonts, banner, hovered);
            }

            match &layout.page {
                PageLayout::Lab(buttons, card, section_ys) => {
                    c.fill_rounded(*card, 10., theme::CARD);
                    let row = |y| Rect::new(card.x + 16., card.y + y, card.w - 32., 24.);
                    c.draw_text(
                        &crate::lab::summary(state),
                        fonts.small,
                        row(12.),
                        if state.bios_changed {
                            theme::WARNING
                        } else {
                            theme::TEXT_MUTED
                        },
                        TXT_LEFT_CENTER,
                    );
                    for (i, title) in crate::lab::sections(state.lang()).iter().enumerate() {
                        c.draw_text(
                            title,
                            fonts.section,
                            row(section_ys[i]),
                            theme::ACCENT,
                            TXT_LEFT_CENTER,
                        );
                    }
                    for btn in buttons {
                        draw_button(&mut c, fonts, btn, hovered);
                    }
                }
                PageLayout::Hall(cards, folder, chrome) => {
                    draw_button(&mut c, fonts, folder, hovered);
                    let h = &state.hall;
                    let lid = match h.open {
                        Some(true) => state.lang().pick([
                            "Açık", "Open", "Offen", "Открыта", "مفتوح", "Odprt", "Abierta",
                            "打开", "Aberta", "Aberta", "Ouvert", "खुला",
                        ]),
                        Some(false) => state.lang().pick([
                            "Kapalı", "Closed", "Zu", "Закрыта", "مغلق", "Zaprt", "Cerrada",
                            "关闭", "Fechada", "Fechada", "Fermé", "बंद",
                        ]),
                        None if !h.registered() => state.lang().pick([
                            "Desteklenmiyor",
                            "Unavailable",
                            "Nicht verfügbar",
                            "Недоступно",
                            "غير متاح",
                            "Ni na voljo",
                            "No disponible",
                            "不可用",
                            "Indisponível",
                            "Indisponível",
                            "Indisponible",
                            "उपलब्ध नहीं",
                        ]),
                        None => state.lang().pick([
                            "Bildirim yok",
                            "No signal",
                            "Kein Signal",
                            "Нет сигнала",
                            "لا إشارة",
                            "Ni signala",
                            "Sin señal",
                            "无信号",
                            "Sem sinal",
                            "Sem sinal",
                            "Aucun signal",
                            "कोई सिग्नल नहीं",
                        ]),
                    };
                    for (i, (card, btn)) in cards.iter().enumerate() {
                        let r = &h.runs[i];
                        let end = crate::hall::Mode::ALL[i].seconds();
                        let (title, hint, line, mut note) = if i < 2 {
                            let title = if i == 0 {
                                state.lang().pick([
                                    "Hall · Gerçek kullanım",
                                    "Hall · Real usage",
                                    "Hall · Alltag",
                                    "Холл · Наблюдение",
                                    "هول · الاستخدام الفعلي",
                                    "Hall · Dejanska uporaba",
                                    "Hall · Uso real",
                                    "霍尔 · 日常监测",
                                    "Hall · Uso real",
                                    "Hall · Uso real",
                                    "Hall · Usage réel",
                                    "हॉल · वास्तविक उपयोग",
                                ])
                            } else {
                                state.lang().pick([
                                    "Hall · Değişken yük",
                                    "Hall · Variable load",
                                    "Hall · Lastwechsel",
                                    "Холл · Смена нагрузки",
                                    "هول · حمل متغير",
                                    "Hall · Spremenljiva obremenitev",
                                    "Hall · Carga variable",
                                    "霍尔 · 变化负载",
                                    "Hall · Carga variável",
                                    "Hall · Carga variável",
                                    "Hall · Charge variable",
                                    "हॉल · परिवर्तनीय लोड",
                                ])
                            };
                            let hint = if i == 0 {
                                state.lang().pick([
                                    "Kapağı açık tut. 30 dk izle veya Chrome’da 10 dk çizim ve kaydırma testi aç.",
                                    "Keep the lid open. Monitor for 30 min or start the 10 min Chrome rendering test.",
                                    "Deckel offen lassen. 30 Min. beobachten oder 10 Min. in Chrome testen.",
                                    "Оставьте крышку открытой. Наблюдайте 30 мин или запустите тест Chrome на 10 мин.",
                                    "أبقِ الغطاء مفتوحًا. راقب لمدة 30 دقيقة أو اختبر Chrome لمدة 10 دقائق.",
                                    "Pokrov naj bo odprt. Spremljajte 30 min ali zaženite 10-min test v Chromu.",
                                    "Mantén la tapa abierta. Supervisa 30 min o inicia la prueba de Chrome de 10 min.",
                                    "保持屏幕打开，监测 30 分钟或启动 10 分钟 Chrome 渲染测试。",
                                    "Mantenha a tampa aberta. Monitorize 30 min ou inicie o teste Chrome de 10 min.",
                                    "Mantenha a tampa aberta. Monitore por 30 min ou inicie o teste Chrome de 10 min.",
                                    "Gardez le capot ouvert. Surveillez 30 min ou lancez le test Chrome de 10 min.",
                                    "लिड खुला रखें। 30 मिनट निगरानी करें या 10 मिनट का Chrome परीक्षण चलाएँ।",
                                ])
                            } else {
                                state.lang().pick([
                                    "10 dakika · Dinlenme ve 1–4 iş parçacığı dönüşümlü çalışır. Tepside devam eder.",
                                    "10 minutes · Alternates between rest and 1–4 CPU threads. Continues in the tray.",
                                    "10 Min. · Wechsel zwischen Ruhe und 1–4 Threads. Läuft im Infobereich weiter.",
                                    "10 мин · Чередование покоя и 1–4 потоков. Работает и в трее.",
                                    "10 دقائق · تناوب بين الراحة و1–4 مسارات تنفيذ. يستمر في الخلفية.",
                                    "10 minut · Izmenjuje mirovanje in 1–4 niti CPU. Nadaljuje se v vrstici.",
                                    "10 minutos · Alterna reposo y 1–4 hilos de CPU. Continúa en la bandeja.",
                                    "10 分钟 · 在空闲与 1–4 线程间交替，可在托盘继续运行。",
                                    "10 minutos · Alterna repouso e 1–4 threads CPU. Continua na bandeja.",
                                    "10 minutos · Alterna repouso e 1–4 threads de CPU. Continua na bandeja.",
                                    "10 minutes · Alterne repos et 1–4 threads CPU. Continue dans la barre.",
                                    "10 मिनट · आराम और 1–4 CPU थ्रेड के बीच बदलता है। ट्रे में जारी रहता है।",
                                ])
                            };
                            let line = format!(
                                "{}  {}    /    {}  {}    /    {}  {}    /    {}  {}    /    \u{200e}±5 s  {}",
                                state.lang().pick([
                                    "Kapak", "Lid", "Deckel", "Крышка", "الغطاء", "Pokrov",
                                    "Tapa", "屏幕盖", "Tampa", "Tampa", "Capot", "लिड",
                                ]),
                                lid,
                                state.lang().pick([
                                    "Kapanma", "Closures", "Schließungen", "Закрытия", "الإغلاق",
                                    "Zaprtja", "Cierres", "合盖次数", "Fechos", "Fechamentos",
                                    "Fermetures", "बंद होने",
                                ]),
                                r.closures,
                                state.lang().pick([
                                    "Ekran kapalı", "Display off", "Bildschirm aus", "Экран выкл.",
                                    "انطفاء الشاشة", "Zaslon izkl.", "Pantalla apag.", "黑屏",
                                    "Ecrã desl.", "Tela desl.", "Écran éteint", "स्क्रीन बंद",
                                ]),
                                r.blackouts,
                                state.lang().pick([
                                    "Uyku", "Sleep", "Ruhezustand", "Сон", "السكون", "Spanje",
                                    "Suspensión", "睡眠", "Suspensão", "Suspensão", "Veille",
                                    "स्लीप",
                                ]),
                                r.sleeps,
                                r.paired
                            );
                            let mut note = if let Some(t) = r.last_close {
                                format!(
                                    "{}  {} s  ·  {}",
                                    state.lang().pick([
                                        "Son kapanma", "Last closure", "Zuletzt zu",
                                        "Последнее закрытие", "آخر إغلاق", "Zadnje zaprtje",
                                        "Último cierre", "最近合盖", "Último fecho",
                                        "Último fechamento", "Dernière fermeture", "अंतिम बंद",
                                    ]),
                                    t,
                                    state.lang().pick([
                                        "Kapak açıksa bu olayı incele.",
                                        "Investigate if the lid was open.",
                                        "Bei offenem Deckel prüfen.",
                                        "Проверьте, была ли крышка открыта.",
                                        "تحقق إذا كان الغطاء مفتوحًا.",
                                        "Preverite, če je bil pokrov odprt.",
                                        "Investiga si la tapa estaba abierta.",
                                        "若屏幕盖当时打开，请排查此事件。",
                                        "Investigue se a tampa estava aberta.",
                                        "Investigue se a tampa estava aberta.",
                                        "Vérifiez si le capot était ouvert.",
                                        "यदि लिड खुला था तो इसकी जाँच करें।",
                                    ])
                                )
                            } else if h.open.is_none() {
                                state.lang().pick([
                                    "Kapak sinyali yok. Ekran ve uyku olayları tek başına arıza kanıtı değildir.",
                                    "No lid signal. Display or sleep events alone cannot establish a fault.",
                                    "Kein Deckelsignal. Display oder Schlafmodus allein belegen keinen Defekt.",
                                    "Нет сигнала крышки. Сон или выключение экрана не доказывают поломку.",
                                    "لا إشارة للغطاء. انطفاء الشاشة أو السكون وحده لا يثبت العطل.",
                                    "Ni signala pokrova. Dogodki zaslona ali spanja sami ne dokazujejo okvare.",
                                    "Sin señal de tapa. Los eventos de pantalla o suspensión por sí solos no prueban fallo.",
                                    "无合盖信号。仅凭黑屏或睡眠事件无法证明硬件故障。",
                                    "Sem sinal da tampa. Eventos de ecrã ou suspensão por si só não provam avaria.",
                                    "Sem sinal da tampa. Eventos de tela ou suspensão por si só não provam defeito.",
                                    "Aucun signal de capot. L’écran ou la veille seuls ne prouvent pas une panne.",
                                    "कोई लिड सिग्नल नहीं। केवल स्क्रीन या स्लीप इवेंट से खराबी सिद्ध नहीं होती।",
                                ]).into()
                            } else if r.result == "done" {
                                state
                                    .lang()
                                    .pick([
                                        "Kapanma gözlenmedi. Aralıklı bir arıza yine de olabilir.",
                                        "No closure observed. Intermittent faults remain possible.",
                                        "Kein Schließen erkannt. Sporadische Fehler sind möglich.",
                                        "Закрытий нет. Возможен периодический сбой.",
                                        "لم يُرصد إغلاق. قد يوجد عطل متقطع.",
                                        "Zaprtja niso bila zaznana. Občasne napake so še možne.",
                                        "No se observaron cierres. Aún son posibles fallos intermitentes.",
                                        "未观察到合盖事件，仍可能存在偶发故障。",
                                        "Nenhum fecho observado. Falhas intermitentes continuam possíveis.",
                                        "Nenhum fechamento observado. Falhas intermitentes ainda são possíveis.",
                                        "Aucune fermeture observée. Des pannes intermittentes restent possibles.",
                                        "कोई बंद घटना नहीं दिखी। रुक-रुक कर आने वाली खराबी संभव है।",
                                    ])
                                    .into()
                            } else if i == 1 && h.active == Some(crate::hall::Mode::Cycle) {
                                format!(
                                    "{}  {}    /    {}  {}",
                                    state.lang().pick([
                                        "İş parçacığı", "Threads", "Threads", "Потоки",
                                        "المسارات", "Niti", "Hilos", "线程", "Threads",
                                        "Threads", "Threads", "थ्रेड",
                                    ]),
                                    r.workers,
                                    state.lang().pick([
                                        "Örnek", "Samples", "Messwerte", "Замеры", "العينات",
                                        "Vzorci", "Muestras", "样本", "Amostras", "Amostras",
                                        "Échantillons", "नमूने",
                                    ]),
                                    r.samples
                                )
                            } else {
                                state.lang().pick([
                                    "±5 s, kapanmaya yakın ekran kapanması veya uyku olaylarını sayar.",
                                    "±5 s counts closures near a display-off or sleep event.",
                                    "±5 s zählt Schließungen nahe Bildschirmabschaltung oder Standby.",
                                    "±5 с — закрытия вблизи отключения экрана или сна.",
                                    "يعدّ ±5 ث مرات الإغلاق القريبة من انطفاء الشاشة أو السكون.",
                                    "±5 s šteje zaprtja blizu izklopa zaslona ali spanja.",
                                    "±5 s cuenta cierres cercanos a apagados de pantalla o suspensión.",
                                    "±5 秒统计靠近黑屏或睡眠事件的合盖次数。",
                                    "±5 s conta fechos próximos de desligar o ecrã ou suspensão.",
                                    "±5 s conta fechamentos próximos de tela apagada ou suspensão.",
                                    "±5 s compte les fermetures proches d’une extinction d’écran ou veille.",
                                    "±5 सेकंड स्क्रीन बंद या स्लीप के पास की बंद घटनाएँ गिनता है।",
                                ]).into()
                            };
                            if r.paused {
                                note.push_str(state.lang().pick([
                                    "  ·  Yük durdu.",
                                    "  ·  Load stopped.",
                                    " · Last gestoppt.",
                                    " · Нагрузка снята.",
                                    " · توقف الحمل.",
                                    " · Obremenitev ustavljena.",
                                    " · Carga detenida.",
                                    " · 负载已停止。",
                                    " · Carga parada.",
                                    " · Carga parada.",
                                    " · Charge arrêtée.",
                                    " · लोड रुका।",
                                ]));
                            }
                            (title, hint, line, note)
                        } else {
                            (
                                state.lang().pick([
                                    "Hall · CPU GHz testi",
                                    "Hall · CPU GHz test",
                                    "Hall · CPU-Takt",
                                    "Холл · Частота CPU",
                                    "هول · تردد المعالج",
                                    "Hall · CPU GHz test",
                                    "Hall · Prueba CPU GHz",
                                    "霍尔 · CPU 频率测试",
                                    "Hall · Teste CPU GHz",
                                    "Hall · Teste CPU GHz",
                                    "Hall · Test CPU GHz",
                                    "हॉल · CPU GHz परीक्षण",
                                ]),
                                state.lang().pick([
                                    "Sensör söküldüyse aynı güç profilinde karşılaştır. 5 sn boşta, 15 sn tek iş parçacığında yük.",
                                    "Compare on the same power profile after removal. 5 s idle, 15 s single-thread load.",
                                    "Nach Sensorausbau gleiches Profil wählen. 5 s Ruhe, 15 s Last auf einem Thread.",
                                    "После снятия датчика оставьте тот же профиль. 5 с покоя, 15 с нагрузки в один поток.",
                                    "بعد إزالة المستشعر استخدم ملف الطاقة نفسه. 5 ثوانٍ راحة و15 ثانية حمل بمسار واحد.",
                                    "Po odstranitvi senzorja primerjajte na istem profilu. 5 s mirovanja, 15 s enonitne obremenitve.",
                                    "Compara con el mismo perfil tras retirar el sensor. 5 s reposo, 15 s carga de un hilo.",
                                    "拆下传感器后请在同一电源配置下对比：5 秒空闲、15 秒单线程负载。",
                                    "Compare no mesmo perfil após remover o sensor. 5 s repouso, 15 s carga 1 thread.",
                                    "Compare no mesmo perfil após remover o sensor. 5 s ocioso, 15 s carga em 1 thread.",
                                    "Comparez sur le même profil après retrait. 5 s repos, 15 s charge monothread.",
                                    "सेंसर हटाने के बाद उसी पावर प्रोफ़ाइल पर तुलना करें। 5 सेकंड निष्क्रिय, 15 सेकंड सिंगल-थ्रेड लोड।",
                                ]),
                                format!(
                                    "{}  {}      /      {}  {}",
                                    state.lang().pick([
                                        "Boşta", "Idle", "Ruhe", "Покой", "خمول", "Mirovanje",
                                        "Reposo", "空闲", "Repouso", "Ocioso", "Repos", "निष्क्रिय",
                                    ]),
                                    crate::hall::summary(&h.idle),
                                    state.lang().pick([
                                        "Yükte", "Load", "Last", "Нагрузка", "حمل", "Obremenitev",
                                        "Carga", "负载", "Carga", "Carga", "Charge", "लोड",
                                    ]),
                                    crate::hall::summary(&h.load)
                                ),
                                state.lang().pick([
                                    "Windows’un bildirdiği en yüksek çekirdek hızının ortalaması (min – maks).",
                                    "Mean of the highest reported core speeds (min – max).",
                                    "Mittlerer höchster Kerntakt laut Windows (Min.–Max.).",
                                    "Среднее максимальных частот ядер по Windows (мин. – макс.).",
                                    "متوسط أعلى تردد للنواة حسب Windows (الأدنى – الأعلى).",
                                    "Povprečje najvišjih frekvenc jeder po Windows (min – maks).",
                                    "Media de las frecuencias máximas de núcleo según Windows (mín – máx).",
                                    "Windows 报告的最高核心频率均值（最低 – 最高）。",
                                    "Média das frequências máximas de núcleo segundo o Windows (mín – máx).",
                                    "Média das frequências máximas de núcleo segundo o Windows (mín – máx).",
                                    "Moyenne des fréquences maximales de cœur selon Windows (min – max).",
                                    "Windows द्वारा रिपोर्ट उच्चतम कोर गति का औसत (न्यून – अधि)।",
                                ]).to_string(),
                            )
                        };
                        if i == 2 && r.estimated {
                            note = state.lang().pick([
                                "Windows performans sayacından tahmini GHz · Ortalama (min – maks).",
                                "Estimated GHz from Windows performance counters · Mean (min – max).",
                                "Windows-Leistungszähler · Geschätzte GHz im Mittel (Min.–Max.).",
                                "Оценка по счётчику Windows · Среднее в ГГц (мин. – макс.).",
                                "تقدير عداد أداء Windows بالغيغاهرتز · المتوسط (الأدنى – الأعلى).",
                                "Ocena GHz iz števcev Windows · Povprečje (min – maks).",
                                "GHz estimados desde contadores de Windows · Media (mín – máx).",
                                "基于 Windows 性能计数器的估算 GHz · 均值（最低 – 最高）。",
                                "GHz estimados pelos contadores do Windows · Média (mín – máx).",
                                "GHz estimados pelos contadores do Windows · Média (mín – máx).",
                                "GHz estimés via compteurs Windows · Moyenne (min – max).",
                                "Windows प्रदर्शन काउंटर से अनुमानित GHz · औसत (न्यून – अधि)।",
                            ]).into();
                        }
                        if i == 2
                            && !r.result.is_empty()
                            && (r.samples == 0 || (r.low == r.high && r.samples > 8))
                        {
                            note = state
                                .lang()
                                .pick([
                                    "Hız değişimi ölçülemedi. Bu veriden hız sınırı çıkarılamaz.",
                                    "No frequency variation measured. A cap cannot be inferred.",
                                    "Keine Änderung messbar. Keine Aussage zum Taktlimit möglich.",
                                    "Изменение не измерено. Ограничение частоты не установлено.",
                                    "لم يُقَس تغير التردد. لا يمكن استنتاج حد للسرعة.",
                                    "Sprememba frekvence ni bila izmerjena. Omejitve ni mogoče potrditi.",
                                    "No se midió variación de frecuencia. No se puede inferir un límite.",
                                    "未测到频率变化，无法据此推断限频。",
                                    "Sem variação de frequência medida. Não é possível inferir limite.",
                                    "Nenhuma variação de frequência medida. Não é possível inferir limite.",
                                    "Aucune variation de fréquence mesurée. Impossible de déduire une limite.",
                                    "फ़्रीक्वेंसी में कोई बदलाव नहीं मापा गया। सीमा का अनुमान नहीं लगाया जा सकता।",
                                ])
                                .into();
                        }
                        if i < 2 && h.active == Some(crate::hall::Mode::ALL[i]) {
                            if h.hotkey {
                                note.push_str(&format!("  ·  Ctrl+Alt+F8  × {}", r.markers));
                            } else {
                                note.push_str(state.lang().pick([
                                    "  ·  Kısayol kullanılamıyor.",
                                    "  ·  Hotkey unavailable.",
                                    " · Tastenkürzel belegt.",
                                    " · Сочетание недоступно.",
                                    " · الاختصار غير متاح.",
                                    " · Bližnjica ni na voljo.",
                                    " · Atajo no disponible.",
                                    " · 快捷键不可用。",
                                    " · Atalho indisponível.",
                                    " · Atalho indisponível.",
                                    " · Raccourci indisponible.",
                                    " · शॉर्टकट उपलब्ध नहीं।",
                                ]));
                            }
                        }
                        if i == 0 && h.chrome_failed {
                            note = state.lang().pick([
                                "Chrome açılamadı. İzleme sürüyor, tarayıcını elle açabilirsin.",
                                "Chrome could not start. Monitoring continues. Open your browser manually.",
                                "Chrome startet nicht. Beobachtung läuft. Browser manuell öffnen.",
                                "Chrome не запустился. Наблюдение идёт. Откройте браузер вручную.",
                                "تعذر فتح Chrome. المراقبة مستمرة. افتح المتصفح يدويًا.",
                                "Chrome se ni mogel zagnati. Spremljanje se nadaljuje; odprite brskalnik ročno.",
                                "No se pudo iniciar Chrome. El seguimiento sigue; abre el navegador manualmente.",
                                "无法启动 Chrome，监测仍在继续，请手动打开浏览器。",
                                "Não foi possível abrir o Chrome. A monitorização continua; abra manualmente.",
                                "Não foi possível abrir o Chrome. O monitoramento continua; abra manualmente.",
                                "Impossible de lancer Chrome. La surveillance continue ; ouvrez-le manuellement.",
                                "Chrome शुरू नहीं हो सका। निगरानी जारी है; ब्राउज़र स्वयं खोलें।",
                            ]).into();
                        }
                        if r.no_log {
                            note = state
                                .lang()
                                .pick([
                                    "Günlük yazılamadı. Ekrandaki değerleri kaydet.",
                                    "Log unavailable. Save the values on screen.",
                                    "Protokollfehler. Werte vom Bildschirm sichern.",
                                    "Журнал недоступен. Сохраните значения с экрана.",
                                    "تعذرت كتابة السجل. احفظ القيم الظاهرة.",
                                    "Dnevnik ni na voljo. Shranite vrednosti z zaslona.",
                                    "Registro no disponible. Guarda los valores en pantalla.",
                                    "日志无法写入，请保存屏幕上的数值。",
                                    "Registo indisponível. Guarde os valores no ecrã.",
                                    "Log indisponível. Salve os valores na tela.",
                                    "Journal indisponible. Notez les valeurs à l’écran.",
                                    "लॉग उपलब्ध नहीं। स्क्रीन के मान सहेज लें।",
                                ])
                                .into();
                        }
                        c.fill_rounded(*card, 10., theme::CARD);
                        c.stroke_rounded(*card, 10., theme::BORDER, 1.);
                        let row = |y| Rect::new(card.x + 18., card.y + y, card.w - 36., 23.);
                        c.draw_text(title, fonts.section, row(16.), theme::TEXT, TXT_LEFT_CENTER);
                        c.draw_text(
                            hint,
                            fonts.small,
                            row(47.),
                            theme::TEXT_MUTED,
                            TXT_LEFT_CENTER,
                        );
                        c.draw_text(
                            &line,
                            fonts.body_bold,
                            row(75.),
                            theme::ACCENT,
                            TXT_LEFT_CENTER,
                        );
                        c.draw_text(
                            &note,
                            fonts.small,
                            row(101.),
                            theme::TEXT_MUTED,
                            TXT_LEFT_CENTER,
                        );
                        let status = match r.result {
                            "running" => state.lang().pick([
                                "Çalışıyor", "Running", "Aktiv", "Идёт", "جارٍ", "Teče",
                                "En curso", "运行中", "Em curso", "Executando", "En cours",
                                "चल रहा है",
                            ]),
                            "done" => state.lang().pick([
                                "Bitti", "Finished", "Fertig", "Готово", "اكتمل", "Končano",
                                "Finalizado", "已完成", "Concluído", "Concluído", "Terminé",
                                "पूर्ण",
                            ]),
                            "stopped" => state.lang().pick([
                                "Durduruldu", "Stopped", "Gestoppt", "Остановлен", "متوقف",
                                "Ustavljeno", "Detenido", "已停止", "Parado", "Parado",
                                "Arrêté", "रुका हुआ",
                            ]),
                            _ => state.lang().pick([
                                "Hazır", "Ready", "Bereit", "Готов", "جاهز", "Pripravljen",
                                "Listo", "就绪", "Pronto", "Pronto", "Prêt", "तैयार",
                            ]),
                        };
                        c.draw_text(
                            &format!("{}   \u{200e}{} / {} s", status, r.elapsed, end),
                            fonts.small,
                            row(134.),
                            theme::TEXT,
                            TXT_LEFT_CENTER,
                        );
                        let mut bar = Rect::new(card.x + 222., card.y + 143., card.w - 242., 5.);
                        c.fill_rounded(bar, 2., theme::BORDER_STRONG);
                        bar.w *= r.elapsed as f32 / end as f32;
                        if bar.w > 0. {
                            c.fill_rounded(bar, 2., theme::ACCENT);
                        }
                        draw_button(&mut c, fonts, btn, hovered);
                    }
                    draw_button(&mut c, fonts, chrome, hovered);
                }
                PageLayout::Status(p) => draw_status_page(&mut c, fonts, state, p, hovered),
                PageLayout::Fans(p) => draw_fans_page(&mut c, fonts, state, p, hovered),
                PageLayout::Profiles(p) => draw_profiles_page(&mut c, fonts, state, p, hovered),
                PageLayout::Keyboard(p) => draw_keyboard_page(&mut c, fonts, state, p, hovered),
                PageLayout::Gpu(p) => draw_gpu_page(&mut c, fonts, state, p, hovered),
                PageLayout::UnbloatHp(p) => draw_unbloat_page(&mut c, fonts, state, p, hovered),
                PageLayout::Settings(p) => draw_settings_page(&mut c, fonts, state, p, hovered),
            }

            c.reset_clip();

            if layout.max_scroll > 0.5 {
                draw_scrollbar(&mut c, layout);
            }

            // 2. Fixed Header, Nav Bar & Footer
            draw_header(&mut c, fonts, state, layout, hovered);
            draw_nav(&mut c, fonts, layout, hovered);
            draw_footer(&mut c, fonts, state, layout, hovered);

            // 3. Modal Overlay
            if let Some(modal) = &layout.modal {
                draw_modal(&mut c, fonts, layout, modal, hovered);
            }
        }

        unsafe {
            #[cfg(debug_assertions)]
            if let Some(dir) = std::env::var_os("VCONTROL_CAPTURE_DIR") {
                let _ = windows::Win32::Graphics::Gdi::GdiFlush();
                let path =
                    std::path::PathBuf::from(dir).join(format!("{:?}-{w}-{h}.bgra", state.page));
                if let Ok(mut file) = std::fs::File::create_new(path) {
                    use std::io::Write;
                    let pixels = buf.pixels_mut();
                    let _ = file.write_all(std::slice::from_raw_parts(
                        pixels.as_ptr().cast::<u8>(),
                        std::mem::size_of_val(pixels),
                    ));
                }
            }
            let win_dc = GetDC(target.hwnd);
            if !win_dc.is_invalid() {
                let _ = BitBlt(win_dc, 0, 0, w as i32, h as i32, buf.dc, 0, 0, SRCCOPY);
                let _ = ReleaseDC(target.hwnd, win_dc);
            }
        }
        Ok(())
    }
}

fn draw_header(
    c: &mut Canvas<'_>,
    fonts: &FontSet,
    state: &AppState,
    layout: &UiLayout,
    hovered: Option<&ActionId>,
) {
    let s = i18n::strings(state.lang());
    let h = layout.header_rect;
    c.fill_rect(h, theme::BG);
    c.draw_hline(0.0, h.w, h.bottom() - 1.0, theme::BORDER);

    let badge = Rect::new(18.0, (h.h - 32.0) * 0.5, 32.0, 32.0);
    let logo_px = (badge.w * c.scale).round().max(16.0) as i32;
    let logo_buf = icon::render_v_icon_bgra(logo_px, logo_px);
    c.blit_bgra(badge, &logo_buf, logo_px as usize, logo_px as usize);

    let title_x = badge.right() + 10.0;
    let word_w = c.measure_text_dip("V-Control", fonts.brand);
    let dot_w = c.measure_text_dip(".", fonts.brand);
    c.draw_text(
        "V-Control",
        fonts.brand,
        Rect::new(title_x, 0.0, word_w + 2.0, h.h),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    c.draw_text(
        ".",
        fonts.brand,
        Rect::new(title_x + word_w, 0.0, dot_w + 4.0, h.h),
        theme::ACCENT,
        TXT_LEFT_CENTER,
    );

    let mut pill_x = title_x + word_w + dot_w + 10.0;
    if state.demo_mode {
        let demo_w = c.measure_text_dip(s.demo_badge, fonts.badge) + 18.0;
        let demo_rect = Rect::new(pill_x, (h.h - 22.0) * 0.5, demo_w, 22.0);
        c.fill_rounded(demo_rect, 5.0, theme::ACCENT);
        c.draw_text(
            s.demo_badge,
            fonts.badge,
            demo_rect,
            theme::ACCENT_TEXT,
            TXT_CENTER,
        );
        pill_x = demo_rect.right() + 8.0;
    }

    let (conn_label, dot_color, pill_bg) = match &state.connection {
        ConnectionState::Demo => (s.status_demo, theme::ACCENT, theme::ACCENT_BG),
        ConnectionState::Connected if state.is_service_and_telemetry_ready() => {
            (s.status_connected, theme::SUCCESS, theme::SUCCESS_BG)
        }
        ConnectionState::Connected | ConnectionState::Connecting => {
            (s.status_connecting, theme::TEXT_MUTED, theme::SURFACE)
        }
        ConnectionState::ServiceNotRunning(_) => {
            (s.status_offline, theme::WARNING, theme::WARNING_BG)
        }
        ConnectionState::SecurityRejected(_) | ConnectionState::Error(_) => {
            (s.status_security_error, theme::DANGER, theme::DANGER_BG)
        }
    };

    let conn_w = (c.measure_text_dip(conn_label, fonts.small_bold) + 32.0)
        .min((layout.report_btn.rect.x - 10.0 - pill_x).max(90.0));
    let conn_rect = Rect::new(pill_x, (h.h - 22.0) * 0.5, conn_w, 22.0);
    c.fill_rounded(conn_rect, 11.0, pill_bg);
    c.fill_circle(
        conn_rect.x + 11.0,
        conn_rect.y + conn_rect.h * 0.5,
        3.5,
        dot_color,
    );
    c.draw_text(
        conn_label,
        fonts.small_bold,
        Rect::new(
            conn_rect.x + 20.0,
            conn_rect.y,
            conn_rect.w - 24.0,
            conn_rect.h,
        ),
        dot_color,
        TXT_LEFT_CENTER,
    );

    draw_button(c, fonts, &layout.report_btn, hovered);
    draw_button(c, fonts, &layout.lang_btn, hovered);
}

fn draw_nav(c: &mut Canvas<'_>, fonts: &FontSet, layout: &UiLayout, hovered: Option<&ActionId>) {
    let nav = layout.nav_rect;
    c.fill_rect(nav, theme::CARD);
    c.draw_hline(0.0, nav.w, nav.bottom() - 1.0, theme::BORDER);

    for tab in &layout.tabs {
        let is_hover = hovered == Some(&ActionId::SelectPage(tab.page));
        if tab.active {
            c.fill_rect(
                Rect::new(
                    tab.rect.x + 4.0,
                    tab.rect.y + 4.0,
                    tab.rect.w - 8.0,
                    tab.rect.h - 8.0,
                ),
                theme::SURFACE,
            );
            c.fill_rect(
                Rect::new(
                    tab.rect.x + 10.0,
                    tab.rect.bottom() - 3.0,
                    tab.rect.w - 20.0,
                    3.0,
                ),
                theme::ACCENT,
            );
        } else if is_hover {
            c.fill_rect(
                Rect::new(
                    tab.rect.x + 4.0,
                    tab.rect.y + 4.0,
                    tab.rect.w - 8.0,
                    tab.rect.h - 8.0,
                ),
                theme::BG,
            );
        }

        let fg = if tab.active {
            theme::ACCENT
        } else if is_hover {
            theme::TEXT
        } else {
            theme::TEXT_MUTED
        };
        c.draw_text(
            &tab.label,
            if tab.active {
                fonts.button
            } else {
                fonts.small_bold
            },
            tab.rect,
            fg,
            TXT_CENTER,
        );

        if tab.alert_dot {
            c.fill_circle(
                tab.rect.right() - 14.0,
                tab.rect.y + 12.0,
                3.5,
                theme::DANGER,
            );
        }
    }
}

fn draw_footer(
    c: &mut Canvas<'_>,
    fonts: &FontSet,
    state: &AppState,
    layout: &UiLayout,
    hovered: Option<&ActionId>,
) {
    let s = i18n::strings(state.lang());
    let f = layout.footer_rect;
    c.fill_rect(f, theme::BG);
    c.draw_hline(0.0, f.w, f.y, theme::BORDER);

    let left_w = (layout.bmc_btn.rect.x - 32.0).max(120.0);
    c.draw_text(
        s.footer_tagline,
        fonts.small,
        Rect::new(20.0, f.y, left_w, f.h),
        theme::TEXT_MUTED,
        TXT_LEFT_CENTER,
    );

    draw_button(c, fonts, &layout.bmc_btn, hovered);
    draw_button(c, fonts, &layout.github_btn, hovered);
}

fn draw_banner(
    c: &mut Canvas<'_>,
    fonts: &FontSet,
    banner: &BannerLayout,
    hovered: Option<&ActionId>,
) {
    let (bg, border, accent) = match banner.kind {
        ToastKind::Success => (theme::SUCCESS_BG, theme::SUCCESS, theme::SUCCESS),
        ToastKind::Warning => (theme::WARNING_BG, theme::WARNING, theme::WARNING),
        ToastKind::Error => (theme::DANGER_BG, theme::DANGER, theme::DANGER),
        ToastKind::Info => (theme::SURFACE, theme::BORDER_STRONG, theme::ACCENT),
    };

    c.fill_rounded(banner.rect, 8.0, bg);
    c.stroke_rounded(banner.rect, 8.0, border, 1.0);
    c.fill_rounded(
        Rect::new(
            banner.rect.x + 2.0,
            banner.rect.y + 6.0,
            3.0,
            banner.rect.h - 12.0,
        ),
        1.5,
        accent,
    );

    let text_x = banner.rect.x + 14.0;
    let text_right = banner
        .buttons
        .iter()
        .map(|b| b.rect.x - 10.0)
        .fold(banner.rect.right() - 14.0, f32::min);
    let text_w = (text_right - text_x).max(60.0);

    if let Some(title) = &banner.title {
        c.draw_text(
            title,
            fonts.body_bold,
            Rect::new(text_x, banner.rect.y + 7.0, text_w, 20.0),
            accent,
            TXT_LEFT_CENTER,
        );
        c.draw_text(
            &banner.body,
            fonts.small,
            Rect::new(text_x, banner.rect.y + 28.0, text_w, banner.rect.h - 32.0),
            theme::TEXT,
            TXT_WRAP,
        );
    } else if banner.rect.h >= 42.0 {
        c.draw_text(
            &banner.body,
            fonts.small_bold,
            Rect::new(text_x, banner.rect.y + 7.0, text_w, banner.rect.h - 10.0),
            theme::TEXT,
            TXT_WRAP,
        );
    } else {
        c.draw_text(
            &banner.body,
            fonts.small_bold,
            Rect::new(text_x, banner.rect.y, text_w, banner.rect.h),
            theme::TEXT,
            TXT_LEFT_CENTER,
        );
    }

    for btn in &banner.buttons {
        draw_button(c, fonts, btn, hovered);
    }
}

fn draw_status_page(
    c: &mut Canvas<'_>,
    fonts: &FontSet,
    state: &AppState,
    p: &StatusPageLayout,
    hovered: Option<&ActionId>,
) {
    let s = i18n::strings(state.lang());
    let card = p.hw_card;
    c.fill_rounded(card, 10.0, theme::CARD);
    c.stroke_rounded(card, 10.0, theme::BORDER, 1.0);

    let hy = card.y + 14.0;
    c.draw_text(
        s.section_hardware,
        fonts.section,
        Rect::new(card.x + 16.0, hy, 250.0, 24.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );

    let (badge_text, badge_fg, badge_bg) = match &state.status {
        Some(st) if st.features.is_empty() => {
            (s.badge_read_only, theme::WARNING, theme::WARNING_BG)
        }
        Some(_) => (s.badge_verified, theme::SUCCESS, theme::SUCCESS_BG),
        None => (s.badge_unknown, theme::TEXT_MUTED, theme::SURFACE),
    };
    let badge_w = c.measure_text_dip(badge_text, fonts.badge) + 20.0;
    let badge_rect = Rect::new(card.right() - 16.0 - badge_w, hy + 1.0, badge_w, 22.0);
    c.fill_rounded(badge_rect, 5.0, badge_bg);
    c.draw_text(badge_text, fonts.badge, badge_rect, badge_fg, TXT_CENTER);

    if let Some(st) = &state.status {
        let hw_id = format!(
            "{}  ·  {}: {}  ·  {}: {}",
            st.model, s.board_label, st.board_id, s.bios_label, st.bios_version
        );
        let id_x = card.x + 240.0;
        let id_w = (badge_rect.x - 12.0 - id_x).max(80.0);
        c.draw_text(
            &hw_id,
            fonts.small,
            Rect::new(id_x, hy, id_w, 24.0),
            theme::TEXT_MUTED,
            TXT_LEFT_CENTER,
        );
    }

    if let Some(ov_r) = p.override_box {
        c.fill_rounded(ov_r, 8.0, theme::DANGER_BG);
        c.stroke_rounded(ov_r, 8.0, theme::DANGER, 1.0);
        c.draw_text(
            s.override_active_title,
            fonts.small_bold,
            Rect::new(ov_r.x + 12.0, ov_r.y + 6.0, ov_r.w - 24.0, 18.0),
            theme::DANGER,
            TXT_LEFT_CENTER,
        );
        c.draw_text(
            s.override_active_body,
            fonts.small,
            Rect::new(ov_r.x + 12.0, ov_r.y + 24.0, ov_r.w - 24.0, 20.0),
            theme::TEXT,
            TXT_LEFT_CENTER,
        );
    }

    for tile in &p.metric_tiles {
        draw_metric_tile(c, fonts, tile);
    }

    if let Some(first_btn) = p.mode_buttons.first() {
        c.draw_text(
            s.thermal_mode_label,
            fonts.body_bold,
            Rect::new(card.x + 16.0, first_btn.rect.y, 144.0, first_btn.rect.h),
            theme::TEXT,
            TXT_LEFT_CENTER,
        );
    }
    for btn in &p.mode_buttons {
        draw_button(c, fonts, btn, hovered);
    }
    c.draw_text(
        &p.mode_note_text,
        fonts.small,
        p.mode_note_rect,
        if p.mode_locked {
            theme::WARNING
        } else {
            theme::TEXT_MUTED
        },
        TXT_WRAP,
    );

    // Temperature history graph card
    let gc = p.graph_card;
    c.fill_rounded(gc, 10.0, theme::CARD);
    c.stroke_rounded(gc, 10.0, theme::BORDER, 1.0);
    c.draw_text(
        s.section_temp_history,
        fonts.section,
        Rect::new(gc.x + 16.0, gc.y + 12.0, 340.0, 24.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    c.draw_text(
        s.temp_history_subtitle,
        fonts.small,
        Rect::new(gc.x + 16.0, gc.y + 36.0, gc.w - 32.0, 18.0),
        theme::TEXT_MUTED,
        TXT_LEFT_CENTER,
    );

    // Legend top-right
    let lx = gc.right() - 328.0;
    let ly = gc.y + 16.0;
    c.fill_circle(lx, ly + 7.0, 4.0, theme::ACCENT);
    c.draw_text(
        &format!("{} {}", s.legend_cpu, state.format_cpu_temp()),
        fonts.small_bold,
        Rect::new(lx + 10.0, ly, 88.0, 16.0),
        theme::ACCENT,
        TXT_LEFT_CENTER,
    );
    c.fill_circle(lx + 104.0, ly + 7.0, 4.0, theme::SUCCESS);
    c.draw_text(
        &format!("{} {}", s.legend_gpu, state.format_gpu_temp()),
        fonts.small_bold,
        Rect::new(lx + 114.0, ly, 88.0, 16.0),
        theme::SUCCESS,
        TXT_LEFT_CENTER,
    );
    c.fill_rect(Rect::new(lx + 206.0, ly + 6.0, 10.0, 2.0), theme::DANGER);
    c.draw_text(
        s.legend_override,
        fonts.badge,
        Rect::new(lx + 220.0, ly, 100.0, 16.0),
        theme::DANGER,
        TXT_LEFT_CENTER,
    );

    draw_temp_history_graph(c, fonts, state, p.graph_plot);

    // Features overview card
    let fc = p.features_card;
    c.fill_rounded(fc, 10.0, theme::CARD);
    c.stroke_rounded(fc, 10.0, theme::BORDER, 1.0);
    c.draw_text(
        s.section_features_overview,
        fonts.section,
        Rect::new(fc.x + 16.0, fc.y + 12.0, fc.w - 32.0, 24.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    for chip in &p.feature_chips {
        let (bg, border, status_col, status_txt) = if chip.verified {
            (theme::BG, theme::BORDER, theme::SUCCESS, s.feature_verified)
        } else {
            (
                theme::WARNING_BG,
                theme::WARNING,
                theme::WARNING,
                s.feature_locked,
            )
        };
        c.fill_rounded(chip.rect, 6.0, bg);
        c.stroke_rounded(chip.rect, 6.0, border, 1.0);
        c.draw_text(
            &chip.label,
            fonts.small_bold,
            Rect::new(
                chip.rect.x + 10.0,
                chip.rect.y + 5.0,
                chip.rect.w - 20.0,
                16.0,
            ),
            theme::TEXT,
            TXT_LEFT_CENTER,
        );
        c.fill_circle(chip.rect.x + 14.0, chip.rect.y + 31.0, 3.0, status_col);
        c.draw_text(
            status_txt,
            fonts.badge,
            Rect::new(
                chip.rect.x + 22.0,
                chip.rect.y + 23.0,
                chip.rect.w - 28.0,
                16.0,
            ),
            status_col,
            TXT_LEFT_CENTER,
        );
    }
    if let Some(nr) = p.features_note_rect {
        c.draw_text(
            s.feature_locked_hint,
            fonts.small,
            nr,
            theme::WARNING,
            TXT_LEFT_CENTER,
        );
    }
}

fn draw_temp_history_graph(c: &mut Canvas<'_>, fonts: &FontSet, state: &AppState, plot: Rect) {
    c.fill_rounded(plot, 6.0, theme::BG);
    c.stroke_rounded(plot, 6.0, theme::BORDER, 1.0);

    let t_min = 30.0f32;
    let t_max = 100.0f32;
    let map_y = |t: f32| -> f32 {
        let norm = ((t - t_min) / (t_max - t_min)).clamp(0.0, 1.0);
        plot.bottom() - norm * plot.h
    };

    for &grid_t in &[40u32, 60, 80, 100] {
        let gy = map_y(grid_t as f32);
        c.draw_hline(plot.x + 1.0, plot.right() - 1.0, gy, theme::BORDER);
        c.draw_text(
            &format!("{grid_t}°"),
            fonts.badge,
            Rect::new(plot.x - 36.0, gy - 8.0, 32.0, 16.0),
            theme::TEXT_MUTED,
            TXT_RIGHT_CENTER,
        );
    }

    // Override threshold lines (CPU 90°C, GPU 84°C)
    c.draw_dashed_hline(
        plot.x + 2.0,
        plot.right() - 2.0,
        map_y(CPU_OVERRIDE_C as f32),
        theme::DANGER,
    );
    c.draw_dashed_hline(
        plot.x + 2.0,
        plot.right() - 2.0,
        map_y(GPU_OVERRIDE_C as f32),
        theme::WARNING,
    );

    let count = state.temp_history.len();
    if count >= 2 {
        let step_x = plot.w / (count - 1) as f32;
        let mut prev_cpu: Option<(f32, f32)> = None;
        let mut prev_gpu: Option<(f32, f32)> = None;
        for (i, sample) in state.temp_history.iter().enumerate() {
            let x = plot.x + i as f32 * step_x;
            if let Some(t) = sample.cpu_c {
                let pt = (x, map_y(t as f32));
                if let Some(p0) = prev_cpu {
                    c.draw_segment(p0, pt, 2.2, theme::ACCENT);
                }
                prev_cpu = Some(pt);
            }
            if let Some(t) = sample.gpu_c {
                let pt = (x, map_y(t as f32));
                if let Some(p0) = prev_gpu {
                    c.draw_segment(p0, pt, 2.0, theme::SUCCESS);
                }
                prev_gpu = Some(pt);
            }
        }
        if let Some((lx, ly)) = prev_cpu {
            c.fill_circle(lx, ly, 3.8, theme::ACCENT);
        }
        if let Some((lx, ly)) = prev_gpu {
            c.fill_circle(lx, ly, 3.8, theme::SUCCESS);
        }
    }
}

fn draw_fans_page(
    c: &mut Canvas<'_>,
    fonts: &FontSet,
    state: &AppState,
    p: &FansPageLayout,
    hovered: Option<&ActionId>,
) {
    let s = i18n::strings(state.lang());

    // Thermal override status banner (always visible on Fans page!)
    let ov = state.thermal_override_active();
    let (ov_bg, ov_border, ov_fg) = if ov {
        (theme::DANGER_BG, theme::DANGER, theme::DANGER)
    } else {
        (theme::CARD, theme::BORDER, theme::TEXT_MUTED)
    };
    c.fill_rounded(p.override_banner, 8.0, ov_bg);
    c.stroke_rounded(p.override_banner, 8.0, ov_border, 1.0);
    if ov {
        c.draw_text(
            s.override_active_title,
            fonts.body_bold,
            Rect::new(
                p.override_banner.x + 14.0,
                p.override_banner.y + 8.0,
                p.override_banner.w - 28.0,
                20.0,
            ),
            ov_fg,
            TXT_LEFT_CENTER,
        );
        c.draw_text(
            s.override_active_body,
            fonts.small,
            Rect::new(
                p.override_banner.x + 14.0,
                p.override_banner.y + 30.0,
                p.override_banner.w - 28.0,
                20.0,
            ),
            theme::TEXT,
            TXT_LEFT_CENTER,
        );
    } else {
        c.fill_circle(
            p.override_banner.x + 16.0,
            p.override_banner.y + p.override_banner.h * 0.5,
            4.0,
            theme::SUCCESS,
        );
        c.draw_text(
            s.override_standby_note,
            fonts.small,
            Rect::new(
                p.override_banner.x + 28.0,
                p.override_banner.y,
                p.override_banner.w - 40.0,
                p.override_banner.h,
            ),
            ov_fg,
            TXT_LEFT_CENTER,
        );
    }

    if let Some(banner) = &p.locked_banner {
        draw_banner(c, fonts, banner, hovered);
    }

    let card = p.main_card;
    c.fill_rounded(card, 10.0, theme::CARD);
    c.stroke_rounded(card, 10.0, theme::BORDER, 1.0);
    c.draw_text(
        s.section_fan_control,
        fonts.section,
        Rect::new(card.x + 16.0, card.y + 12.0, 260.0, 24.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );

    if state.settings.swap_fans {
        let bw = c.measure_text_dip(s.fan_swapped_badge, fonts.badge) + 18.0;
        let br = Rect::new(card.x + 220.0, card.y + 13.0, bw, 22.0);
        c.fill_rounded(br, 5.0, theme::ACCENT_BG);
        c.draw_text(
            s.fan_swapped_badge,
            fonts.badge,
            br,
            theme::ACCENT,
            TXT_CENTER,
        );
    }

    for btn in &p.mode_buttons {
        draw_button(c, fonts, btn, hovered);
    }
    draw_button(c, fonts, &p.link_btn, hovered);
    draw_button(c, fonts, &p.swap_btn, hovered);

    // Live Left / Right fan readout cards
    for (visual, &r) in p.fan_readout_rects.iter().enumerate() {
        let focused = state.focused_fan == Some(visual);
        c.fill_rounded(r, 8.0, theme::BG);
        c.stroke_rounded(
            r,
            8.0,
            if ov {
                theme::DANGER
            } else if focused {
                theme::ACCENT
            } else {
                theme::BORDER
            },
            if focused || ov { 1.5 } else { 1.0 },
        );
        let title = if visual == 0 {
            s.fan_left_title
        } else {
            s.fan_right_title
        };
        let hw_idx = state.visual_to_hw_fan(visual);
        let role = if hw_idx == 0 { "CPU" } else { "GPU" };
        c.draw_text(
            &format!("{title}  ·  {role}  ·  FW #{hw_idx}"),
            fonts.small_bold,
            Rect::new(r.x + 14.0, r.y + 8.0, r.w - 140.0, 18.0),
            theme::TEXT_MUTED,
            TXT_LEFT_CENTER,
        );
        c.draw_text(
            &state.format_fan_visual(visual),
            fonts.metric_value,
            Rect::new(r.x + 14.0, r.y + 26.0, r.w - 28.0, 24.0),
            if ov { theme::DANGER } else { theme::ACCENT },
            TXT_LEFT_CENTER,
        );
    }

    let hint_y = p.fan_readout_rects[0].bottom() + 4.0;
    c.draw_text(
        s.fan_orientation_hint,
        fonts.badge,
        Rect::new(card.x + 16.0, hint_y, card.w - 32.0, 18.0),
        theme::TEXT_MUTED,
        TXT_LEFT_CENTER,
    );

    if let Some(desc_r) = p.mode_desc_rect {
        c.fill_rounded(desc_r, 8.0, theme::BG);
        c.stroke_rounded(desc_r, 8.0, theme::BORDER, 1.0);
        let txt = match state.fan_mode_tab {
            FanModeTab::Max => s.fan_max_desc,
            _ => s.fan_auto_desc,
        };
        c.draw_text(
            txt,
            fonts.body_wrap,
            Rect::new(desc_r.x + 14.0, desc_r.y + 12.0, desc_r.w - 28.0, 28.0),
            theme::TEXT_MUTED,
            TXT_WRAP,
        );
    }

    if let Some(panels) = &p.manual_panels {
        for panel in panels {
            c.fill_rounded(panel.card, 8.0, theme::BG);
            c.stroke_rounded(panel.card, 8.0, theme::BORDER, 1.0);
            let title = if panel.visual_fan == 0 {
                s.fan_left_title
            } else {
                s.fan_right_title
            };
            let target_rpm = state.manual_rpm_for_visual(panel.visual_fan);
            c.draw_text(
                title,
                fonts.body_bold,
                Rect::new(panel.card.x + 14.0, panel.card.y + 10.0, 180.0, 22.0),
                theme::TEXT,
                TXT_LEFT_CENTER,
            );
            c.draw_text(
                &format!("{target_rpm} RPM"),
                fonts.body_bold,
                Rect::new(panel.card.right() - 124.0, panel.card.y + 10.0, 110.0, 22.0),
                theme::ACCENT,
                TXT_RIGHT_CENTER,
            );
            draw_slider(c, &panel.slider);
            draw_button(c, fonts, &panel.dec_btn, hovered);
            draw_button(c, fonts, &panel.inc_btn, hovered);
            draw_text_input(c, fonts, &panel.input);
        }
        if let Some(apply_btn) = &p.manual_apply_btn {
            c.draw_text(
                s.fan_rpm_range_hint,
                fonts.small,
                Rect::new(
                    card.x + 16.0,
                    apply_btn.rect.y,
                    apply_btn.rect.x - (card.x + 26.0),
                    apply_btn.rect.h,
                ),
                theme::TEXT_MUTED,
                TXT_LEFT_CENTER,
            );
            draw_button(c, fonts, apply_btn, hovered);
        }
    }

    if let Some(panels) = &p.curve_panels {
        for panel in panels {
            draw_curve_panel(c, fonts, state, panel, hovered);
        }
        if let Some(apply_btn) = &p.curve_apply_btn {
            c.draw_text(
                s.fan_curve_hint,
                fonts.small,
                Rect::new(
                    card.x + 16.0,
                    apply_btn.rect.y,
                    apply_btn.rect.x - (card.x + 26.0),
                    apply_btn.rect.h,
                ),
                theme::TEXT_MUTED,
                TXT_LEFT_CENTER,
            );
            draw_button(c, fonts, apply_btn, hovered);
        }
    }
}

fn draw_curve_panel(
    c: &mut Canvas<'_>,
    fonts: &FontSet,
    state: &AppState,
    panel: &CurveFanPanel,
    hovered: Option<&ActionId>,
) {
    let s = i18n::strings(state.lang());
    c.fill_rounded(panel.card, 8.0, theme::BG);
    c.stroke_rounded(panel.card, 8.0, theme::BORDER, 1.0);

    let title = if panel.visual_fan == 0 {
        s.fan_left_title
    } else {
        s.fan_right_title
    };
    let pts = state.curve_for_visual(panel.visual_fan);
    let sel_idx = state.selected_curve_idx_for_visual(panel.visual_fan);

    c.draw_text(
        &format!("{} — {}", title, s.fan_curve_title),
        fonts.small_bold,
        Rect::new(panel.card.x + 12.0, panel.card.y + 8.0, 210.0, 20.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    if let Some(pt) = pts.get(sel_idx) {
        c.draw_text(
            &format!("{}: {}°C → {} RPM", s.fan_curve_selected, pt.temp_c, pt.rpm),
            fonts.badge,
            Rect::new(panel.card.right() - 210.0, panel.card.y + 8.0, 198.0, 20.0),
            theme::ACCENT,
            TXT_RIGHT_CENTER,
        );
    }

    let plot = panel.plot;
    c.fill_rounded(plot, 6.0, theme::CARD);
    c.stroke_rounded(plot, 6.0, theme::BORDER, 1.0);

    // Red thermal override zone (>= 90°C)
    let (ov_x, _) = panel.point_to_dip(CPU_OVERRIDE_C, MIN_MANUAL_RPM);
    c.fill_rect(
        Rect::new(
            ov_x,
            plot.y + 1.0,
            (plot.right() - ov_x - 1.0).max(0.0),
            plot.h - 2.0,
        ),
        Color::rgba(0xF87171, 0.12),
    );
    c.draw_dashed_vline(ov_x, plot.y + 1.0, plot.bottom() - 1.0, theme::DANGER);

    // Horizontal gridlines (RPM)
    for &rpm in &[2000u32, 3000, 4000, 5000, 6000] {
        let (_, gy) = panel.point_to_dip(CURVE_TEMP_MIN as u32, rpm);
        c.draw_hline(plot.x + 1.0, plot.right() - 1.0, gy, theme::BORDER);
        c.draw_text(
            &format!("{}k", rpm / 1000),
            fonts.badge,
            Rect::new(plot.x - 38.0, gy - 7.0, 34.0, 14.0),
            theme::TEXT_MUTED,
            TXT_RIGHT_CENTER,
        );
    }

    // Vertical gridlines (Temp)
    for &t in &[40u32, 60, 80, 100] {
        let (gx, _) = panel.point_to_dip(t, MIN_MANUAL_RPM);
        c.fill_rect(
            Rect::new(gx, plot.y + 1.0, 1.0, plot.h - 2.0),
            theme::BORDER,
        );
        c.draw_text(
            &format!("{t}°"),
            fonts.badge,
            Rect::new(gx - 16.0, plot.bottom() + 2.0, 32.0, 14.0),
            theme::TEXT_MUTED,
            TXT_CENTER,
        );
    }

    // Live temperature marker
    if let Some(hot_t) = state.hot_temp_c() {
        let clamped_t = (hot_t as f32).clamp(CURVE_TEMP_MIN, CURVE_TEMP_MAX) as u32;
        let (lx, _) = panel.point_to_dip(clamped_t, MIN_MANUAL_RPM);
        c.draw_dashed_vline(lx, plot.y + 1.0, plot.bottom() - 1.0, theme::SUCCESS);
    }

    // Curve polyline
    for w in pts.windows(2) {
        let a = panel.point_to_dip(w[0].temp_c, w[0].rpm);
        let b = panel.point_to_dip(w[1].temp_c, w[1].rpm);
        c.draw_segment(a, b, 2.4, theme::ACCENT);
    }

    // Draggable control points
    for (idx, pt) in pts.iter().enumerate() {
        let (gx, gy) = panel.point_to_dip(pt.temp_c, pt.rpm);
        let is_sel = idx == sel_idx;
        c.fill_circle(gx, gy, if is_sel { 7.0 } else { 5.5 }, theme::BG);
        c.fill_circle(
            gx,
            gy,
            if is_sel { 5.5 } else { 4.2 },
            if is_sel { theme::ACCENT } else { theme::TEXT },
        );
    }

    draw_button(c, fonts, &panel.add_btn, hovered);
    draw_button(c, fonts, &panel.del_btn, hovered);
    draw_button(c, fonts, &panel.reset_btn, hovered);
}

fn draw_profiles_page(
    c: &mut Canvas<'_>,
    fonts: &FontSet,
    state: &AppState,
    p: &ProfilesPageLayout,
    hovered: Option<&ActionId>,
) {
    let s = i18n::strings(state.lang());
    if let Some(banner) = &p.locked_banner {
        draw_banner(c, fonts, banner, hovered);
    }

    let pc = p.profiles_card;
    c.fill_rounded(pc, 10.0, theme::CARD);
    c.stroke_rounded(pc, 10.0, theme::BORDER, 1.0);
    c.draw_text(
        s.section_profiles,
        fonts.section,
        Rect::new(pc.x + 16.0, pc.y + 12.0, pc.w - 32.0, 22.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    c.draw_text(
        s.profiles_subtitle,
        fonts.small,
        Rect::new(pc.x + 16.0, pc.y + 34.0, pc.w - 32.0, 18.0),
        theme::TEXT_MUTED,
        TXT_LEFT_CENTER,
    );

    for item in &p.cards {
        c.fill_rounded(item.rect, 8.0, theme::BG);
        c.stroke_rounded(
            item.rect,
            8.0,
            if item.is_active {
                theme::ACCENT
            } else {
                theme::BORDER
            },
            if item.is_active { 1.5 } else { 1.0 },
        );

        let badge_lbl = if item.is_builtin {
            s.profile_builtin_badge
        } else {
            s.profile_custom_badge
        };
        let bw = c.measure_text_dip(badge_lbl, fonts.badge) + 14.0;
        let br = Rect::new(item.rect.right() - 12.0 - bw, item.rect.y + 10.0, bw, 18.0);
        c.fill_rounded(
            br,
            4.0,
            if item.is_builtin {
                theme::SURFACE
            } else {
                theme::ACCENT_BG
            },
        );
        c.draw_text(
            badge_lbl,
            fonts.badge,
            br,
            if item.is_builtin {
                theme::TEXT_MUTED
            } else {
                theme::ACCENT
            },
            TXT_CENTER,
        );

        c.draw_text(
            &item.display_name,
            fonts.body_bold,
            Rect::new(
                item.rect.x + 12.0,
                item.rect.y + 8.0,
                br.x - item.rect.x - 18.0,
                22.0,
            ),
            theme::TEXT,
            TXT_LEFT_CENTER,
        );
        c.draw_text(
            &item.description,
            fonts.small,
            Rect::new(
                item.rect.x + 12.0,
                item.rect.y + 32.0,
                item.rect.w - 24.0,
                20.0,
            ),
            theme::TEXT_MUTED,
            TXT_LEFT_CENTER,
        );
        draw_button(c, fonts, &item.apply_btn, hovered);
        draw_button(c, fonts, &item.export_btn, hovered);
        if let Some(del) = &item.delete_btn {
            draw_button(c, fonts, del, hovered);
        }
    }

    c.draw_text(
        s.profile_save_title,
        fonts.small_bold,
        Rect::new(pc.x + 16.0, p.save_row_y, pc.w - 32.0, 20.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    draw_text_input(c, fonts, &p.name_input);
    draw_button(c, fonts, &p.save_btn, hovered);
    draw_button(c, fonts, &p.import_btn, hovered);

    // AC / Battery auto-switch card
    let pw = p.power_card;
    c.fill_rounded(pw, 10.0, theme::CARD);
    c.stroke_rounded(pw, 10.0, theme::BORDER, 1.0);
    c.draw_text(
        s.section_power_autoswitch,
        fonts.section,
        Rect::new(pw.x + 16.0, pw.y + 14.0, 420.0, 24.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );

    let pwr_str = match state.power_source {
        PowerSource::Ac => format!("{}: {}", s.power_source_label, s.power_ac),
        PowerSource::Battery(Some(pct)) => {
            format!("{}: {} ({pct}%)", s.power_source_label, s.power_battery)
        }
        PowerSource::Battery(None) => format!("{}: {}", s.power_source_label, s.power_battery),
        PowerSource::Unknown => format!("{}: {}", s.power_source_label, s.power_unknown),
    };
    let pw_w = c.measure_text_dip(&pwr_str, fonts.badge) + 18.0;
    let pw_pill = Rect::new(
        p.power_toggle_btn.rect.x - 10.0 - pw_w,
        pw.y + 18.0,
        pw_w,
        22.0,
    );
    c.fill_rounded(pw_pill, 5.0, theme::SURFACE);
    c.draw_text(&pwr_str, fonts.badge, pw_pill, theme::ACCENT, TXT_CENTER);

    draw_button(c, fonts, &p.power_toggle_btn, hovered);

    c.draw_text(
        s.power_on_ac_label,
        fonts.small_bold,
        Rect::new(pw.x + 16.0, p.ac_profile_btn.rect.y, 150.0, 30.0),
        theme::TEXT_MUTED,
        TXT_LEFT_CENTER,
    );
    draw_button(c, fonts, &p.ac_profile_btn, hovered);

    c.draw_text(
        s.power_on_battery_label,
        fonts.small_bold,
        Rect::new(
            p.battery_profile_btn.rect.x - 156.0,
            p.battery_profile_btn.rect.y,
            150.0,
            30.0,
        ),
        theme::TEXT_MUTED,
        TXT_LEFT_CENTER,
    );
    draw_button(c, fonts, &p.battery_profile_btn, hovered);
}

fn draw_keyboard_page(
    c: &mut Canvas<'_>,
    fonts: &FontSet,
    state: &AppState,
    p: &KeyboardPageLayout,
    hovered: Option<&ActionId>,
) {
    let s = i18n::strings(state.lang());
    if let Some(banner) = &p.locked_banner {
        draw_banner(c, fonts, banner, hovered);
    }

    let card = p.card;
    c.fill_rounded(card, 10.0, theme::CARD);
    c.stroke_rounded(card, 10.0, theme::BORDER, 1.0);
    c.draw_text(
        s.section_keyboard,
        fonts.section,
        Rect::new(card.x + 16.0, card.y + 12.0, card.w - 32.0, 24.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );

    c.draw_text(
        s.kb_type_label,
        fonts.body_bold,
        Rect::new(card.x + 16.0, p.type_buttons[0].rect.y, 146.0, 28.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    for btn in &p.type_buttons {
        draw_button(c, fonts, btn, hovered);
    }

    c.draw_text(
        s.kb_power_label,
        fonts.body_bold,
        Rect::new(card.x + 16.0, p.on_btn.rect.y, 146.0, 30.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    draw_button(c, fonts, &p.on_btn, hovered);
    draw_button(c, fonts, &p.off_btn, hovered);
    draw_button(c, fonts, &p.apply_btn, hovered);

    // 4-zone preview bar (only for 4-Zone RGB keyboard type)
    if let Some(all_btn) = &p.all_zones_btn {
        draw_button(c, fonts, all_btn, hovered);
    }
    for z in &p.zone_tiles {
        let zone_col = if state.kb_draft.on {
            Color {
                r: z.rgb[0] as f32 / 255.0,
                g: z.rgb[1] as f32 / 255.0,
                b: z.rgb[2] as f32 / 255.0,
                a: 1.0,
            }
        } else {
            theme::SURFACE_DISABLED
        };
        c.fill_rounded(z.rect, 8.0, theme::BG);
        c.stroke_rounded(
            z.rect,
            8.0,
            if z.selected {
                theme::ACCENT
            } else {
                theme::BORDER
            },
            if z.selected { 1.6 } else { 1.0 },
        );
        // Color bar inside zone tile
        let bar = Rect::new(z.rect.x + 8.0, z.rect.y + 8.0, z.rect.w - 16.0, 18.0);
        c.fill_rounded(bar, 4.0, zone_col);
        c.draw_text(
            &format!("{} {}", s.kb_zone_prefix, z.zone_idx + 1),
            fonts.small_bold,
            Rect::new(z.rect.x + 6.0, z.rect.y + 30.0, z.rect.w - 12.0, 20.0),
            theme::TEXT,
            TXT_CENTER,
        );
    }

    if let Some(hint_r) = p.single_white_hint_rect {
        c.fill_rounded(hint_r, 8.0, theme::BG);
        c.stroke_rounded(hint_r, 8.0, theme::BORDER, 1.0);
        c.draw_text(
            s.kb_single_white_hint,
            fonts.small,
            Rect::new(hint_r.x + 14.0, hint_r.y + 10.0, hint_r.w - 28.0, 28.0),
            theme::TEXT_MUTED,
            TXT_LEFT_CENTER,
        );
    }

    // RGB Sliders & preview swatch (hidden in SingleWhite mode)
    if let (Some(sliders), Some(swatch)) = (&p.rgb_sliders, p.preview_swatch) {
        let rgb = state.kb_active_rgb();
        let rows = [
            ("R", rgb[0], &sliders[0]),
            ("G", rgb[1], &sliders[1]),
            ("B", rgb[2], &sliders[2]),
        ];
        for (lbl, val, sl) in rows {
            c.draw_text(
                lbl,
                fonts.body_bold,
                Rect::new(card.x + 16.0, sl.rect.y, 26.0, 26.0),
                sl.accent,
                TXT_LEFT_CENTER,
            );
            draw_slider(c, sl);
            c.draw_text(
                &format!("{val}"),
                fonts.small_bold,
                Rect::new(sl.track.right() + 12.0, sl.rect.y, 38.0, 26.0),
                theme::TEXT,
                TXT_RIGHT_CENTER,
            );
        }

        let active_col = if state.kb_draft.on {
            Color {
                r: rgb[0] as f32 / 255.0,
                g: rgb[1] as f32 / 255.0,
                b: rgb[2] as f32 / 255.0,
                a: 1.0,
            }
        } else {
            theme::SURFACE_DISABLED
        };
        c.fill_rounded(swatch, 8.0, theme::BG);
        c.stroke_rounded(swatch, 8.0, theme::BORDER, 1.0);
        c.fill_rounded(
            Rect::new(swatch.x + 8.0, swatch.y + 8.0, swatch.w - 16.0, 50.0),
            6.0,
            active_col,
        );
        c.draw_text(
            &format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]),
            fonts.small_bold,
            Rect::new(swatch.x, swatch.y + 62.0, swatch.w, 24.0),
            theme::TEXT,
            TXT_CENTER,
        );
    }

    // Presets
    if let Some(first_sw) = p.color_swatches.first() {
        c.draw_text(
            s.kb_color_presets,
            fonts.small_bold,
            Rect::new(card.x + 16.0, first_sw.rect.y - 22.0, 240.0, 18.0),
            theme::TEXT_MUTED,
            TXT_LEFT_CENTER,
        );
    }
    for sw in &p.color_swatches {
        let col = Color {
            r: sw.rgb[0] as f32 / 255.0,
            g: sw.rgb[1] as f32 / 255.0,
            b: sw.rgb[2] as f32 / 255.0,
            a: if sw.enabled { 1.0 } else { 0.35 },
        };
        c.fill_rounded(sw.rect, 6.0, col);
        let is_hover = hovered == Some(&ActionId::KeyboardColorPreset(sw.index));
        c.stroke_rounded(
            sw.rect,
            6.0,
            if is_hover { theme::TEXT } else { theme::BORDER },
            if is_hover { 1.5 } else { 1.0 },
        );
    }

    if let Some(first_th) = p.theme_buttons.first() {
        c.draw_text(
            s.kb_theme_presets,
            fonts.small_bold,
            Rect::new(card.x + 16.0, first_th.rect.y - 22.0, 240.0, 18.0),
            theme::TEXT_MUTED,
            TXT_LEFT_CENTER,
        );
    }
    for btn in &p.theme_buttons {
        draw_button(c, fonts, btn, hovered);
    }
}

fn draw_gpu_page(
    c: &mut Canvas<'_>,
    fonts: &FontSet,
    state: &AppState,
    p: &GpuPageLayout,
    hovered: Option<&ActionId>,
) {
    let s = i18n::strings(state.lang());
    for tile in &p.tiles {
        draw_metric_tile(c, fonts, tile);
    }

    // GPU Power card
    c.fill_rounded(p.power_card, 10.0, theme::CARD);
    c.stroke_rounded(p.power_card, 10.0, theme::BORDER, 1.0);
    c.draw_text(
        s.section_gpu_power,
        fonts.section,
        Rect::new(
            p.power_card.x + 16.0,
            p.power_card.y + 12.0,
            p.power_card.w - 32.0,
            22.0,
        ),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    c.draw_text(
        s.gpu_power_desc,
        fonts.small,
        Rect::new(
            p.power_card.x + 16.0,
            p.power_card.y + 33.0,
            p.power_card.w - 32.0,
            18.0,
        ),
        theme::TEXT_MUTED,
        TXT_LEFT_CENTER,
    );
    if let Some(banner) = &p.power_locked_banner {
        draw_banner(c, fonts, banner, hovered);
    }
    for opt in &p.power_options {
        draw_option_card(c, fonts, opt, hovered);
    }

    // MUX Switch card
    c.fill_rounded(p.mux_card, 10.0, theme::CARD);
    c.stroke_rounded(p.mux_card, 10.0, theme::BORDER, 1.0);
    c.draw_text(
        s.section_mux,
        fonts.section,
        Rect::new(
            p.mux_card.x + 16.0,
            p.mux_card.y + 12.0,
            p.mux_card.w - 32.0,
            24.0,
        ),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    if let Some(banner) = &p.mux_locked_banner {
        draw_banner(c, fonts, banner, hovered);
    }
    c.fill_rounded(p.mux_warning_rect, 6.0, theme::WARNING_BG);
    c.stroke_rounded(p.mux_warning_rect, 6.0, theme::WARNING, 1.0);
    c.draw_text(
        s.mux_reboot_warning,
        fonts.small_bold,
        Rect::new(
            p.mux_warning_rect.x + 12.0,
            p.mux_warning_rect.y,
            p.mux_warning_rect.w - 24.0,
            p.mux_warning_rect.h,
        ),
        theme::WARNING,
        TXT_LEFT_CENTER,
    );
    for opt in &p.mux_options {
        draw_option_card(c, fonts, opt, hovered);
    }
}

fn draw_option_card(
    c: &mut Canvas<'_>,
    fonts: &FontSet,
    opt: &crate::layout::OptionCardItem,
    hovered: Option<&ActionId>,
) {
    let is_hover = opt.enabled && hovered == Some(&opt.action);
    let (bg, border, title_fg) = if opt.active {
        (theme::ACCENT_BG, theme::ACCENT, theme::ACCENT)
    } else if !opt.enabled {
        (theme::SURFACE_DISABLED, theme::BORDER, theme::TEXT_DISABLED)
    } else if is_hover {
        (theme::SURFACE_HOVER, theme::BORDER_STRONG, theme::TEXT)
    } else {
        (theme::BG, theme::BORDER, theme::TEXT)
    };
    c.fill_rounded(opt.rect, 8.0, bg);
    c.stroke_rounded(opt.rect, 8.0, border, if opt.active { 1.6 } else { 1.0 });
    c.draw_text(
        &opt.title,
        fonts.body_bold,
        Rect::new(
            opt.rect.x + 12.0,
            opt.rect.y + 10.0,
            opt.rect.w - 24.0,
            22.0,
        ),
        title_fg,
        TXT_LEFT_CENTER,
    );
    c.draw_text(
        &opt.desc,
        fonts.small,
        Rect::new(
            opt.rect.x + 12.0,
            opt.rect.y + 34.0,
            opt.rect.w - 24.0,
            opt.rect.h - 42.0,
        ),
        if opt.enabled {
            theme::TEXT_MUTED
        } else {
            theme::TEXT_DISABLED
        },
        TXT_WRAP,
    );
}

fn draw_unbloat_page(
    c: &mut Canvas<'_>,
    fonts: &FontSet,
    state: &AppState,
    p: &UnbloatPageLayout,
    hovered: Option<&ActionId>,
) {
    let s = i18n::strings(state.lang());
    let card = p.unbloat_card;
    c.fill_rounded(card, 10.0, theme::CARD);
    c.stroke_rounded(card, 10.0, theme::BORDER, 1.0);

    let title_w = (p.disable_rec_btn.rect.x - (card.x + 16.0) - 12.0).max(160.0);
    c.draw_text(
        s.section_unbloat,
        fonts.section,
        Rect::new(card.x + 16.0, p.unbloat_header_y, title_w, 30.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );

    draw_button(c, fonts, &p.disable_rec_btn, hovered);
    draw_button(c, fonts, &p.rollback_btn, hovered);

    let saved_mb = state.saved_ram_mb();
    let active_mb = state.active_ram_mb();

    let saved_text = format!("{}: {:.1} MB", s.ram_saved_label, saved_mb);
    let saved_pill = Rect::new(card.x + 16.0, p.ram_pills_y, 200.0, 24.0);
    let saved_positive = saved_mb > 0.05;
    c.fill_rounded(
        saved_pill,
        6.0,
        if saved_positive {
            theme::SUCCESS_BG
        } else {
            theme::BG
        },
    );
    c.stroke_rounded(
        saved_pill,
        6.0,
        if saved_positive {
            theme::SUCCESS
        } else {
            theme::BORDER
        },
        1.0,
    );
    c.draw_text(
        &saved_text,
        fonts.small_bold,
        Rect::new(
            saved_pill.x + 10.0,
            saved_pill.y,
            saved_pill.w - 20.0,
            saved_pill.h,
        ),
        if saved_positive {
            theme::SUCCESS
        } else {
            theme::TEXT_MUTED
        },
        TXT_LEFT_CENTER,
    );

    let active_text = format!("{}: {:.1} MB", s.ram_active_label, active_mb);
    let active_pill = Rect::new(saved_pill.right() + 10.0, p.ram_pills_y, 200.0, 24.0);
    c.fill_rounded(active_pill, 6.0, theme::BG);
    c.stroke_rounded(active_pill, 6.0, theme::BORDER, 1.0);
    c.draw_text(
        &active_text,
        fonts.small_bold,
        Rect::new(
            active_pill.x + 10.0,
            active_pill.y,
            active_pill.w - 20.0,
            active_pill.h,
        ),
        theme::TEXT_MUTED,
        TXT_LEFT_CENTER,
    );

    for row in &p.service_rows {
        c.fill_rounded(row.rect, 8.0, theme::BG);
        c.stroke_rounded(row.rect, 8.0, theme::BORDER, 1.0);

        let left_x = row.rect.x + 12.0;
        let ram_w = 78.0;
        let ram_rect = Rect::new(
            row.action_btn.rect.x - 14.0 - ram_w,
            row.rect.y,
            ram_w,
            row.rect.h,
        );
        let text_max_w = (ram_rect.x - 10.0 - left_x).max(160.0);

        let name_w = (c.measure_text_dip(row.view.catalog.name, fonts.body_bold) + 4.0)
            .min(text_max_w - 140.0);
        c.draw_text(
            row.view.catalog.name,
            fonts.body_bold,
            Rect::new(left_x, row.rect.y + 6.0, name_w, 20.0),
            theme::TEXT,
            TXT_LEFT_CENTER,
        );

        let (adv_fg, adv_bg) = match row.view.catalog.advice {
            Advice::Disable => (theme::ACCENT, theme::ACCENT_BG),
            Advice::Optional => (theme::TEXT_MUTED, theme::SURFACE),
        };
        let adv_label = i18n::advice_label(row.view.catalog.advice, state.lang());
        let adv_w = c.measure_text_dip(adv_label, fonts.badge) + 16.0;
        let adv_rect = Rect::new(left_x + name_w + 8.0, row.rect.y + 7.0, adv_w, 18.0);
        c.fill_rounded(adv_rect, 4.0, adv_bg);
        c.draw_text(adv_label, fonts.badge, adv_rect, adv_fg, TXT_CENTER);

        if let Some(live) = &row.view.live {
            let (st_label, st_fg, st_bg) = if !live.installed {
                (
                    s.svc_not_installed,
                    theme::TEXT_DISABLED,
                    theme::SURFACE_DISABLED,
                )
            } else if !live.verified {
                (s.svc_unverified, theme::DANGER, theme::DANGER_BG)
            } else if live.disabled {
                (s.svc_disabled, theme::SUCCESS, theme::SUCCESS_BG)
            } else if live.running {
                (s.svc_running, theme::WARNING, theme::WARNING_BG)
            } else {
                (s.svc_stopped, theme::TEXT_MUTED, theme::SURFACE)
            };
            let st_w = c.measure_text_dip(st_label, fonts.badge) + 16.0;
            let st_x = adv_rect.right() + 6.0;
            if st_x + st_w < ram_rect.x - 6.0 {
                let st_rect = Rect::new(st_x, row.rect.y + 7.0, st_w, 18.0);
                c.fill_rounded(st_rect, 4.0, st_bg);
                c.draw_text(st_label, fonts.badge, st_rect, st_fg, TXT_CENTER);
            }
        }

        let effect = i18n::service_effect(row.view.catalog, state.lang());
        c.draw_text(
            effect,
            fonts.small,
            Rect::new(left_x, row.rect.y + 28.0, text_max_w, 26.0),
            theme::TEXT_MUTED,
            TXT_WRAP,
        );

        let ram_color = match &row.view.live {
            Some(l) if l.ram_bytes > 0 => theme::TEXT,
            _ => theme::TEXT_MUTED,
        };
        c.draw_text(
            &row.ram_text,
            fonts.small_bold,
            ram_rect,
            ram_color,
            TXT_RIGHT_CENTER,
        );

        draw_button(c, fonts, &row.action_btn, hovered);
    }
}

fn draw_settings_page(
    c: &mut Canvas<'_>,
    fonts: &FontSet,
    state: &AppState,
    p: &SettingsPageLayout,
    hovered: Option<&ActionId>,
) {
    let s = i18n::strings(state.lang());
    let lbl_w = 236.0;

    // 1. Tray settings card
    let tc = p.tray_card;
    c.fill_rounded(tc, 10.0, theme::CARD);
    c.stroke_rounded(tc, 10.0, theme::BORDER, 1.0);
    c.draw_text(
        s.section_settings_tray,
        fonts.section,
        Rect::new(tc.x + 16.0, tc.y + 12.0, tc.w - 32.0, 24.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );

    c.draw_text(
        s.setting_tray_mode,
        fonts.small_bold,
        Rect::new(tc.x + 16.0, p.tray_single_btn.rect.y, lbl_w, 30.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    draw_button(c, fonts, &p.tray_single_btn, hovered);
    draw_button(c, fonts, &p.tray_two_btn, hovered);
    draw_button(c, fonts, &p.tray_two_temps_btn, hovered);

    if let (Some(s1l), Some(s1r), Some(s2l), Some(s2r)) = (
        &p.slot1_left_btn,
        &p.slot1_right_btn,
        &p.slot2_left_btn,
        &p.slot2_right_btn,
    ) {
        c.draw_text(
            s.setting_tray_slot1,
            fonts.small_bold,
            Rect::new(tc.x + 16.0, s1l.rect.y, lbl_w, 28.0),
            theme::TEXT_MUTED,
            TXT_LEFT_CENTER,
        );
        draw_button(c, fonts, s1l, hovered);
        draw_button(c, fonts, s1r, hovered);

        c.draw_text(
            s.setting_tray_slot2,
            fonts.small_bold,
            Rect::new(tc.x + 16.0, s2l.rect.y, lbl_w, 28.0),
            theme::TEXT_MUTED,
            TXT_LEFT_CENTER,
        );
        draw_button(c, fonts, s2l, hovered);
        draw_button(c, fonts, s2r, hovered);
    }

    c.draw_text(
        s.setting_tray_temp,
        fonts.small_bold,
        Rect::new(tc.x + 16.0, p.tray_temp_btns[0].rect.y, lbl_w, 28.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    for btn in &p.tray_temp_btns {
        draw_button(c, fonts, btn, hovered);
    }

    c.draw_text(
        s.setting_swap_fans,
        fonts.small_bold,
        Rect::new(tc.x + 16.0, p.swap_fans_btn.rect.y, lbl_w, 28.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    draw_button(c, fonts, &p.swap_fans_btn, hovered);
    c.draw_text(
        s.fan_orientation_hint,
        fonts.badge,
        Rect::new(
            p.swap_fans_btn.rect.right() + 12.0,
            p.swap_fans_btn.rect.y,
            tc.right() - (p.swap_fans_btn.rect.right() + 26.0),
            28.0,
        ),
        theme::TEXT_MUTED,
        TXT_LEFT_CENTER,
    );

    // Live Tray Preview box
    let pb = p.preview_box;
    c.fill_rounded(pb, 8.0, theme::BG);
    c.stroke_rounded(pb, 8.0, theme::BORDER, 1.0);
    c.draw_text(
        s.setting_tray_preview,
        fonts.small_bold,
        Rect::new(pb.x + 14.0, pb.y, 210.0, pb.h),
        theme::TEXT_MUTED,
        TXT_LEFT_CENTER,
    );

    let mut ix = pb.x + 250.0;
    let iy = pb.y + (pb.h - 32.0) * 0.5;
    let ov = state.thermal_override_active();
    match state.settings.tray_mode {
        TrayMode::SingleLogo => {
            let px = icon::render_v_icon_bgra(32, 32);
            c.blit_bgra(Rect::new(ix, iy, 32.0, 32.0), &px, 32, 32);
            ix += 44.0;
        }
        TrayMode::TwoFans => {
            for fan_slot in [state.settings.tray_slot1_fan, state.settings.tray_slot2_fan] {
                let rpm = state.visual_fan_rpm(fan_slot);
                let px = icon::render_fan_icon_bgra(32, 32, rpm, fan_slot == 1, ov);
                c.blit_bgra(Rect::new(ix, iy, 32.0, 32.0), &px, 32, 32);
                ix += 42.0;
            }
        }
        TrayMode::TwoTemps => {
            let cpu = state.status.as_ref().and_then(|st| st.cpu_temp_c);
            let px_cpu = icon::render_temp_icon_bgra(32, 32, cpu, false);
            c.blit_bgra(Rect::new(ix, iy, 32.0, 32.0), &px_cpu, 32, 32);
            ix += 42.0;

            let gpu = state.status.as_ref().and_then(|st| st.gpu_temp_c);
            let px_gpu = icon::render_temp_icon_bgra(32, 32, gpu, true);
            c.blit_bgra(Rect::new(ix, iy, 32.0, 32.0), &px_gpu, 32, 32);
            ix += 42.0;
        }
    }
    if state.settings.tray_mode != TrayMode::TwoTemps {
        match state.settings.tray_temp_display {
            TrayTempDisplay::Off => {}
            TrayTempDisplay::Cpu => {
                let temp = state.status.as_ref().and_then(|st| st.cpu_temp_c);
                let px = icon::render_temp_icon_bgra(32, 32, temp, false);
                c.blit_bgra(Rect::new(ix, iy, 32.0, 32.0), &px, 32, 32);
            }
            TrayTempDisplay::Gpu => {
                let temp = state.status.as_ref().and_then(|st| st.gpu_temp_c);
                let px = icon::render_temp_icon_bgra(32, 32, temp, true);
                c.blit_bgra(Rect::new(ix, iy, 32.0, 32.0), &px, 32, 32);
            }
        }
    }

    // 2. General Settings Card
    let gc = p.general_card;
    c.fill_rounded(gc, 10.0, theme::CARD);
    c.stroke_rounded(gc, 10.0, theme::BORDER, 1.0);
    c.draw_text(
        s.section_settings_general,
        fonts.section,
        Rect::new(gc.x + 16.0, gc.y + 12.0, gc.w - 32.0, 24.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );

    c.draw_text(
        s.setting_language,
        fonts.small_bold,
        Rect::new(gc.x + 16.0, p.languages[0].rect.y, lbl_w, 28.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    for btn in &p.languages {
        draw_button(c, fonts, btn, hovered);
    }

    c.draw_text(
        s.setting_startup,
        fonts.small_bold,
        Rect::new(gc.x + 16.0, p.startup_btn.rect.y, lbl_w, 28.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    draw_button(c, fonts, &p.startup_btn, hovered);
    c.draw_text(
        s.setting_startup_hint,
        fonts.badge,
        Rect::new(
            p.startup_btn.rect.right() + 12.0,
            p.startup_btn.rect.y,
            gc.right() - (p.startup_btn.rect.right() + 26.0),
            28.0,
        ),
        theme::TEXT_MUTED,
        TXT_LEFT_CENTER,
    );

    c.draw_text(
        s.setting_start_minimized,
        fonts.small_bold,
        Rect::new(gc.x + 16.0, p.start_min_btn.rect.y, lbl_w, 28.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    draw_button(c, fonts, &p.start_min_btn, hovered);

    c.draw_text(
        s.setting_close_behavior,
        fonts.small_bold,
        Rect::new(gc.x + 16.0, p.close_behavior_y, lbl_w, 28.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    c.draw_text(
        s.setting_close_tray,
        fonts.small_bold,
        Rect::new(p.start_min_btn.rect.x, p.close_behavior_y, 310.0, 28.0),
        theme::TEXT_MUTED,
        TXT_LEFT_CENTER,
    );

    c.draw_text(
        s.setting_omen_key,
        fonts.small_bold,
        Rect::new(gc.x + 16.0, p.omen_action_btns[0].rect.y, lbl_w, 28.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    for btn in &p.omen_action_btns {
        draw_button(c, fonts, btn, hovered);
    }
    if let (Some(inp), Some(browse)) = (&p.omen_target_input, &p.omen_browse_btn) {
        draw_text_input(c, fonts, inp);
        draw_button(c, fonts, browse, hovered);
    }

    // 3. About, Boards & Updates card
    let ac = p.about_card;
    c.fill_rounded(ac, 10.0, theme::CARD);
    c.stroke_rounded(ac, 10.0, theme::BORDER, 1.0);
    c.draw_text(
        &format!("{}  ·  v{}", s.section_settings_about, crate::update::CURRENT_VERSION),
        fonts.section,
        Rect::new(ac.x + 16.0, ac.y + 12.0, ac.w - 32.0, 24.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    c.draw_text(
        &format!(
            "{}: {:.1} MB  ·  {}: {}",
            s.setting_memory_label,
            state.process_ram_mb,
            s.setting_boards_label,
            vcontrol_core::board::count()
        ),
        fonts.small_bold,
        Rect::new(ac.x + 16.0, ac.y + 42.0, ac.w - 32.0, 22.0),
        theme::ACCENT,
        TXT_LEFT_CENTER,
    );
    c.draw_text(
        s.setting_update_auto,
        fonts.small_bold,
        Rect::new(ac.x + 16.0, p.update_auto_btn.rect.y, lbl_w, 28.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    draw_button(c, fonts, &p.update_auto_btn, hovered);
    draw_button(c, fonts, &p.check_updates_btn, hovered);
    if let Some(open_btn) = &p.open_release_btn {
        draw_button(c, fonts, open_btn, hovered);
    }
    let status_x = p
        .open_release_btn
        .as_ref()
        .map_or(p.check_updates_btn.rect.right(), |b| b.rect.right())
        + 12.0;
    let (upd_txt, upd_col) = match &state.update_state {
        crate::update::UpdateState::Idle => (String::new(), theme::TEXT_MUTED),
        crate::update::UpdateState::Checking => (s.update_checking.to_string(), theme::TEXT_MUTED),
        crate::update::UpdateState::UpToDate { latest } => (
            format!("{} ({})", s.update_up_to_date, latest),
            theme::SUCCESS,
        ),
        crate::update::UpdateState::Available { latest, .. } => (
            format!("{}: {}", s.update_available, latest),
            theme::ACCENT,
        ),
        crate::update::UpdateState::Failed(_) => (s.update_failed.to_string(), theme::TEXT_MUTED),
    };
    if !upd_txt.is_empty() {
        c.draw_text(
            &upd_txt,
            fonts.small_bold,
            Rect::new(
                status_x,
                p.check_updates_btn.rect.y,
                (ac.right() - status_x - 16.0).max(40.0),
                30.0,
            ),
            upd_col,
            TXT_LEFT_CENTER,
        );
    }
}

fn draw_metric_tile(c: &mut Canvas<'_>, fonts: &FontSet, tile: &crate::layout::MetricTile) {
    c.fill_rounded(tile.rect, 8.0, theme::BG);
    c.stroke_rounded(
        tile.rect,
        8.0,
        if tile.danger {
            theme::DANGER
        } else {
            theme::BORDER
        },
        1.0,
    );
    c.draw_text(
        &tile.label,
        fonts.metric_label,
        Rect::new(
            tile.rect.x + 12.0,
            tile.rect.y + 8.0,
            tile.rect.w - 24.0,
            16.0,
        ),
        theme::TEXT_MUTED,
        TXT_LEFT_TOP,
    );
    let val_col = if tile.danger {
        theme::DANGER
    } else if tile.accent {
        theme::ACCENT
    } else {
        theme::TEXT
    };
    c.draw_text(
        &tile.value,
        fonts.metric_value,
        Rect::new(
            tile.rect.x + 12.0,
            tile.rect.y + 26.0,
            tile.rect.w - 24.0,
            26.0,
        ),
        val_col,
        TXT_LEFT_TOP,
    );
}

fn draw_slider(c: &mut Canvas<'_>, sl: &SliderItem) {
    let t = sl.track;
    c.fill_rounded(t, t.h * 0.5, theme::SURFACE);
    let fill_w = (t.w * sl.value_01.clamp(0.0, 1.0)).max(t.h);
    let fill_col = if sl.enabled {
        sl.accent
    } else {
        theme::TEXT_DISABLED
    };
    c.fill_rounded(Rect::new(t.x, t.y, fill_w, t.h), t.h * 0.5, fill_col);
    let hx = t.x + t.w * sl.value_01.clamp(0.0, 1.0);
    let hy = t.y + t.h * 0.5;
    c.fill_circle(hx, hy, 8.0, theme::BG);
    c.fill_circle(hx, hy, 6.0, fill_col);
}

fn draw_text_input(c: &mut Canvas<'_>, fonts: &FontSet, inp: &TextInputItem) {
    c.fill_rounded(
        inp.rect,
        6.0,
        if inp.enabled {
            theme::CARD
        } else {
            theme::SURFACE_DISABLED
        },
    );
    c.stroke_rounded(
        inp.rect,
        6.0,
        if inp.focused {
            theme::ACCENT
        } else {
            theme::BORDER_STRONG
        },
        if inp.focused { 1.5 } else { 1.0 },
    );

    let (display, col) = if inp.text.is_empty() && !inp.focused {
        (inp.placeholder.as_str(), theme::TEXT_DISABLED)
    } else {
        (inp.text.as_str(), theme::TEXT)
    };
    let shown = if inp.focused {
        format!("{display}|")
    } else {
        display.to_string()
    };
    c.draw_text(
        &shown,
        fonts.button,
        Rect::new(inp.rect.x + 10.0, inp.rect.y, inp.rect.w - 20.0, inp.rect.h),
        if inp.enabled {
            col
        } else {
            theme::TEXT_DISABLED
        },
        TXT_LEFT_CENTER,
    );
}

fn draw_modal(
    c: &mut Canvas<'_>,
    fonts: &FontSet,
    layout: &UiLayout,
    modal: &ModalLayout,
    hovered: Option<&ActionId>,
) {
    c.fill_rect(
        Rect::new(0.0, 0.0, layout.viewport_w, layout.viewport_h),
        theme::SCRIM,
    );
    c.fill_rounded(modal.card, 12.0, theme::CARD);
    c.stroke_rounded(modal.card, 12.0, theme::BORDER_STRONG, 1.0);
    c.fill_rounded(
        Rect::new(
            modal.card.x + 18.0,
            modal.card.y + 1.0,
            modal.card.w - 36.0,
            3.0,
        ),
        1.5,
        if modal.is_danger_accent {
            theme::WARNING
        } else {
            theme::ACCENT
        },
    );

    let ix = modal.card.x + 20.0;
    let iw = modal.card.w - 40.0;
    let mut cy = modal.card.y + 18.0;

    c.draw_text(
        &modal.title,
        fonts.section,
        Rect::new(ix, cy, iw, 24.0),
        theme::TEXT,
        TXT_LEFT_CENTER,
    );
    cy += 30.0;

    c.draw_text(
        &modal.body,
        fonts.body_wrap,
        Rect::new(ix, cy, iw, 44.0),
        theme::TEXT_MUTED,
        TXT_WRAP,
    );
    cy += 48.0;

    for name in &modal.items {
        let pill = Rect::new(ix, cy, iw, 22.0);
        c.fill_rounded(pill, 5.0, theme::BG);
        c.fill_circle(ix + 10.0, cy + 11.0, 3.0, theme::ACCENT);
        c.draw_text(
            name,
            fonts.small_bold,
            Rect::new(ix + 20.0, cy, iw - 28.0, 22.0),
            theme::TEXT,
            TXT_LEFT_CENTER,
        );
        cy += 26.0;
    }

    if let Some(note) = &modal.note {
        cy += 6.0;
        c.draw_text(
            note,
            fonts.small,
            Rect::new(ix, cy, iw, 36.0),
            if modal.is_danger_accent {
                theme::WARNING
            } else {
                theme::SUCCESS
            },
            TXT_WRAP,
        );
    }

    draw_button(c, fonts, &modal.cancel_btn, hovered);
    draw_button(c, fonts, &modal.confirm_btn, hovered);
}

fn draw_scrollbar(c: &mut Canvas<'_>, layout: &UiLayout) {
    let vp = layout.content_viewport;
    let track_x = vp.right() - SCROLLBAR_W - 4.0;
    let track_y = vp.y + 6.0;
    let track_h = (vp.h - 12.0).max(20.0);

    let ratio = (vp.h / layout.content_height).clamp(0.15, 1.0);
    let thumb_h = (track_h * ratio).max(28.0);
    let progress = if layout.max_scroll > 0.0 {
        layout.scroll_y / layout.max_scroll
    } else {
        0.0
    };
    let thumb_y = track_y + (track_h - thumb_h) * progress;

    c.fill_rounded(
        Rect::new(track_x, thumb_y, SCROLLBAR_W, thumb_h),
        SCROLLBAR_W * 0.5,
        theme::BORDER_STRONG,
    );
}

#[allow(dead_code)]
fn draw_segment_half(
    c: &mut Canvas<'_>,
    fonts: &FontSet,
    btn: &ButtonItem,
    hovered: Option<&ActionId>,
) {
    let is_hover = hovered == Some(&btn.action);
    let (bg, fg) = match btn.style {
        ButtonStyle::SegmentActive => (theme::ACCENT, theme::ACCENT_TEXT),
        _ => (
            if is_hover {
                theme::SURFACE_HOVER
            } else {
                theme::SURFACE
            },
            theme::TEXT_MUTED,
        ),
    };
    let inset = Rect::new(
        btn.rect.x + 2.0,
        btn.rect.y + 2.0,
        btn.rect.w - 4.0,
        btn.rect.h - 4.0,
    );
    c.fill_rounded(inset, 4.0, bg);
    c.draw_text(&btn.label, fonts.button, btn.rect, fg, TXT_CENTER);
}

fn draw_button(c: &mut Canvas<'_>, fonts: &FontSet, btn: &ButtonItem, hovered: Option<&ActionId>) {
    let is_hover = btn.enabled && hovered == Some(&btn.action);

    let (bg, border, fg) = if !btn.enabled {
        if btn.style == ButtonStyle::SegmentActive {
            (theme::ACCENT_BG, theme::ACCENT, theme::ACCENT)
        } else {
            (theme::SURFACE_DISABLED, theme::BORDER, theme::TEXT_DISABLED)
        }
    } else {
        match btn.style {
            ButtonStyle::Primary | ButtonStyle::SegmentActive => (
                if is_hover {
                    theme::ACCENT_HOVER
                } else {
                    theme::ACCENT
                },
                theme::ACCENT,
                theme::ACCENT_TEXT,
            ),
            ButtonStyle::Secondary | ButtonStyle::SegmentInactive => (
                if is_hover {
                    theme::SURFACE_HOVER
                } else {
                    theme::SURFACE
                },
                if is_hover {
                    theme::BORDER_STRONG
                } else {
                    theme::BORDER
                },
                theme::TEXT,
            ),
            ButtonStyle::Danger => (
                if is_hover {
                    theme::DANGER_BG
                } else {
                    theme::SURFACE
                },
                if is_hover {
                    theme::DANGER
                } else {
                    theme::BORDER_STRONG
                },
                if is_hover { theme::DANGER } else { theme::TEXT },
            ),
            ButtonStyle::Subtle => (
                if is_hover {
                    theme::SURFACE_HOVER
                } else {
                    theme::BG
                },
                theme::BORDER,
                theme::TEXT_MUTED,
            ),
        }
    };

    c.fill_rounded(btn.rect, 6.0, bg);
    c.stroke_rounded(btn.rect, 6.0, border, 1.0);
    c.draw_text(&btn.label, fonts.button, btn.rect, fg, TXT_CENTER);
}
