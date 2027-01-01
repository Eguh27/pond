use pond_core::Route;

/// Approved MVP sidebar navigation groups (`ADR-008`).
///
/// Only groups with active MVP destinations exist here; future groups
/// (`Resources`, `Command Center`) are intentionally omitted until real
/// destinations are implemented.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavGroupId {
    Workspace,
    System,
}

impl NavGroupId {
    pub const ALL: [NavGroupId; 2] = [NavGroupId::Workspace, NavGroupId::System];

    pub fn id(self) -> &'static str {
        match self {
            NavGroupId::Workspace => "nav-group-workspace",
            NavGroupId::System => "nav-group-system",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            NavGroupId::Workspace => "Workspace",
            NavGroupId::System => "System",
        }
    }

    pub fn routes(self) -> &'static [Route] {
        match self {
            NavGroupId::Workspace => &[Route::Overview, Route::Conversation],
            NavGroupId::System => &[Route::Settings],
        }
    }

    pub fn contains(self, route: Route) -> bool {
        self.routes().contains(&route)
    }

    #[cfg(test)]
    pub fn for_route(route: Route) -> NavGroupId {
        match route {
            Route::Overview | Route::Conversation => NavGroupId::Workspace,
            Route::Settings => NavGroupId::System,
        }
    }
}

/// Ephemeral presentation state owned by `pond-desktop`, kept strictly separate
/// from `pond-core` domain state (`AppState`, `PondConfig`, `Session`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiShellState {
    workspace_expanded: bool,
    system_expanded: bool,
}

impl Default for UiShellState {
    fn default() -> Self {
        Self {
            workspace_expanded: true,
            system_expanded: true,
        }
    }
}

impl UiShellState {
    pub fn is_group_expanded(&self, group: NavGroupId) -> bool {
        match group {
            NavGroupId::Workspace => self.workspace_expanded,
            NavGroupId::System => self.system_expanded,
        }
    }

    /// Sets a group's expansion state. Returns `true` when the state changed.
    pub fn set_group_expanded(&mut self, group: NavGroupId, expanded: bool) -> bool {
        let slot = match group {
            NavGroupId::Workspace => &mut self.workspace_expanded,
            NavGroupId::System => &mut self.system_expanded,
        };
        if *slot == expanded {
            return false;
        }
        *slot = expanded;
        true
    }

    /// Toggles a group's expansion state independently and returns the new state.
    pub fn toggle_group(&mut self, group: NavGroupId) -> bool {
        let next = !self.is_group_expanded(group);
        self.set_group_expanded(group, next);
        next
    }

    /// Returns `Some(active_route)` when `active_route` belongs to `group` and
    /// `group` is currently collapsed, so the active destination stays visible.
    pub fn active_route_in_collapsed_group(
        &self,
        group: NavGroupId,
        active_route: Route,
    ) -> Option<Route> {
        if !self.is_group_expanded(group) && group.contains(active_route) {
            Some(active_route)
        } else {
            None
        }
    }

    #[cfg(test)]
    pub fn visible_routes(&self) -> Vec<Route> {
        let mut routes = Vec::new();
        for group in NavGroupId::ALL {
            if self.is_group_expanded(group) {
                routes.extend_from_slice(group.routes());
            }
        }
        routes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pond_core::AppState;

    #[test]
    fn defaults_expand_all_groups_and_cover_every_route_uniquely() {
        let ui = UiShellState::default();
        assert!(ui.is_group_expanded(NavGroupId::Workspace));
        assert!(ui.is_group_expanded(NavGroupId::System));
        assert_eq!(
            ui.visible_routes(),
            vec![Route::Overview, Route::Conversation, Route::Settings]
        );

        let mut covered = Vec::new();
        for group in NavGroupId::ALL {
            for &route in group.routes() {
                assert_eq!(NavGroupId::for_route(route), group);
                assert!(group.contains(route));
                assert!(!covered.contains(&route));
                covered.push(route);
            }
        }
        assert_eq!(covered.len(), Route::ALL.len());
    }

    #[test]
    fn groups_collapse_and_expand_independently() {
        let mut ui = UiShellState::default();

        assert!(!ui.toggle_group(NavGroupId::Workspace));
        assert!(!ui.is_group_expanded(NavGroupId::Workspace));
        assert!(ui.is_group_expanded(NavGroupId::System));
        assert_eq!(ui.visible_routes(), vec![Route::Settings]);

        // No-op set returns false and leaves other group untouched.
        assert!(!ui.set_group_expanded(NavGroupId::Workspace, false));
        assert!(ui.is_group_expanded(NavGroupId::System));

        // Collapse System independently.
        assert!(ui.set_group_expanded(NavGroupId::System, false));
        assert!(!ui.is_group_expanded(NavGroupId::Workspace));
        assert!(!ui.is_group_expanded(NavGroupId::System));
        assert!(ui.visible_routes().is_empty());

        // Re-expand Workspace without affecting System.
        assert!(ui.toggle_group(NavGroupId::Workspace));
        assert!(ui.is_group_expanded(NavGroupId::Workspace));
        assert!(!ui.is_group_expanded(NavGroupId::System));
        assert_eq!(
            ui.visible_routes(),
            vec![Route::Overview, Route::Conversation]
        );
    }

    #[test]
    fn collapsing_group_preserves_active_route_and_draft_state() {
        let mut app = AppState::new(None);
        let mut ui = UiShellState::default();

        app.navigate(Route::Conversation);
        app.append_draft("local draft preserved");

        assert!(!ui.toggle_group(NavGroupId::Workspace));
        assert_eq!(app.active_route(), Route::Conversation);
        assert_eq!(app.conversation_draft(), "local draft preserved");
        assert_eq!(
            ui.active_route_in_collapsed_group(NavGroupId::Workspace, app.active_route()),
            Some(Route::Conversation)
        );
        assert_eq!(
            ui.active_route_in_collapsed_group(NavGroupId::System, app.active_route()),
            None
        );

        // Expanding clears the collapsed indicator while preserving route and draft.
        assert!(ui.toggle_group(NavGroupId::Workspace));
        assert_eq!(app.active_route(), Route::Conversation);
        assert_eq!(app.conversation_draft(), "local draft preserved");
        assert_eq!(
            ui.active_route_in_collapsed_group(NavGroupId::Workspace, app.active_route()),
            None
        );

        // Same invariant holds for System / Settings.
        app.navigate(Route::Settings);
        assert!(!ui.toggle_group(NavGroupId::System));
        assert_eq!(app.active_route(), Route::Settings);
        assert_eq!(
            ui.active_route_in_collapsed_group(NavGroupId::System, app.active_route()),
            Some(Route::Settings)
        );
    }

    #[test]
    fn selecting_route_inside_collapsed_group_updates_collapsed_indicator() {
        let mut app = AppState::new(None);
        let mut ui = UiShellState::default();

        ui.set_group_expanded(NavGroupId::Workspace, false);
        ui.set_group_expanded(NavGroupId::System, false);

        app.navigate(Route::Overview);
        assert_eq!(
            ui.active_route_in_collapsed_group(NavGroupId::Workspace, app.active_route()),
            Some(Route::Overview)
        );
        assert_eq!(
            ui.active_route_in_collapsed_group(NavGroupId::System, app.active_route()),
            None
        );

        app.navigate(Route::Settings);
        assert_eq!(
            ui.active_route_in_collapsed_group(NavGroupId::Workspace, app.active_route()),
            None
        );
        assert_eq!(
            ui.active_route_in_collapsed_group(NavGroupId::System, app.active_route()),
            Some(Route::Settings)
        );
    }
}
