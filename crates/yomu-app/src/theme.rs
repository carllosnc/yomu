//! Design tokens for Desk Rust based on the Tailwind CSS Zinc palette.

#![allow(dead_code)]

use gpui::{Hsla, Pixels, px, rgb, rgba};
use yomu_core::ThemeMode;

pub const ACCENT_HEX: u32 = 0x2fe50b;
pub const BG_OLED_BLACK_HEX: u32 = 0x000000;
pub const ZINC_50_HEX: u32 = 0xfafafa;
pub const ZINC_100_HEX: u32 = 0xf4f4f5;
pub const ZINC_200_HEX: u32 = 0xe4e4e7;
pub const ZINC_400_HEX: u32 = 0xa1a1aa;
pub const ZINC_500_HEX: u32 = 0x71717a;
pub const ZINC_700_HEX: u32 = 0x3f3f46;
pub const ZINC_800_HEX: u32 = 0x27272a;
pub const ZINC_900_HEX: u32 = 0x18181b;
pub const ZINC_950_HEX: u32 = 0x09090b;

/// Resolved color palette for a given [`ThemeMode`].
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub bg: Hsla,
    pub surface: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
}

impl ThemePalette {
    /// Returns the color palette for the requested theme mode.
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self {
                bg: bg_oled_black(),
                surface: surface_low(),
                text: text_primary(),
                text_muted: text_secondary(),
            },
            ThemeMode::Light => Self {
                bg: rgb(ZINC_50_HEX).into(),
                surface: rgb(ZINC_200_HEX).into(),
                text: rgb(ZINC_950_HEX).into(),
                text_muted: rgb(ZINC_500_HEX).into(),
            },
        }
    }
}

pub fn bg_oled_black() -> Hsla {
    rgb(BG_OLED_BLACK_HEX).into()
}

pub fn accent() -> Hsla {
    rgb(ACCENT_HEX).into()
}

pub fn bg_base() -> Hsla {
    rgb(ZINC_950_HEX).into()
}

pub fn surface_low() -> Hsla {
    rgb(ZINC_900_HEX).into()
}

pub fn surface_med() -> Hsla {
    rgb(ZINC_800_HEX).into()
}

pub fn surface_high() -> Hsla {
    rgb(ZINC_700_HEX).into()
}

pub fn text_primary() -> Hsla {
    rgb(ZINC_100_HEX).into()
}

pub fn text_secondary() -> Hsla {
    rgb(ZINC_400_HEX).into()
}

pub fn text_muted() -> Hsla {
    rgb(ZINC_500_HEX).into()
}

pub fn text_on_accent() -> Hsla {
    rgb(ZINC_950_HEX).into()
}

pub fn border_subtle() -> Hsla {
    rgba(0xffffff1a).into()
}

pub fn radius_md() -> Pixels {
    px(8.0)
}

pub fn radius_lg() -> Pixels {
    px(12.0)
}
