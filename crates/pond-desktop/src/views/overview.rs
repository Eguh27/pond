use gpui::{Context, IntoElement, ParentElement, Styled, div, px};
use pond_core::{AppState, Route};

use crate::components::{info_row, page_heading, panel, panel_title, primary_button, status_dot};
use crate::shell::PondShell;
use crate::theme::{CONTENT_MAX_WIDTH, Theme};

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
        .flex()
        .flex_col()
        .gap(px(theme.space_6))
        .child(page_heading(
            "Welcome to Pond",
            "Native workspace foundation running in your host environment.",
            theme,
        ))
        .child(
            panel(theme)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(theme.space_2))
                        .child(status_dot(theme.status_inactive, theme))
                        .child(panel_title("Workspace & Agent Status", theme)),
                )
                .child(info_row("Agent", agent.label(), theme))
                .child(info_row("Execution", execution.label(), theme))
                .child(info_row(
                    "Working directory",
                    state.workspace_label().to_string(),
                    theme,
                ))
                .child(
                    div()
                        .pt(px(theme.space_2))
                        .border_t_1()
                        .border_color(theme.border_subtle)
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(format!("{} {}", agent.detail(), execution.isolation_note())),
                ),
        )
        .child(
            panel(theme)
                .child(panel_title("Conversation Workspace", theme))
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.text_secondary)
                        .child(
                            "Inspect the empty conversation layout and test local draft handling while agent adapters are not yet connected.",
                        ),
                )
                .child(
                    div()
                        .pt(px(theme.space_1))
                        .flex()
                        .flex_row()
                        .child(primary_button(
                            "overview-open-conversation",
                            "Open conversation",
                            "Open conversation workspace",
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.state.navigate(Route::Conversation);
                                cx.notify();
                            }),
                        )),
                ),
        )
}
