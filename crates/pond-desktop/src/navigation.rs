use gpui::{
    AnyElement, App, ClickEvent, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Window,
    div, px,
};

use crate::icons::{Icon, render_icon};
use crate::theme::{FONT_BODY, FONT_META, Theme};

/// Reusable sidebar navigation item primitive decoupled from `PondShell`.
pub fn nav_item(
    id: &'static str,
    label: &'static str,
    shortcut_hint: &'static str,
    icon: Icon,
    is_active: bool,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let bg = if is_active {
        theme.accent_selection
    } else {
        theme.transparent
    };
    let text_color = if is_active {
        theme.nav_active_text
    } else {
        theme.text_secondary
    };
    let icon_color = if is_active {
        theme.text_accent
    } else {
        theme.text_secondary
    };
    let hover_bg = if is_active {
        theme.accent_selection
    } else {
        theme.surface_hover
    };
    let pressed_bg = theme.surface_pressed;
    let hover_fg = if is_active {
        theme.nav_active_text
    } else {
        theme.text_primary
    };
    let focus_border = theme.focus_ring;

    div()
        .id(id)
        .focusable()
        .tab_stop(true)
        .role(Role::Button)
        .aria_label(label)
        .aria_selected(is_active)
        .aria_keyshortcuts(shortcut_hint)
        .w_full()
        .h(px(38.0))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(theme.space_2))
        .px(px(theme.space_3))
        .rounded(px(theme.radius_md))
        .border_2()
        .border_color(theme.transparent)
        .bg(bg)
        .hover(move |style| style.bg(hover_bg).text_color(hover_fg))
        .active(move |style| style.bg(pressed_bg))
        .focus_visible(move |style| style.border_color(focus_border))
        .cursor_pointer()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(theme.space_2))
                .child(render_icon(icon, 18.0, icon_color))
                .child(
                    div()
                        .text_size(px(FONT_BODY))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(text_color)
                        .child(label),
                ),
        )
        .child(
            div()
                .text_size(px(FONT_META))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if is_active {
                    theme.text_accent
                } else {
                    theme.text_muted
                })
                .child(shortcut_hint),
        )
        .on_click(on_click)
}

/// Reusable collapsible sidebar navigation group disclosure primitive.
///
/// Supports mouse click, `Enter`/`Space` activation (via GPUI `on_click`), and
/// `ArrowLeft`/`ArrowRight` (`"left"` / `"right"`) collapse/expand keys.
#[allow(clippy::too_many_arguments)]
pub fn nav_group(
    id: &'static str,
    label: &'static str,
    is_expanded: bool,
    collapsed_active_label: Option<&'static str>,
    focus_handle: &FocusHandle,
    theme: &Theme,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_set_expanded: impl Fn(bool, &mut Window, &mut App) + 'static,
    items: Vec<AnyElement>,
) -> impl IntoElement {
    let hover_bg = theme.surface_hover;
    let pressed_bg = theme.surface_pressed;
    let focus_border = theme.focus_ring;
    let chevron = if is_expanded {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let aria_label: SharedString = match collapsed_active_label {
        Some(active) => format!("{label} section, collapsed, active: {active}").into(),
        None => format!("{label} section").into(),
    };

    let mut header = div()
        .id(id)
        .track_focus(focus_handle)
        .tab_stop(true)
        .role(Role::Button)
        .aria_label(aria_label)
        .aria_expanded(is_expanded)
        .w_full()
        .h(px(28.0))
        .px(px(theme.space_2))
        .rounded(px(theme.radius_sm))
        .border_2()
        .border_color(theme.transparent)
        .hover(move |style| style.bg(hover_bg))
        .active(move |style| style.bg(pressed_bg))
        .focus_visible(move |style| style.border_color(focus_border))
        .cursor_pointer()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(theme.space_2))
        .on_click(on_toggle)
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let mods = &event.keystroke.modifiers;
            if mods.control || mods.alt || mods.platform {
                return;
            }
            match event.keystroke.key.as_str() {
                "left" if is_expanded => on_set_expanded(false, window, cx),
                "right" if !is_expanded => on_set_expanded(true, window, cx),
                _ => {}
            }
        })
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(theme.space_1))
                .child(render_icon(chevron, 14.0, theme.text_muted))
                .child(
                    div()
                        .text_size(px(FONT_META))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted)
                        .child(label.to_uppercase()),
                ),
        );

    if let Some(active_label) = collapsed_active_label {
        header = header.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(theme.space_1))
                .flex_shrink_0()
                .child(
                    div()
                        .size(px(6.0))
                        .rounded(px(theme.radius_full))
                        .bg(theme.accent_primary),
                )
                .child(
                    div()
                        .text_size(px(FONT_META))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_accent)
                        .child(active_label),
                ),
        );
    }

    let mut group = div().flex().flex_col().gap(px(theme.space_1)).child(header);

    if is_expanded {
        group = group.child(
            div()
                .id(SharedString::from(format!("{id}-items")))
                .role(Role::Group)
                .aria_label(label)
                .flex()
                .flex_col()
                .gap(px(theme.space_1))
                .children(items),
        );
    }

    group
}
