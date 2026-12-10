//! Design tokens for Yomu based on a pure `#000000` neutral monochrome palette.

#![allow(dead_code)]

use gpui::{Hsla, Pixels, px, rgb, rgba};
use yomu_core::ThemeMode;
use yomu_shared::ReaderTheme;

pub const ACCENT_HEX: u32 = 0xe5e5e5;
pub const BG_OLED_BLACK_HEX: u32 = 0x000000;
pub const BG_READER_SURFACE_HEX: u32 = 0x0d0d0d;
pub const NEUTRAL_50_HEX: u32 = 0xfafafa;
pub const NEUTRAL_100_HEX: u32 = 0xf5f5f5;
pub const NEUTRAL_200_HEX: u32 = 0xe5e5e5;
pub const NEUTRAL_400_HEX: u32 = 0xa3a3a3;
pub const NEUTRAL_500_HEX: u32 = 0x737373;
pub const NEUTRAL_700_HEX: u32 = 0x262626;
pub const NEUTRAL_800_HEX: u32 = 0x1a1a1a;
pub const NEUTRAL_900_HEX: u32 = 0x0d0d0d;
pub const NEUTRAL_950_HEX: u32 = 0x000000;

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
                bg: rgb(NEUTRAL_50_HEX).into(),
                surface: rgb(NEUTRAL_200_HEX).into(),
                text: rgb(NEUTRAL_950_HEX).into(),
                text_muted: rgb(NEUTRAL_500_HEX).into(),
            },
        }
    }
}

pub fn bg_oled_black() -> Hsla {
    rgb(BG_OLED_BLACK_HEX).into()
}

pub fn bg_reader_surface() -> Hsla {
    rgb(BG_READER_SURFACE_HEX).into()
}

pub fn accent() -> Hsla {
    rgb(ACCENT_HEX).into()
}

pub fn bg_base() -> Hsla {
    rgb(NEUTRAL_950_HEX).into()
}

pub fn surface_low() -> Hsla {
    rgb(NEUTRAL_900_HEX).into()
}

pub fn surface_med() -> Hsla {
    rgb(NEUTRAL_800_HEX).into()
}

pub fn surface_high() -> Hsla {
    rgb(NEUTRAL_700_HEX).into()
}

pub fn text_primary() -> Hsla {
    rgb(NEUTRAL_100_HEX).into()
}

pub fn text_secondary() -> Hsla {
    rgb(NEUTRAL_400_HEX).into()
}

pub fn text_muted() -> Hsla {
    rgb(NEUTRAL_500_HEX).into()
}

pub fn text_on_accent() -> Hsla {
    rgb(NEUTRAL_950_HEX).into()
}

pub fn border_subtle() -> Hsla {
    rgba(0xffffff18).into()
}

pub fn radius_md() -> Pixels {
    px(10.0)
}

pub fn radius_lg() -> Pixels {
    px(12.0)
}

/// Visual state for standardized 3D tactile buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonState {
    Default,
    Selected,
    Success,
    Disabled,
}

/// Resolved color and bevel tokens for a [`ButtonState`].
#[derive(Debug, Clone, Copy)]
pub struct ButtonTokens {
    pub face: Hsla,
    pub hover_face: Hsla,
    pub border: Hsla,
    pub hover_border: Hsla,
    pub lip: Hsla,
    pub fg: Hsla,
    pub icon_fg: Hsla,
    pub lip_px: f32,
}

impl ButtonTokens {
    /// Returns the standardized 3D dark-monochrome tokens for a button state.
    pub fn for_state(state: ButtonState) -> Self {
        match state {
            ButtonState::Default => Self {
                face: rgb(0x1f1f1f).into(),
                hover_face: rgb(0x262626).into(),
                border: rgb(0x383838).into(),
                hover_border: rgb(0x444444).into(),
                lip: rgb(0x050505).into(),
                fg: rgb(0xe5e5e5).into(),
                icon_fg: rgb(0xe5e5e5).into(),
                lip_px: 3.0,
            },
            ButtonState::Selected => Self {
                face: rgb(0x3d3d3d).into(),
                hover_face: rgb(0x454545).into(),
                border: rgb(0x636363).into(),
                hover_border: rgb(0x707070).into(),
                lip: rgb(0x121212).into(),
                fg: rgb(0xfafafa).into(),
                icon_fg: rgb(0xfacc15).into(),
                lip_px: 2.0,
            },
            ButtonState::Success => Self {
                face: rgb(0x1c261f).into(),
                hover_face: rgb(0x1c261f).into(),
                border: rgb(0x284a34).into(),
                hover_border: rgb(0x284a34).into(),
                lip: rgb(0x08100b).into(),
                fg: rgb(0xf0fdf4).into(),
                icon_fg: rgb(0x22c55e).into(),
                lip_px: 3.0,
            },
            ButtonState::Disabled => Self {
                face: rgb(0x141414).into(),
                hover_face: rgb(0x141414).into(),
                border: rgb(0x1f1f1f).into(),
                hover_border: rgb(0x1f1f1f).into(),
                lip: rgb(0x050505).into(),
                fg: text_muted(),
                icon_fg: text_muted(),
                lip_px: 1.0,
            },
        }
    }
}

/// Resolved colors for book text reading themes.
#[derive(Debug, Clone, Copy)]
pub struct ReaderColors {
    pub bg: Hsla,
    pub page_bg: Hsla,
    pub page_border: Hsla,
    pub surface: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub link: Hsla,
    pub quote_border: Hsla,
    pub progress_fill: Hsla,
}

impl ReaderColors {
    /// Returns colors for the given [`ReaderTheme`].
    pub fn for_theme(theme: ReaderTheme) -> Self {
        match theme {
            ReaderTheme::Dark => Self {
                bg: rgb(0x070709).into(),
                page_bg: rgb(0x121215).into(),
                page_border: rgb(0x232329).into(),
                surface: rgb(0x1b1b20).into(),
                text: rgb(0xe6e4df).into(),
                muted: rgb(0x9a9994).into(),
                link: rgb(0x60a5fa).into(),
                quote_border: rgb(0x3a3a44).into(),
                progress_fill: rgb(0xd4d2cd).into(),
            },
            ReaderTheme::Light => Self {
                bg: rgb(0xebebea).into(),
                page_bg: rgb(0xfcfcfa).into(),
                page_border: rgb(0xdfdfd9).into(),
                surface: rgb(0xf2f1ec).into(),
                text: rgb(0x1c1b19).into(),
                muted: rgb(0x6e6c66).into(),
                link: rgb(0x2563eb).into(),
                quote_border: rgb(0xd0cec7).into(),
                progress_fill: rgb(0x3a3834).into(),
            },
            ReaderTheme::Sepia => Self {
                bg: rgb(0xe6dac1).into(),
                page_bg: rgb(0xf6eedb).into(),
                page_border: rgb(0xdcccb0).into(),
                surface: rgb(0xede1c6).into(),
                text: rgb(0x382c1c).into(),
                muted: rgb(0x78664d).into(),
                link: rgb(0x1d4ed8).into(),
                quote_border: rgb(0xc2ae8c).into(),
                progress_fill: rgb(0x6b4f2e).into(),
            },
        }
    }
}
