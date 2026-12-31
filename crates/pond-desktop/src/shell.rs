use gpui::{
    Context, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Render, Role, StatefulInteractiveElement, Styled, Window, actions, div, px,
};
use pond_core::{AppState, Route};

use crate::components::pond_mark_badge;
use crate::icons::{Icon, render_icon};
use crate::theme::{FONT_BODY, FONT_CAPTION, FONT_CARD_TITLE, FONT_META, SIDEBAR_WIDTH, Theme};
use crate::views::{conversation, overview, settings};

actions!(
    pond,
    [
        FocusNext,
        FocusPrev,
        GoOverview,
        GoConversation,
        GoSettings,
        Quit
    ]
);

pub struct PondShell {
    pub state: AppState,
    pub theme: Theme,
    pub root_focus: FocusHandle,
    pub composer_focus: FocusHandle,
}

impl PondShell {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            state: AppState::default(),
            theme: Theme::dark(),
            root_focus: cx.focus_handle(),
            composer_focus: cx.focus_handle().tab_stop(true),
        }
    }

    pub fn navigate_to(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.active_route() != route {
            self.state.navigate(route);
            // Refocus root so keyboard shortcuts remain active after unmounting
            // a focused control inside the previous view.
            self.root_focus.focus(window, cx);
            cx.notify();
        }
    }

    pub fn handle_composer_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let mods = &event.keystroke.modifiers;

        if key == "escape" {
            self.root_focus.focus(window, cx);
            cx.notify();
            return;
        }

        if key == "tab" || mods.control || mods.alt || mods.platform {
            return;
        }

        if key == "enter" {
            if mods.shift {
                self.state.append_newline();
            } else {
                self.state.attempt_send_draft();
            }
            cx.notify();
            return;
        }

        if key == "backspace" {
            self.state.backspace_draft();
            cx.notify();
            return;
        }

        if let Some(ch) = &event.keystroke.key_char {
            self.state.append_draft(ch);
            cx.notify();
        }
    }

    fn route_icon(route: Route) -> Icon {
        match route {
            Route::Overview => Icon::LayoutGrid,
            Route::Conversation => Icon::MessagesSquare,
            Route::Settings => Icon::Settings,
        }
    }

    fn render_sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        let active_route = self.state.active_route();
        let execution_label = self.state.execution_mode().label();
        let agent_label = self.state.agent_status().label();

        let mut nav_items = div().flex().flex_col().gap(px(theme.space_1));
        for route in Route::ALL {
            let is_active = active_route == route;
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

            nav_items = nav_items.child(
                div()
                    .id(route.id())
                    .focusable()
                    .tab_stop(true)
                    .role(Role::Button)
                    .aria_label(route.label())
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
                            .child(render_icon(Self::route_icon(route), 18.0, icon_color))
                            .child(
                                div()
                                    .text_size(px(FONT_BODY))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(text_color)
                                    .child(route.label()),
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
                            .child(route.shortcut_hint()),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.navigate_to(route, window, cx);
                    })),
            );
        }

        div()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .justify_between()
            .bg(theme.sidebar_bg)
            .border_r_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme.space_5))
                    .p(px(theme.space_4))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(theme.space_3))
                            .child(pond_mark_badge(34.0, 20.0, theme.radius_md, &theme))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(FONT_CARD_TITLE))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Pond"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(FONT_CAPTION))
                                            .text_color(theme.text_muted)
                                            .child("Workspace"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("primary-nav")
                            .role(Role::Navigation)
                            .aria_label("Primary navigation")
                            .child(nav_items),
                    ),
            )
            .child(
                div()
                    .p(px(theme.space_4))
                    .border_t_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(theme.space_1))
                    .child(
                        div()
                            .text_size(px(FONT_META))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_muted)
                            .child("EXECUTION MODE"),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_CAPTION))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .child(execution_label),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_CAPTION))
                            .text_color(theme.text_muted)
                            .child(format!("No sandbox · {agent_label}")),
                    ),
            )
    }

    fn render_content(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme;
        let is_scrollable_page =
            matches!(self.state.active_route(), Route::Overview | Route::Settings);

        let body = match self.state.active_route() {
            Route::Overview => {
                overview::render_overview(&self.state, &theme, cx).into_any_element()
            }
            Route::Conversation => conversation::render_conversation(
                &self.state,
                &theme,
                &self.composer_focus,
                window,
                cx,
            )
            .into_any_element(),
            Route::Settings => settings::render_settings(&self.state, &theme).into_any_element(),
        };

        let mut container = div()
            .id("pond-main")
            .flex_1()
            .min_w_0()
            .h_full()
            .role(Role::Main)
            .aria_label("Pond workspace")
            .p(px(theme.space_6))
            .bg(theme.app_bg);

        if is_scrollable_page {
            container = container.overflow_y_scroll();
        } else {
            container = container.overflow_hidden();
        }

        container.child(body)
    }
}

impl Render for PondShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let sidebar = self.render_sidebar(cx);
        let content = self.render_content(window, cx);

        div()
            .id("pond-root")
            .track_focus(&self.root_focus)
            .size_full()
            .flex()
            .flex_row()
            .bg(theme.app_bg)
            .text_color(theme.text_primary)
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| {
                window.focus_next(cx);
            }))
            .on_action(cx.listener(|_, _: &FocusPrev, window, cx| {
                window.focus_prev(cx);
            }))
            .on_action(cx.listener(|this, _: &GoOverview, window, cx| {
                this.navigate_to(Route::Overview, window, cx);
            }))
            .on_action(cx.listener(|this, _: &GoConversation, window, cx| {
                this.navigate_to(Route::Conversation, window, cx);
            }))
            .on_action(cx.listener(|this, _: &GoSettings, window, cx| {
                this.navigate_to(Route::Settings, window, cx);
            }))
            .on_action(cx.listener(|_, _: &Quit, _, cx| {
                cx.quit();
            }))
            .child(sidebar)
            .child(content)
    }
}
