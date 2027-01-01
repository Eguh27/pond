use gpui::{
    Context, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, Role, ScrollHandle, StatefulInteractiveElement, Styled, Window, div, px,
};
use pond_core::{AppState, Route, SessionPhase, TranscriptRecord};

use crate::components::{
    ghost_destructive_button, page_header, pond_mark_badge, secondary_button, send_button,
    status_badge,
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
    pub is_failed: bool,
    pub assistant_label: &'static str,
    pub is_simulated: bool,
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
    let can_send = chat.phase == Some(SessionPhase::Ready)
        && !chat.is_busy
        && !chat.is_failed
        && !draft.trim().is_empty();
    let can_stop = matches!(
        chat.phase,
        Some(SessionPhase::Streaming | SessionPhase::AwaitingPermission)
    );
    let show_restart = chat.is_failed || chat.phase.is_none();

    let (status_text, status_color) = match chat.phase {
        Some(SessionPhase::Starting) => (
            format!("{} starting…", chat.assistant_label),
            theme.text_accent,
        ),
        Some(SessionPhase::AwaitingPermission) => (
            format!("{} waiting for permission…", chat.assistant_label),
            theme.text_accent,
        ),
        Some(SessionPhase::Cancelling) => (
            format!("Stopping {}…", chat.assistant_label),
            theme.text_accent,
        ),
        Some(_) if chat.is_busy => (
            format!("{} responding…", chat.assistant_label),
            theme.text_accent,
        ),
        Some(SessionPhase::Ready) if !chat.is_failed => (
            format!(
                "{} ready · Enter to send · Shift+Enter for newline",
                chat.assistant_label
            ),
            theme.text_muted,
        ),
        Some(SessionPhase::Error) => (
            format!("{} stopped with error", chat.assistant_label),
            theme.error,
        ),
        Some(phase) => (phase.label().to_string(), theme.text_muted),
        None => (format!("{} unavailable", chat.assistant_label), theme.error),
    };

    let (send_tooltip, send_aria_label) = if can_send {
        ("Send message (Enter)", "Send message")
    } else if chat.phase == Some(SessionPhase::AwaitingPermission) {
        (
            "Respond to the permission dialog first",
            "Send unavailable while awaiting permission",
        )
    } else if chat.is_busy {
        (
            "Wait for current reply to finish",
            "Send unavailable while streaming",
        )
    } else if chat.phase != Some(SessionPhase::Ready) || chat.is_failed {
        (
            "Session not ready",
            "Send unavailable while session is not ready",
        )
    } else {
        (
            "Type a message to send",
            "Send unavailable for empty message",
        )
    };

    let badge_label = if chat.is_simulated {
        "Mock - balasan simulasi"
    } else {
        chat.assistant_label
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

    if can_stop {
        composer_actions = composer_actions.child(secondary_button(
            "composer-stop",
            "Stop",
            None,
            "Stop current reply",
            theme,
            cx.listener(|this, _, _, cx| {
                this.cancel_turn(cx);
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
                    .child(if chat.is_simulated {
                        "Send a message to preview simulated streaming replies locally."
                    } else {
                        "Send a message to work with the active agent in this workspace."
                    }),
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
            chat.assistant_label,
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
                .child(status_badge(badge_label, theme)),
        )
        .child(content_area);

    if chat.error.is_some() || !chat.recoverable_errors.is_empty() || show_restart {
        let mut banner = div()
            .id("conversation-error-banner")
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(theme.space_2))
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

        if show_restart {
            banner = banner.child(div().flex().flex_row().items_center().justify_end().child(
                secondary_button(
                    "conversation-restart",
                    "Mulai ulang sesi",
                    None,
                    "Restart chat session",
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.restart_session(cx);
                    }),
                ),
            ));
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
