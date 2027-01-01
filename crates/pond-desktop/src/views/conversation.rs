use gpui::{
    Context, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, Role, ScrollHandle, StatefulInteractiveElement, Styled, Window, div, px,
};
use pond_core::{AppState, Route, SessionPhase, TranscriptRecord};

use crate::components::{
    ghost_destructive_button, page_header, pond_mark_badge, send_button, status_badge,
};
use crate::icons::Icon;
use crate::shell::PondShell;
use crate::theme::{
    COMPOSER_MAX_WIDTH, FONT_BODY, FONT_BODY_LINE_HEIGHT, FONT_CAPTION, FONT_PAGE_TITLE,
    FONT_SECTION, Theme,
};
use crate::widgets::message_list;

pub struct ChatViewSnapshot<'a> {
    pub messages: &'a [TranscriptRecord],
    pub streaming_text: &'a str,
    pub phase: Option<SessionPhase>,
    pub is_busy: bool,
    pub error: Option<&'a str>,
    pub recoverable_errors: &'a [String],
    pub scroll_handle: &'a ScrollHandle,
}

pub fn render_conversation(
    state: &AppState,
    chat: ChatViewSnapshot<'_>,
    theme: &Theme,
    composer_focus: &FocusHandle,
    window: &Window,
    cx: &mut Context<PondShell>,
) -> impl IntoElement {
    let draft = state.conversation_draft().to_string();
    let has_draft = state.has_draft();
    let is_composer_focused = composer_focus.is_focused(window);
    let can_send =
        chat.phase == Some(SessionPhase::Ready) && !chat.is_busy && !draft.trim().is_empty();

    let (status_text, status_color) = match chat.phase {
        Some(SessionPhase::Starting) => ("Mock session starting…", theme.text_accent),
        Some(_) if chat.is_busy => ("Streaming mock reply…", theme.text_accent),
        Some(SessionPhase::Ready) => (
            "Mock ready · Enter to send · Shift+Enter for newline",
            theme.text_muted,
        ),
        Some(phase) => (phase.label(), theme.text_muted),
        None => ("Mock session unavailable", theme.error),
    };

    let (send_tooltip, send_aria_label) = if can_send {
        ("Send message (Enter)", "Send message")
    } else if chat.is_busy {
        (
            "Wait for current reply to finish",
            "Send unavailable while streaming",
        )
    } else if chat.phase != Some(SessionPhase::Ready) {
        (
            "Mock session not ready",
            "Send unavailable while session is not ready",
        )
    } else {
        (
            "Type a message to send",
            "Send unavailable for empty message",
        )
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
                this.clear_draft(window, cx);
            }),
        ));
    }

    composer_actions = composer_actions.child(send_button(
        "composer-send",
        can_send,
        send_tooltip,
        send_aria_label,
        theme,
        cx.listener(|this, _, _, cx| {
            this.send_draft(cx);
        }),
    ));

    let content_area = if chat.messages.is_empty() && chat.streaming_text.is_empty() {
        div()
            .id("conversation-messages")
            .flex_1()
            .min_h_0()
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
                    .child("Send a message to preview simulated streaming replies locally."),
            )
            .child(
                div()
                    .text_size(px(FONT_CAPTION))
                    .text_color(theme.text_muted)
                    .child("Messages and drafts stay in memory while you navigate."),
            )
            .into_any_element()
    } else {
        message_list(
            chat.messages,
            chat.streaming_text,
            "Mock",
            chat.scroll_handle,
            theme,
        )
        .into_any_element()
    };

    let mut root = div()
        .size_full()
        .max_w(px(COMPOSER_MAX_WIDTH))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(px(theme.space_4))
        .child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_start()
                .justify_between()
                .gap(px(theme.space_3))
                .child(div().flex_1().min_w_0().child(page_header(
                    None,
                    Route::Conversation.label(),
                    FONT_PAGE_TITLE,
                    Route::Conversation.description(),
                    theme,
                )))
                .child(status_badge("Mock - balasan simulasi", theme)),
        )
        .child(content_area);

    if chat.error.is_some() || !chat.recoverable_errors.is_empty() {
        let mut banner = div()
            .id("conversation-error-banner")
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(theme.space_1))
            .px(px(theme.space_3))
            .py(px(theme.space_2))
            .rounded(px(theme.radius_md))
            .border_1()
            .border_color(theme.border_subtle)
            .bg(theme.destructive_bg)
            .role(Role::Alert);

        if let Some(error) = chat.error {
            banner = banner.child(
                div()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(FONT_CAPTION))
                    .line_height(px(FONT_BODY_LINE_HEIGHT))
                    .text_color(theme.error)
                    .child(error.to_string()),
            );
        }

        for warning in chat.recoverable_errors {
            banner = banner.child(
                div()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(FONT_CAPTION))
                    .line_height(px(FONT_BODY_LINE_HEIGHT))
                    .text_color(theme.error)
                    .child(warning.clone()),
            );
        }

        root = root.child(banner);
    }

    root.child(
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
                    .aria_label("Message composer")
                    .w_full()
                    .min_w_0()
                    .min_h(px(44.0))
                    .max_h(px(144.0))
                    .overflow_y_scroll()
                    .whitespace_normal()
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
                        "Write a message…".to_string()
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
