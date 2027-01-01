use gpui::{
    App, ClickEvent, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use pond_core::PermissionPrompt;

use crate::components::{info_row, primary_button, secondary_button};
use crate::theme::{
    FONT_BODY, FONT_BODY_LINE_HEIGHT, FONT_CAPTION, FONT_CODE, FONT_META, FONT_MONO_FAMILY,
    FONT_SECTION, Theme,
};

/// Blocking contextual overlay dialog requesting explicit Approve/Deny for one tool call.
pub fn permission_dialog(
    prompt: &PermissionPrompt,
    cwd: &str,
    theme: &Theme,
    on_approve: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_deny: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id("permission-overlay")
        .absolute()
        .inset_0()
        .bg(theme.overlay_scrim)
        .flex()
        .items_center()
        .justify_center()
        .p(px(theme.space_6))
        .child(
            div()
                .id("permission-dialog")
                .role(Role::Dialog)
                .aria_label("Permission required")
                .w_full()
                .max_w(px(520.0))
                .flex()
                .flex_col()
                .gap(px(theme.space_4))
                .p(px(theme.space_5))
                .rounded(px(theme.radius_lg))
                .border_1()
                .border_color(theme.border_strong)
                .bg(theme.surface_elevated)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(theme.space_1))
                        .child(
                            div()
                                .text_size(px(FONT_META))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text_muted)
                                .child("TOOL APPROVAL"),
                        )
                        .child(
                            div()
                                .text_size(px(FONT_SECTION))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child("Permission required"),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .px(px(theme.space_3))
                        .py(px(theme.space_2))
                        .rounded(px(theme.radius_md))
                        .border_1()
                        .border_color(theme.border_subtle)
                        .bg(theme.destructive_bg)
                        .text_size(px(FONT_CAPTION))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.error)
                        .child("Host Environment - No Sandbox"),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(theme.space_3))
                        .child(info_row(
                            "Tool",
                            prompt.tool_name.clone(),
                            true,
                            false,
                            theme,
                        ))
                        .child(info_row(
                            "Working directory",
                            cwd.to_string(),
                            true,
                            true,
                            theme,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(theme.space_1))
                        .child(
                            div()
                                .text_size(px(FONT_CAPTION))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text_secondary)
                                .child("Requested action"),
                        )
                        .child(
                            div()
                                .id("permission-summary")
                                .w_full()
                                .min_w_0()
                                .max_h(px(160.0))
                                .overflow_y_scroll()
                                .p(px(theme.space_3))
                                .rounded(px(theme.radius_md))
                                .border_1()
                                .border_color(theme.border_subtle)
                                .bg(theme.sidebar_bg)
                                .font_family(FONT_MONO_FAMILY)
                                .text_size(px(FONT_CODE))
                                .line_height(px(FONT_BODY_LINE_HEIGHT))
                                .whitespace_normal()
                                .text_color(theme.text_primary)
                                .child(prompt.summary.clone()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(FONT_BODY))
                        .line_height(px(FONT_BODY_LINE_HEIGHT))
                        .text_color(theme.text_secondary)
                        .child("Approve allows this single action only."),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_end()
                        .gap(px(theme.space_2))
                        .pt(px(theme.space_2))
                        .border_t_1()
                        .border_color(theme.border_subtle)
                        .child(secondary_button(
                            "permission-deny",
                            "Deny",
                            None,
                            "Deny tool invocation",
                            theme,
                            on_deny,
                        ))
                        .child(primary_button(
                            "permission-approve",
                            "Approve",
                            None,
                            false,
                            "Approve tool invocation once",
                            theme,
                            on_approve,
                        )),
                ),
        )
}
