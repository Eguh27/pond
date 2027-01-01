use gpui::{Rgba, rgb, rgba};

pub const APP_ID: &str = "dev.pond.app";

pub const WINDOW_DEFAULT_WIDTH: f32 = 1040.0;
pub const WINDOW_DEFAULT_HEIGHT: f32 = 680.0;
pub const WINDOW_MIN_WIDTH: f32 = 720.0;
pub const WINDOW_MIN_HEIGHT: f32 = 480.0;

pub const SIDEBAR_WIDTH: f32 = 240.0;
pub const CONTENT_MAX_WIDTH: f32 = 780.0;
pub const COMPOSER_MAX_WIDTH: f32 = 800.0;

pub const FONT_HERO: f32 = 28.0;
pub const FONT_PAGE_TITLE: f32 = 24.0;
pub const FONT_SECTION: f32 = 16.0;
pub const FONT_CARD_TITLE: f32 = 15.0;
pub const FONT_BODY: f32 = 14.0;
pub const FONT_BODY_LINE_HEIGHT: f32 = 21.0;
pub const FONT_CODE: f32 = 13.0;
pub const FONT_CAPTION: f32 = 12.0;
pub const FONT_META: f32 = 11.0;
pub const FONT_MONO_FAMILY: &str = "monospace";

// Hex palette source of truth (documented in docs/design-system.md).
const APP_BACKGROUND_HEX: u32 = 0x10_11_14;
const SIDEBAR_BACKGROUND_HEX: u32 = 0x14_15_19;
const SURFACE_HEX: u32 = 0x1A_1B_21;
const SURFACE_ELEVATED_HEX: u32 = 0x22_24_2C;
const SURFACE_HOVER_HEX: u32 = 0x29_2B_35;
const SURFACE_PRESSED_HEX: u32 = 0x30_32_3D;
const SURFACE_ACTIVE_HEX: u32 = 0x30_2D_43;
const INPUT_BACKGROUND_HEX: u32 = 0x1A_1B_21;

const ACCENT_PRIMARY_HEX: u32 = 0x8B_7C_F6;
const ACCENT_HOVER_HEX: u32 = 0xA3_97_FF;
// Adjusted minimally from #7162D9 so #101114 text passes WCAG AA (4.56:1 vs 4.00:1).
const ACCENT_PRESSED_HEX: u32 = 0x7A_6B_E6;
const ACCENT_SOFT_HEX: u32 = 0x24_21_37;
const ACCENT_SELECTION_HEX: u32 = 0x2D_29_44;
// Pure white preserves >=3:1 focus ring visibility on ACCENT_PRIMARY (3.33:1 vs 1.42:1).
const FOCUS_RING_HEX: u32 = 0xA9_9D_FF;
const FOCUS_RING_ON_ACCENT_HEX: u32 = 0xFF_FF_FF;
const NAV_ACTIVE_TEXT_HEX: u32 = 0xE3_DE_FF;

const TEXT_PRIMARY_HEX: u32 = 0xF1_F2_F5;
const TEXT_SECONDARY_HEX: u32 = 0xA5_A7_B3;
// Adjusted minimally from #777A89 so muted text passes WCAG AA >=4.5:1 on all dark surfaces.
const TEXT_MUTED_HEX: u32 = 0x8B_8E_9F;
const TEXT_ON_ACCENT_HEX: u32 = 0x10_11_14;
const TEXT_ACCENT_HEX: u32 = 0xA9_9D_FF;

const BORDER_SUBTLE_HEX: u32 = 0x2A_2C_35;
const BORDER_DEFAULT_HEX: u32 = 0x34_36_40;
// Adjusted minimally from #3A3D49 so essential control borders on #1A1B21 pass >=3.0:1.
const BORDER_STRONG_HEX: u32 = 0x62_66_79;

