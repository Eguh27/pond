use gpui::{IntoElement, ParentElement, Styled, div, px};
use pond_core::{AppState, Route};

use crate::components::{info_row, page_heading, panel, panel_title};
use crate::theme::{APP_ID, CONTENT_MAX_WIDTH, Theme};

pub fn render_settings(state: &AppState, theme: &Theme) -> impl IntoElement {
    let execution = state.execution_mode();

    div()
        .w_full()
        .max_w(px(CONTENT_MAX_WIDTH))
        .flex()
        .flex_col()
        .gap(px(theme.space_4))
        .child(page_heading(
            Route::Settings.label(),
            Route::Settings.description(),
            theme,
        ))
        .child(
            panel(theme)
                .child(panel_title("Appearance", theme))
                .child(info_row("Theme", "Graphite Dark", theme))
                .child(info_row("Accent", "Muted Violet", theme))
                .child(info_row(
                    "Customization",
                    "Fixed native tokens in Slice 1",
                    theme,
                )),
        )
        .child(
            panel(theme)
                .child(panel_title("Application Information", theme))
                .child(info_row("Application", "Pond", theme))
                .child(info_row("Version", env!("CARGO_PKG_VERSION"), theme))
                .child(info_row("Window identity", APP_ID, theme))
                .child(info_row(
                    "Execution model",
                    execution.isolation_note(),
                    theme,
                )),
        )
        .child(
            panel(theme)
                .child(panel_title("Agent & Tool Configuration", theme))
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.text_secondary)
                        .child(
                            "Agent engine adapters (ACP / Goose), external tool discovery, and non-secret local configuration files will be added in later Phase 04 slices. No background services, sandboxes, or external tools are active.",
                        ),
                ),
        )
}
