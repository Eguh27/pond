use gpui::{
    Context, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, Role, StatefulInteractiveElement, Styled, Window, div, px,
};
use pond_core::{AppState, Route};

use crate::components::{page_heading, secondary_button};
use crate::shell::PondShell;
use crate::theme::{CONTENT_MAX_WIDTH, Theme};

pub fn render_conversation(
    state: &AppState,
    theme: &Theme,
    composer_focus: &FocusHandle,
    window: &Window,
    cx: &mut Context<PondShell>,
) -> impl IntoElement {
    let draft = state.conversation_draft().to_string();
    let has_draft = state.has_draft();
    let is_composer_focused = composer_focus.is_focused(window);
    let show_send_notice = state.send_notice_visible();

    let status_text = if show_send_notice {
        "No agent connected yet — draft kept locally."
    } else {
        "Local draft only · No agent connected"
    };
    let status_color = if show_send_notice {
        theme.accent_subtle
    } else {
        theme.text_muted
    };

    let composer_border = if is_composer_focused {
        theme.border_focus
    } else {
        theme.border_subtle
    };

    let mut footer_actions = div()
        .flex()
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(px(theme.space_2));

    if has_draft {
        footer_actions = footer_actions.child(secondary_button(
            "composer-clear",
            "Clear",
            "Clear local draft",
            theme,
            cx.listener(|this, _, window, cx| {
                this.state.clear_draft();
                // Restore focus to the composer before Clear unmounts.
                this.composer_focus.focus(window, cx);
                cx.notify();
            }),
        ));
    }

    footer_actions = footer_actions.child(secondary_button(
        "composer-send-disabled",
        "Send (no agent)",
        "Send unavailable while no agent is connected",
        theme,
        cx.listener(|this, _, _, cx| {
            this.state.attempt_send_draft();
            cx.notify();
        }),
    ));

    div()
        .size_full()
        .max_w(px(CONTENT_MAX_WIDTH))
        .flex()
        .flex_col()
        .gap(px(theme.space_4))
        .child(page_heading(
            Route::Conversation.label(),
            Route::Conversation.description(),
            theme,
        ))
        .child(
            div()
                .id("conversation-messages")
                .flex_1()
                .min_h(px(160.0))
                .w_full()
                .rounded(px(theme.radius_md))
                .border_1()
                .border_dashed()
                .border_color(theme.border_strong)
                .bg(theme.bg_canvas)
                .role(Role::Region)
                .aria_label("Conversation messages")
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(theme.space_2))
                .p(px(theme.space_6))
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child("No conversation yet"),
                )
                .child(
                    div()
                        .max_w(px(420.0))
                        .text_center()
                        .text_sm()
                        .text_color(theme.text_secondary)
                        .child(
                            "Pond is running with no agent connected. Drafts entered below stay local to this window and persist while you navigate.",
                        ),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(theme.space_2))
                .p(px(theme.space_3))
                .rounded(px(theme.radius_md))
                .border_1()
                .border_color(composer_border)
                .bg(theme.bg_surface)
                .child(
                    div()
                        .id("conversation-composer")
                        .track_focus(composer_focus)
                        .tab_stop(true)
                        .role(Role::TextInput)
                        .aria_label("Local message draft")
                        .w_full()
                        .min_h(px(48.0))
                        .max_h(px(128.0))
                        .overflow_y_scroll()
                        .p(px(theme.space_3))
                        .rounded(px(theme.radius_sm))
                        .border_1()
                        .border_color(theme.border_subtle)
                        .bg(theme.bg_input)
                        .cursor_text()
                        .text_sm()
                        .text_color(if has_draft {
                            theme.text_primary
                        } else {
                            theme.text_muted
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                this.composer_focus.focus(window, cx);
                                cx.notify();
                            }),
                        )
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                            this.handle_composer_key(event, window, cx);
                        }))
                        .child(if has_draft {
                            draft
                        } else {
                            "Type a local draft (click here to focus, Esc to exit)…".to_string()
                        }),
                )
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
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(status_color)
                                .child(status_text),
                        )
                        .child(footer_actions),
                ),
        )
}
