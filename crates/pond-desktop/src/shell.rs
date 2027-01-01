use gpui::{
    Context, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Render, Role, StatefulInteractiveElement, Styled, Window, actions, div, px,
};
use pond_core::{AppState, Route};

use crate::components::pond_mark_badge;
use crate::icons::Icon;
use crate::navigation::{nav_group, nav_item};
use crate::theme::{FONT_CAPTION, FONT_CARD_TITLE, FONT_META, SIDEBAR_WIDTH, Theme};
use crate::ui_state::{NavGroupId, UiShellState};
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
    pub ui_state: UiShellState,
    pub theme: Theme,
    pub root_focus: FocusHandle,
    pub composer_focus: FocusHandle,
    workspace_group_focus: FocusHandle,
    system_group_focus: FocusHandle,
}

impl PondShell {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            state: AppState::default(),
            ui_state: UiShellState::default(),
            theme: Theme::dark(),
            root_focus: cx.focus_handle(),
            composer_focus: cx.focus_handle().tab_stop(true),
            workspace_group_focus: cx.focus_handle().tab_stop(true),
            system_group_focus: cx.focus_handle().tab_stop(true),
        }
    }

    fn group_focus(&self, group: NavGroupId) -> &FocusHandle {
        match group {
            NavGroupId::Workspace => &self.workspace_group_focus,
            NavGroupId::System => &self.system_group_focus,
        }
    }

    pub fn set_nav_group_expanded(
        &mut self,
        group: NavGroupId,
        expanded: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.ui_state.set_group_expanded(group, expanded) {
            return;
        }
        // Keep focus on the disclosure header when collapsing so hiding a
        // focused child route item never strands keyboard shortcuts.
        if !expanded {
            self.group_focus(group).focus(window, cx);
        }
        cx.notify();
    }

    pub fn toggle_nav_group(
        &mut self,
        group: NavGroupId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let expanded = self.ui_state.toggle_group(group);
        if !expanded {
            self.group_focus(group).focus(window, cx);
        }
        cx.notify();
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

        let mut nav_groups = div().flex().flex_col().gap(px(theme.space_4));
        for group in NavGroupId::ALL {
            let is_expanded = self.ui_state.is_group_expanded(group);
            let collapsed_active_label = self
                .ui_state
                .active_route_in_collapsed_group(group, active_route)
                .map(Route::label);

            let items = if is_expanded {
                group
                    .routes()
                    .iter()
                    .map(|&route| {
                        nav_item(
                            route.id(),
                            route.label(),
                            route.shortcut_hint(),
                            Self::route_icon(route),
                            active_route == route,
                            &theme,
                            cx.listener(move |this, _, window, cx| {
                                this.navigate_to(route, window, cx);
                            }),
                        )
                        .into_any_element()
                    })
                    .collect()
            } else {
                Vec::new()
            };

            let shell_entity = cx.entity().downgrade();
            nav_groups = nav_groups.child(nav_group(
                group.id(),
                group.label(),
                is_expanded,
                collapsed_active_label,
                self.group_focus(group),
                &theme,
                cx.listener(move |this, _, window, cx| {
                    this.toggle_nav_group(group, window, cx);
                }),
                move |expanded, window, cx| {
                    let _ = shell_entity.update(cx, |this, cx| {
                        this.set_nav_group_expanded(group, expanded, window, cx);
                    });
                },
                items,
            ));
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
                    .id("sidebar-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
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
                            .child(nav_groups),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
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
