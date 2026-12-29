//! bykyo brand palette and visual constants.
//! Flat, crisp, high-contrast dark theme — no noise, no decorative gradients.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn rgb(hex: u32) -> Self {
        let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
        let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
        let b = (hex & 0xFF) as f32 / 255.0;
        Self { r, g, b, a: 1.0 }
    }

    pub const fn rgba(hex: u32, a: f32) -> Self {
        let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
        let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
        let b = (hex & 0xFF) as f32 / 255.0;
        Self { r, g, b, a }
    }

    pub fn to_rgb_u8(self) -> (u8, u8, u8) {
        (
            (self.r * 255.0).round().clamp(0.0, 255.0) as u8,
            (self.g * 255.0).round().clamp(0.0, 255.0) as u8,
            (self.b * 255.0).round().clamp(0.0, 255.0) as u8,
        )
    }

    pub fn to_colorref(self) -> u32 {
        let (r, g, b) = self.to_rgb_u8();
        (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
    }
}

/// Window canvas background (`#0D0D0F`).
pub const BG: Color = Color::rgb(0x0D0D0F);
/// Card surface (`#18181D`).
pub const CARD: Color = Color::rgb(0x18181D);
/// Elevated control / secondary button surface (`#202028`).
pub const SURFACE: Color = Color::rgb(0x202028);
/// Control hover surface (`#2A2A34`).
pub const SURFACE_HOVER: Color = Color::rgb(0x2A2A34);
/// Disabled surface (`#141419`).
pub const SURFACE_DISABLED: Color = Color::rgb(0x141419);
/// Subtle 1px hairline border (`#282832`).
pub const BORDER: Color = Color::rgb(0x282832);
/// Stronger border on focus/hover (`#3A3A48`).
pub const BORDER_STRONG: Color = Color::rgb(0x3A3A48);

/// Primary off-white text (`#F5F5F7`).
pub const TEXT: Color = Color::rgb(0xF5F5F7);
/// Secondary muted text (`#A1A1AA`).
pub const TEXT_MUTED: Color = Color::rgb(0xA1A1AA);
/// Disabled text (`#60606C`).
pub const TEXT_DISABLED: Color = Color::rgb(0x60606C);

/// bykyo brand yellow accent (`#FFDD00`).
pub const ACCENT: Color = Color::rgb(0xFFDD00);
/// Accent hover (`#FFE74C`).
pub const ACCENT_HOVER: Color = Color::rgb(0xFFE74C);
/// Text on yellow accent (`#0D0D0F`).
pub const ACCENT_TEXT: Color = Color::rgb(0x0D0D0F);
/// Subtle accent tint background for badges (`#2A2510`).
pub const ACCENT_BG: Color = Color::rgb(0x2A2510);

/// Semantic positive / RAM saved (`#34D399`).
pub const SUCCESS: Color = Color::rgb(0x34D399);
pub const SUCCESS_BG: Color = Color::rgb(0x122921);

/// Semantic warning / optional / read-only (`#F59E0B`).
pub const WARNING: Color = Color::rgb(0xF59E0B);
pub const WARNING_BG: Color = Color::rgb(0x2B2110);

/// Semantic danger / error (`#F87171`).
pub const DANGER: Color = Color::rgb(0xF87171);
pub const DANGER_BG: Color = Color::rgb(0x2B1619);

/// Modal overlay scrim (`#0D0D0F` at 78% opacity).
pub const SCRIM: Color = Color::rgba(0x0D0D0F, 0.78);

/// Win32 COLORREF (0x00BBGGRR) for DWM dark titlebar matching `#0D0D0F`.
pub const DWM_CAPTION_COLORREF: u32 = 0x000F_0D0D;
/// Win32 COLORREF (0x00BBGGRR) for DWM titlebar text `#F5F5F7`.
pub const DWM_TEXT_COLORREF: u32 = 0x00F7_F5F5;
/// Win32 COLORREF (0x00BBGGRR) for DWM window border `#282832`.
pub const DWM_BORDER_COLORREF: u32 = 0x0032_2828;

pub const FONT_FAMILY: &str = "Segoe UI";
