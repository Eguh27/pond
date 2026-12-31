use gpui::{
    App, ClickEvent, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::theme::Theme;

/// Compact geometric ripple mark rendered with pure GPUI elements (no external assets).
pub fn pond_brand_mark(theme: &Theme) -> impl IntoElement {
    div()
        .size(px(20.0))
        .rounded(px(theme.radius_full))
        .border_1()
        .border_color(theme.accent_subtle)
        .bg(theme.bg_active_nav)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .child(
            div()
                .size(px(6.0))
                .rounded(px(theme.radius_full))
                .bg(theme.accent_subtle),
        )
}

pub fn status_dot(color: Rgba, theme: &Theme) -> impl IntoElement {
    div()
        .size(px(8.0))
        .rounded(px(theme.radius_full))
        .bg(color)
        .flex_shrink_0()
}

pub fn panel(theme: &Theme) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(theme.space_3))
        .p(px(theme.space_4))
        .rounded(px(theme.radius_md))
        .border_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_surface)
}

pub fn panel_title(title: &'static str, theme: &Theme) -> impl IntoElement {
    div()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_primary)
        .child(title)
}

pub fn page_heading(
    title: &'static str,
    subtitle: &'static str,
    theme: &Theme,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(theme.space_1))
        .pb(px(theme.space_4))
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .id(title)
                .role(Role::Heading)
                .aria_label(title)
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(title),
        )
        .child(
            div()
                .text_sm()
                .text_color(theme.text_secondary)
                .child(subtitle),
        )
}

pub fn info_row(
    label: &'static str,
    value: impl Into<SharedString>,
    theme: &Theme,
) -> impl IntoElement {
    let value = value.into();
    div()
        .w_full()
        .flex()
        .flex_row()
        .items_start()
        .justify_between()
        .gap(px(theme.space_4))
        .text_sm()
        .child(
            div()
                .flex_shrink_0()
                .text_color(theme.text_secondary)
                .child(label),
        )
        .child(
            div()
                .min_w_0()
                .text_right()
                .text_color(theme.text_primary)
                .text_ellipsis()
                .child(value),
        )
}

pub fn primary_button(
    id: &'static str,
    label: &'static str,
    aria_label: &'static str,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = theme.accent_hover;
    let focus_border = theme.border_focus;

    div()
        .id(id)
        .focusable()
        .tab_stop(true)
        .role(Role::Button)
        .aria_label(aria_label)
        .px(px(theme.space_4))
        .py(px(theme.space_2))
        .rounded(px(theme.radius_sm))
        .border_1()
        .border_color(theme.accent_solid)
        .bg(theme.accent_solid)
        .hover(move |style| style.bg(hover_bg).border_color(hover_bg))
        .focus_visible(move |style| style.border_color(focus_border))
        .cursor_pointer()
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.text_on_accent)
        .on_click(on_click)
        .child(label)
}

pub fn secondary_button(
    id: &'static str,
    label: &'static str,
    aria_label: &'static str,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = theme.bg_hover;
    let focus_border = theme.border_focus;

    div()
        .id(id)
        .focusable()
        .tab_stop(true)
        .role(Role::Button)
        .aria_label(aria_label)
        .px(px(theme.space_3))
        .py(px(theme.space_2))
        .rounded(px(theme.radius_sm))
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.bg_canvas)
        .hover(move |style| style.bg(hover_bg))
        .focus_visible(move |style| style.border_color(focus_border))
        .cursor_pointer()
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.text_secondary)
        .on_click(on_click)
        .child(label)
}
