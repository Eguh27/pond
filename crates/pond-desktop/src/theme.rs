use gpui::{Rgba, rgb};

pub const APP_ID: &str = "dev.pond.app";
pub const WINDOW_DEFAULT_WIDTH: f32 = 1040.0;
pub const WINDOW_DEFAULT_HEIGHT: f32 = 680.0;
pub const WINDOW_MIN_WIDTH: f32 = 720.0;
pub const WINDOW_MIN_HEIGHT: f32 = 480.0;
pub const SIDEBAR_WIDTH: f32 = 224.0;
pub const CONTENT_MAX_WIDTH: f32 = 760.0;

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    // Surfaces (graphite dark neutral foundation)
    pub bg_sidebar: Rgba,
    pub bg_canvas: Rgba,
    pub bg_surface: Rgba,
    pub bg_hover: Rgba,
    pub bg_active_nav: Rgba,
    pub bg_input: Rgba,

    // Borders
    pub border_subtle: Rgba,
    pub border_strong: Rgba,
    pub border_accent: Rgba,
    pub border_focus: Rgba,
    pub border_focus_on_accent: Rgba,
    pub transparent: Rgba,

    // Text inks (WCAG AA checked against dark graphite surfaces)
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub text_on_accent: Rgba,

    // Muted violet accent (<10% of visible surface) & neutral status
    pub accent_solid: Rgba,
    pub accent_hover: Rgba,
    pub accent_subtle: Rgba,
    pub status_inactive: Rgba,

    // Spacing (4 px base scale)
    pub space_1: f32,
    pub space_2: f32,
    pub space_3: f32,
    pub space_4: f32,
    pub space_6: f32,

    // Consistent corner radius tokens
    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_full: f32,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            bg_sidebar: rgb(0x121316),
            bg_canvas: rgb(0x17181c),
            bg_surface: rgb(0x1f2127),
            bg_hover: rgb(0x282b34),
            bg_active_nav: rgb(0x232036),
            bg_input: rgb(0x141519),

            border_subtle: rgb(0x2a2d36),
            border_strong: rgb(0x5d6478),
            border_accent: rgb(0x594d96),
            border_focus: rgb(0x8b7cf6),
            border_focus_on_accent: rgb(0xf6f5ff),
            transparent: gpui::rgba(0x0000_0000),

            text_primary: rgb(0xeceef4),
            text_secondary: rgb(0xa6acba),
            text_muted: rgb(0x858c9c),
            text_on_accent: rgb(0xf6f5ff),

            accent_solid: rgb(0x6d5ce0),
            accent_hover: rgb(0x5d4cc9),
            accent_subtle: rgb(0x8b7cf6),
            status_inactive: rgb(0x717787),

            space_1: 4.0,
            space_2: 8.0,
            space_3: 12.0,
            space_4: 16.0,
            space_6: 24.0,

            radius_sm: 6.0,
            radius_md: 8.0,
            radius_full: 9999.0,
        }
    }
}
