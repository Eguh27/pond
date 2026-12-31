use gpui::{
    Context, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, Role, StatefulInteractiveElement, Styled, Window, div, px,
};
use pond_core::{AppState, Route};

use crate::components::{
    ghost_destructive_button, page_header, pond_mark_badge, unavailable_send_button,
};
use crate::icons::Icon;
use crate::shell::PondShell;
use crate::theme::{
    COMPOSER_MAX_WIDTH, FONT_BODY, FONT_BODY_LINE_HEIGHT, FONT_CAPTION, FONT_PAGE_TITLE,
    FONT_SECTION, Theme,
};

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
        "No agent connected · Shift+Enter for newline"
    };
    let status_color = if show_send_notice {
        theme.text_accent
    } else {
        theme.text_muted
    };

    let composer_border = if is_composer_focused {
        theme.focus_ring
    } else {
        theme.border_strong
    };

    let mut composer_actions = div()
        .flex()
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(px(theme.space_2));

    if has_draft {
        composer_actions = composer_actions.child(ghost_destructive_button(
            "composer-clear",
            "Clear",
            Icon::Trash,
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

    composer_actions = composer_actions.child(unavailable_send_button(
        "composer-send-unavailable",
        "Send unavailable — no agent connected",
        "Send unavailable while no agent is connected",
        theme,
        cx.listener(|this, _, _, cx| {
            this.state.attempt_send_draft();
            cx.notify();
        }),
    ));

    div()
        .size_full()
        .max_w(px(COMPOSER_MAX_WIDTH))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(px(theme.space_4))
        .child(page_header(
            None,
            Route::Conversation.label(),
            FONT_PAGE_TITLE,
            Route::Conversation.description(),
            theme,
        ))
        .child(
            div()
                .id("conversation-messages")
                .flex_1()
                .min_h(px(140.0))
                .w_full()
                .role(Role::Region)
                .aria_label("Conversation messages")
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(theme.space_3))
                .px(px(theme.space_6))
                .child(pond_mark_badge(48.0, 24.0, theme.radius_lg, theme))
                .child(
                    div()
                        .text_size(px(FONT_SECTION))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("Start a conversation"),
                )
                .child(
                    div()
                        .max_w(px(400.0))
                        .text_center()
                        .text_size(px(FONT_BODY))
                        .line_height(px(FONT_BODY_LINE_HEIGHT))
                        .text_color(theme.text_secondary)
                        .child("Connect an agent to begin working in Pond."),
                )
                .child(
                    div()
                        .text_size(px(FONT_CAPTION))
                        .text_color(theme.text_muted)
                        .child("Local drafts stay in this window while you navigate."),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(theme.space_3))
                .p(px(theme.space_4))
                .rounded(px(theme.radius_xl))
                .border_2()
                .border_color(composer_border)
                .bg(theme.input_bg)
                .child(
                    div()
                        .id("conversation-composer")
                        .track_focus(composer_focus)
                        .tab_stop(true)
                        .role(Role::TextInput)
                        .aria_label("Local message draft")
                        .w_full()
                        .min_h(px(44.0))
                        .max_h(px(144.0))
                        .overflow_y_scroll()
                        .cursor_text()
                        .text_size(px(FONT_BODY))
                        .line_height(px(FONT_BODY_LINE_HEIGHT))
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
                            "Write a local draft…".to_string()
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
                        .pt(px(theme.space_2))
                        .border_t_1()
                        .border_color(theme.border_subtle)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(FONT_CAPTION))
                                .text_color(status_color)
                                .child(status_text),
                        )
                        .child(composer_actions),
                ),
        )
}