const ERROR_HEX: u32 = 0xF1_7C_87;
const DESTRUCTIVE_BG_HEX: u32 = 0x2D_1B_20;
const DESTRUCTIVE_PRESSED_HEX: u32 = 0x39_20_27;
const OVERLAY_SCRIM_HEX: u32 = 0x10_11_14_CC;

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    // Foundation surfaces
    pub app_bg: Rgba,
    pub sidebar_bg: Rgba,
    pub surface: Rgba,
    pub surface_elevated: Rgba,
    pub surface_hover: Rgba,
    pub surface_pressed: Rgba,
    pub surface_active: Rgba,
    pub input_bg: Rgba,
    pub overlay_scrim: Rgba,
    pub transparent: Rgba,

    // Brand accents
    pub accent_primary: Rgba,
    pub accent_hover: Rgba,
    pub accent_pressed: Rgba,
    pub accent_soft: Rgba,
    pub accent_selection: Rgba,
    pub focus_ring: Rgba,
    pub focus_ring_on_accent: Rgba,
    pub nav_active_text: Rgba,

    // Text inks
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub text_on_accent: Rgba,
    pub text_accent: Rgba,

    // Borders
    pub border_subtle: Rgba,
    pub border_default: Rgba,
    pub border_strong: Rgba,

    // Semantic (active UI only; full palette documented in docs/design-system.md)
    pub error: Rgba,
    pub destructive_bg: Rgba,
    pub destructive_pressed: Rgba,

    // Spacing scale (px)
    pub space_1: f32,
    pub space_2: f32,
    pub space_3: f32,
    pub space_4: f32,
    pub space_5: f32,
    pub space_6: f32,
    pub space_8: f32,

    // Radius scale (px)
    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_lg: f32,
    pub radius_xl: f32,
    pub radius_full: f32,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            app_bg: rgb(APP_BACKGROUND_HEX),
            sidebar_bg: rgb(SIDEBAR_BACKGROUND_HEX),
            surface: rgb(SURFACE_HEX),
            surface_elevated: rgb(SURFACE_ELEVATED_HEX),
            surface_hover: rgb(SURFACE_HOVER_HEX),
            surface_pressed: rgb(SURFACE_PRESSED_HEX),
            surface_active: rgb(SURFACE_ACTIVE_HEX),
            input_bg: rgb(INPUT_BACKGROUND_HEX),
            overlay_scrim: rgba(OVERLAY_SCRIM_HEX),
            transparent: rgba(0x0000_0000),

            accent_primary: rgb(ACCENT_PRIMARY_HEX),
            accent_hover: rgb(ACCENT_HOVER_HEX),
            accent_pressed: rgb(ACCENT_PRESSED_HEX),
            accent_soft: rgb(ACCENT_SOFT_HEX),
            accent_selection: rgb(ACCENT_SELECTION_HEX),
            focus_ring: rgb(FOCUS_RING_HEX),
            focus_ring_on_accent: rgb(FOCUS_RING_ON_ACCENT_HEX),
            nav_active_text: rgb(NAV_ACTIVE_TEXT_HEX),

            text_primary: rgb(TEXT_PRIMARY_HEX),
            text_secondary: rgb(TEXT_SECONDARY_HEX),
            text_muted: rgb(TEXT_MUTED_HEX),
            text_on_accent: rgb(TEXT_ON_ACCENT_HEX),
            text_accent: rgb(TEXT_ACCENT_HEX),

            border_subtle: rgb(BORDER_SUBTLE_HEX),
            border_default: rgb(BORDER_DEFAULT_HEX),
            border_strong: rgb(BORDER_STRONG_HEX),

            error: rgb(ERROR_HEX),
            destructive_bg: rgb(DESTRUCTIVE_BG_HEX),
            destructive_pressed: rgb(DESTRUCTIVE_PRESSED_HEX),

            space_1: 4.0,
            space_2: 8.0,
            space_3: 12.0,
            space_4: 16.0,
            space_5: 20.0,
            space_6: 24.0,
            space_8: 32.0,

            radius_sm: 6.0,
            radius_md: 8.0,
            radius_lg: 12.0,
            radius_xl: 16.0,
            radius_full: 9999.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relative_luminance(hex: u32) -> f64 {
        let ch = |shift: u32| {
            let s = ((hex >> shift) & 0xFF) as f64 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
    }

    fn contrast_ratio(fg: u32, bg: u32) -> f64 {
        let a = relative_luminance(fg);
        let b = relative_luminance(bg);
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_tokens_meet_wcag_aa_on_dark_surfaces() {
        for bg in [
            APP_BACKGROUND_HEX,
            SIDEBAR_BACKGROUND_HEX,
            SURFACE_HEX,
            SURFACE_ELEVATED_HEX,
        ] {
            assert!(contrast_ratio(TEXT_PRIMARY_HEX, bg) >= 4.5);
            assert!(contrast_ratio(TEXT_SECONDARY_HEX, bg) >= 4.5);
            assert!(contrast_ratio(TEXT_MUTED_HEX, bg) >= 4.5);
        }
        assert!(contrast_ratio(NAV_ACTIVE_TEXT_HEX, ACCENT_SELECTION_HEX) >= 4.5);
        assert!(contrast_ratio(TEXT_ACCENT_HEX, SURFACE_HEX) >= 4.5);
        assert!(contrast_ratio(ERROR_HEX, DESTRUCTIVE_BG_HEX) >= 4.5);
    }

    #[test]
    fn button_and_focus_tokens_meet_contrast_thresholds() {
        assert!(contrast_ratio(TEXT_ON_ACCENT_HEX, ACCENT_PRIMARY_HEX) >= 4.5);
        assert!(contrast_ratio(TEXT_ON_ACCENT_HEX, ACCENT_HOVER_HEX) >= 4.5);
        assert!(contrast_ratio(TEXT_ON_ACCENT_HEX, ACCENT_PRESSED_HEX) >= 4.5);

        assert!(contrast_ratio(FOCUS_RING_HEX, APP_BACKGROUND_HEX) >= 3.0);
        assert!(contrast_ratio(FOCUS_RING_HEX, SIDEBAR_BACKGROUND_HEX) >= 3.0);
        assert!(contrast_ratio(FOCUS_RING_HEX, SURFACE_HEX) >= 3.0);
        assert!(contrast_ratio(FOCUS_RING_HEX, ACCENT_SELECTION_HEX) >= 3.0);
        assert!(contrast_ratio(FOCUS_RING_ON_ACCENT_HEX, ACCENT_PRIMARY_HEX) >= 3.0);
        assert!(contrast_ratio(BORDER_STRONG_HEX, SURFACE_HEX) >= 3.0);
        assert!(contrast_ratio(BORDER_STRONG_HEX, APP_BACKGROUND_HEX) >= 3.0);
    }
}
