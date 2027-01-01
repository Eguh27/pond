use gpui::{
    FontWeight, InteractiveElement, IntoElement, ParentElement, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, div, px, relative,
};
use pond_core::{TranscriptEntryKind, TranscriptRecord};

use crate::theme::{FONT_BODY, FONT_BODY_LINE_HEIGHT, FONT_META, Theme};

/// Scrollable list of finalized messages followed by optional in-flight streaming text.
pub fn message_list(
    messages: &[TranscriptRecord],
    streaming_text: &str,
    assistant_label: &'static str,
    scroll_handle: &ScrollHandle,
    theme: &Theme,
) -> impl IntoElement {
    let mut list = div()
        .id("conversation-message-list")
        .track_scroll(scroll_handle)
        .flex_1()
        .min_h_0()
        .w_full()
        .min_w_0()
        .overflow_y_scroll()
        .role(Role::Region)
        .aria_label("Conversation messages")
        .flex()
        .flex_col()
        .gap(px(theme.space_3))
        .pr(px(theme.space_2));

    for record in messages {
        let (sender_label, is_user) = match record.kind() {
            TranscriptEntryKind::UserMessage => ("You", true),
            TranscriptEntryKind::AssistantMessage => (assistant_label, false),
        };
        list = list.child(message_bubble(
            sender_label,
            record.text().to_string(),
            is_user,
            false,
            theme,
        ));
    }

    if !streaming_text.is_empty() {
        list = list.child(message_bubble(
            format!("{assistant_label} · Streaming"),
            streaming_text.to_string(),
            false,
            true,
            theme,
        ));
    }

    list
}

fn message_bubble(
    sender_label: impl Into<SharedString>,
    body: String,
    is_user: bool,
    is_streaming: bool,
    theme: &Theme,
) -> impl IntoElement {
    let (bg, border, label_color, text_color) = if is_user {
        (
            theme.accent_selection,
            theme.surface_active,
            theme.text_accent,
            theme.nav_active_text,
        )
    } else {
        (
            theme.surface,
            if is_streaming {
                theme.focus_ring
            } else {
                theme.border_subtle
            },
            if is_streaming {
                theme.text_accent
            } else {
                theme.text_muted
            },
            theme.text_primary,
        )
    };

    let mut row = div().w_full().min_w_0().flex().flex_row();
    row = if is_user {
        row.justify_end()
    } else {
        row.justify_start()
    };

    row.child(
        div()
            .max_w(relative(0.85))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(theme.space_1))
            .px(px(theme.space_4))
            .py(px(theme.space_3))
            .rounded(px(theme.radius_lg))
            .border_1()
            .border_color(border)
            .bg(bg)
            .child(
                div()
                    .text_size(px(FONT_META))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(label_color)
                    .child(sender_label.into()),
            )
            .child(
                div()
                    .min_w_0()
                    .max_w_full()
                    .whitespace_normal()
                    .text_size(px(FONT_BODY))
                    .line_height(px(FONT_BODY_LINE_HEIGHT))
                    .text_color(text_color)
                    .child(body),
            ),
    )
}
