use gpui::{
    App, AppContext, ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::icons::{Icon, render_icon};
use crate::theme::{
    FONT_BODY, FONT_BODY_LINE_HEIGHT, FONT_CAPTION, FONT_CODE, FONT_META, FONT_MONO_FAMILY,
    FONT_SECTION, Theme,
};

struct TooltipText {
    text: SharedString,
    theme: Theme,
}

impl Render for TooltipText {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(self.theme.space_2))
            .py(px(self.theme.space_1))
            .rounded(px(self.theme.radius_sm))
            .border_1()
            .border_color(self.theme.border_default)
            .bg(self.theme.surface_elevated)
            .text_size(px(FONT_CAPTION))
            .text_color(self.theme.text_primary)
            .child(self.text.clone())
    }
}

pub fn pond_mark_badge(
    container_px: f32,
    icon_px: f32,
    radius_px: f32,
    theme: &Theme,
) -> impl IntoElement {
    div()
        .size(px(container_px))
        .rounded(px(radius_px))
        .border_1()
        .border_color(theme.surface_active)
        .bg(theme.accent_soft)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .child(render_icon(Icon::PondRipple, icon_px, theme.text_accent))
}

pub fn surface_card(theme: &Theme) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(theme.space_4))
        .p(px(theme.space_5))
        .rounded(px(theme.radius_lg))
        .border_1()
        .border_color(theme.border_subtle)
        .bg(theme.surface)
}

pub fn section_header(title: &'static str, theme: &Theme) -> impl IntoElement {
    div()
        .text_size(px(FONT_SECTION))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_primary)
        .child(title)
}

pub fn page_header(
    eyebrow: Option<&'static str>,
    title: &'static str,
    title_size: f32,
    subtitle: &'static str,
    theme: &Theme,
) -> impl IntoElement {
    let mut header = div().flex().flex_col().gap(px(theme.space_1));
    if let Some(eyebrow) = eyebrow {
        header = header.child(
            div()
                .text_size(px(FONT_META))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text_muted)
                .child(eyebrow),
        );
    }
    header
        .child(
            div()
                .id(title)
                .role(Role::Heading)
                .aria_label(title)
                .text_size(px(title_size))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(title),
        )
        .child(
            div()
                .text_size(px(FONT_BODY))
                .line_height(px(FONT_BODY_LINE_HEIGHT))
                .text_color(theme.text_secondary)
                .child(subtitle),
        )
}

pub fn status_badge(label: &'static str, theme: &Theme) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(theme.space_2))
        .px(px(theme.space_2))
        .py(px(theme.space_1))
        .rounded(px(theme.radius_sm))
        .border_1()
        .border_color(theme.border_subtle)
        .bg(theme.surface_elevated)
        .flex_shrink_0()
        .child(
            div()
                .size(px(6.0))
                .rounded(px(theme.radius_full))
                .bg(theme.text_muted),
        )
        .child(
            div()
                .text_size(px(FONT_CAPTION))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text_secondary)
                .child(label),
        )
}

pub fn info_row(
    label: &'static str,
    value: impl Into<SharedString>,
    monospace: bool,
    show_divider: bool,
    theme: &Theme,
) -> impl IntoElement {
    let mut row = div()
        .w_full()
        .flex()
        .flex_row()
        .items_start()
        .justify_between()
        .gap(px(theme.space_4));

    if show_divider {
        row = row
            .pt(px(theme.space_3))
            .border_t_1()
            .border_color(theme.border_subtle);
    }

    let mut value_el = div()
        .min_w_0()
        .flex_1()
        .text_right()
        .text_color(theme.text_primary)
        .child(value.into());
    value_el = if monospace {
        value_el
            .font_family(FONT_MONO_FAMILY)
            .text_size(px(FONT_CODE))
    } else {
        value_el
            .text_size(px(FONT_BODY))
            .line_height(px(FONT_BODY_LINE_HEIGHT))
    };

    row.child(
        div()
            .flex_shrink_0()
            .text_size(px(FONT_BODY))
            .text_color(theme.text_secondary)
            .child(label),
    )
    .child(value_el)
}

