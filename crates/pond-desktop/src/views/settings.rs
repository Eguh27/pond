use gpui::{IntoElement, ParentElement, Styled, div, px};
use pond_core::{AppState, Route};

use crate::components::{info_row, page_header, section_header, surface_card};
use crate::theme::{
    APP_ID, CONTENT_MAX_WIDTH, FONT_BODY, FONT_BODY_LINE_HEIGHT, FONT_PAGE_TITLE, Theme,
};

pub fn render_settings(state: &AppState, theme: &Theme) -> impl IntoElement {
    let agent = state.agent_status();
    let execution = state.execution_mode();

    div()
        .w_full()
        .max_w(px(CONTENT_MAX_WIDTH))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(px(theme.space_6))
        .child(page_header(
            Some("CONFIGURATION"),
            Route::Settings.label(),
            FONT_PAGE_TITLE,
            "Application identity, runtime environment, and visual foundation.",
            theme,
        ))
        .child(
            surface_card(theme)
                .child(section_header("Application", theme))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(theme.space_3))
                        .child(info_row("Name", "Pond", false, false, theme))
                        .child(info_row(
                            "Version",
                            env!("CARGO_PKG_VERSION"),
                            true,
                            true,
                            theme,
                        ))
                        .child(info_row("Window identity", APP_ID, true, true, theme)),
                ),
        )
        .child(
            surface_card(theme)
                .child(section_header("Runtime & Execution", theme))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(theme.space_3))
                        .child(info_row("Agent status", agent.label(), false, false, theme))
                        .child(info_row(
                            "Execution model",
                            execution.isolation_note(),
                            false,
                            true,
                            theme,
                        ))
                        .child(info_row(
                            "Working directory",
                            state.workspace_label().to_string(),
                            true,
                            true,
                            theme,
                        )),
                ),
        )
        .child(
            surface_card(theme)
                .child(section_header("Appearance", theme))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(theme.space_3))
                        .child(info_row("Palette", "Graphite Dark", false, false, theme))
                        .child(info_row("Accent", "Muted Violet (#8B7CF6)", true, true, theme))
                        .child(info_row(
                            "Customization",
                            "Fixed native design tokens in Slice 1.2",
                            false,
                            true,
                            theme,
                        )),
                ),
        )
        .child(
            surface_card(theme)
                .child(section_header("Upcoming Configuration", theme))
                .child(
                    div()
                        .text_size(px(FONT_BODY))
                        .line_height(px(FONT_BODY_LINE_HEIGHT))
                        .text_color(theme.text_secondary)
                        .child(
                            "Agent adapters (ACP / Goose), external tool discovery, and non-secret local configuration files are scheduled for later Phase 04 slices. No background services, sandboxes, or external tools are active.",
                        ),
                ),
        )
}
