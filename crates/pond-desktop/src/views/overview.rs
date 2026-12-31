use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, div, px};
use pond_core::{AppState, Route};

use crate::components::{
    info_row, page_header, primary_button, secondary_button, status_badge, surface_card,
};
use crate::icons::{Icon, render_icon};
use crate::shell::PondShell;
use crate::theme::{
    CONTENT_MAX_WIDTH, FONT_CARD_TITLE, FONT_CODE, FONT_HERO, FONT_MONO_FAMILY, Theme,
};

pub fn render_overview(
    state: &AppState,
    theme: &Theme,
    cx: &mut Context<PondShell>,
) -> impl IntoElement {
    let agent = state.agent_status();
    let execution = state.execution_mode();

    div()
        .w_full()
        .max_w(px(CONTENT_MAX_WIDTH))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(px(theme.space_8))
        .child(page_header(
            Some("OVERVIEW"),
            "Welcome to Pond",
            FONT_HERO,
            "A lightweight native workspace built around your existing tools.",
            theme,
        ))
        .child(
            surface_card(theme)
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(theme.space_3))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(theme.space_3))
                                .child(
                                    div()
                                        .size(px(34.0))
                                        .flex_shrink_0()
                                        .rounded(px(theme.radius_md))
                                        .border_1()
                                        .border_color(theme.border_default)
                                        .bg(theme.surface_elevated)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(render_icon(
                                            Icon::FolderOpen,
                                            16.0,
                                            theme.text_accent,
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(FONT_CARD_TITLE))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child("Current Workspace"),
                                ),
                        )
                        .child(status_badge(agent.label(), theme)),
                )
                .child(
                    div()
                        .w_full()
                        .px(px(theme.space_3))
                        .py(px(theme.space_3))
                        .rounded(px(theme.radius_md))
                        .border_1()
                        .border_color(theme.border_subtle)
                        .bg(theme.sidebar_bg)
                        .font_family(FONT_MONO_FAMILY)
                        .text_size(px(FONT_CODE))
                        .text_color(theme.text_primary)
                        .child(state.workspace_label().to_string()),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(theme.space_3))
                        .child(info_row(
                            "Execution",
                            execution.isolation_note(),
                            false,
                            false,
                            theme,
                        ))
                        .child(info_row("Agent state", agent.detail(), false, true, theme)),
                )
                .child(
                    div()
                        .pt(px(theme.space_3))
                        .border_t_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(theme.space_3))
                        .child(primary_button(
                            "overview-open-conversation",
                            "Open conversation",
                            Some(Icon::MessagesSquare),
                            true,
                            "Open conversation workspace",
                            theme,
                            cx.listener(|this, _, window, cx| {
                                this.navigate_to(Route::Conversation, window, cx);
                            }),
                        ))
                        .child(secondary_button(
                            "overview-open-settings",
                            "Settings",
                            Some(Icon::Settings),
                            "Open settings page",
                            theme,
                            cx.listener(|this, _, window, cx| {
                                this.navigate_to(Route::Settings, window, cx);
                            }),
                        )),
                ),
        )
}