pub fn primary_button(
    id: &'static str,
    label: &'static str,
    icon: Option<Icon>,
    large: bool,
    aria_label: &'static str,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = theme.accent_hover;
    let pressed_bg = theme.accent_pressed;
    let focus_border = theme.focus_ring_on_accent;
    let height = if large { 44.0 } else { 36.0 };
    let pad_x = if large { theme.space_5 } else { theme.space_4 };

    let mut button = div()
        .id(id)
        .focusable()
        .tab_stop(true)
        .role(Role::Button)
        .aria_label(aria_label)
        .h(px(height))
        .px(px(pad_x))
        .rounded(px(theme.radius_md))
        .border_2()
        .border_color(theme.transparent)
        .bg(theme.accent_primary)
        .hover(move |style| style.bg(hover_bg))
        .active(move |style| style.bg(pressed_bg))
        .focus_visible(move |style| style.border_color(focus_border))
        .cursor_pointer()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(theme.space_2))
        .text_size(px(FONT_BODY))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.text_on_accent)
        .on_click(on_click);

    if let Some(icon) = icon {
        button = button.child(render_icon(icon, 16.0, theme.text_on_accent));
    }
    button.child(label)
}

pub fn secondary_button(
    id: &'static str,
    label: &'static str,
    icon: Option<Icon>,
    aria_label: &'static str,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = theme.surface_hover;
    let pressed_bg = theme.surface_pressed;
    let focus_border = theme.focus_ring;

    let mut button = div()
        .id(id)
        .focusable()
        .tab_stop(true)
        .role(Role::Button)
        .aria_label(aria_label)
        .h(px(36.0))
        .px(px(theme.space_3))
        .rounded(px(theme.radius_md))
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.surface_elevated)
        .hover(move |style| style.bg(hover_bg))
        .active(move |style| style.bg(pressed_bg))
        .focus_visible(move |style| style.border_color(focus_border))
        .cursor_pointer()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(theme.space_2))
        .text_size(px(FONT_BODY))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.text_primary)
        .on_click(on_click);

    if let Some(icon) = icon {
        button = button.child(render_icon(icon, 16.0, theme.text_secondary));
    }
    button.child(label)
}

pub fn ghost_destructive_button(
    id: &'static str,
    label: &'static str,
    icon: Icon,
    aria_label: &'static str,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = theme.destructive_bg;
    let pressed_bg = theme.destructive_pressed;
    let hover_fg = theme.error;
    let focus_border = theme.focus_ring;

    div()
        .id(id)
        .focusable()
        .tab_stop(true)
        .role(Role::Button)
        .aria_label(aria_label)
        .h(px(36.0))
        .px(px(theme.space_3))
        .rounded(px(theme.radius_md))
        .border_2()
        .border_color(theme.transparent)
        .bg(theme.transparent)
        .hover(move |style| style.bg(hover_bg).text_color(hover_fg))
        .active(move |style| style.bg(pressed_bg).text_color(hover_fg))
        .focus_visible(move |style| style.border_color(focus_border))
        .cursor_pointer()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(theme.space_2))
        .text_size(px(FONT_BODY))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.text_secondary)
        .on_click(on_click)
        .child(render_icon(icon, 16.0, theme.text_secondary))
        .child(label)
}

pub fn send_button(
    id: &'static str,
    enabled: bool,
    tooltip_label: &'static str,
    aria_label: &'static str,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let tooltip_theme = *theme;
    let hover_bg = theme.accent_hover;
    let pressed_bg = theme.accent_pressed;
    let focus_border_enabled = theme.focus_ring_on_accent;
    let focus_border_disabled = theme.focus_ring;

    let mut button = div()
        .id(id)
        .role(Role::Button)
        .aria_label(aria_label)
        .size(px(36.0))
        .flex_shrink_0()
        .rounded(px(theme.radius_md))
        .flex()
        .items_center()
        .justify_center()
        .tooltip(move |_window, cx| {
            cx.new(|_| TooltipText {
                text: SharedString::from(tooltip_label),
                theme: tooltip_theme,
            })
            .into()
        });

    if enabled {
        button = button
            .focusable()
            .tab_stop(true)
            .border_2()
            .border_color(theme.transparent)
            .bg(theme.accent_primary)
            .hover(move |style| style.bg(hover_bg))
            .active(move |style| style.bg(pressed_bg))
            .focus_visible(move |style| style.border_color(focus_border_enabled))
            .cursor_pointer()
            .on_click(on_click)
            .child(render_icon(Icon::ArrowUp, 16.0, theme.text_on_accent));
    } else {
        button = button
            .border_1()
            .border_color(theme.border_strong)
            .bg(theme.surface_elevated)
            .focus_visible(move |style| style.border_color(focus_border_disabled))
            .child(render_icon(Icon::ArrowUp, 16.0, theme.text_muted));
    }

    button
}
