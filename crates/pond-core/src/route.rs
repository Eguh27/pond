#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Route {
    #[default]
    Overview,
    Conversation,
    Settings,
}

impl Route {
    pub const ALL: [Route; 3] = [Route::Overview, Route::Conversation, Route::Settings];

    pub fn label(self) -> &'static str {
        match self {
            Route::Overview => "Overview",
            Route::Conversation => "Conversation",
            Route::Settings => "Settings",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Route::Overview => "nav-overview",
            Route::Conversation => "nav-conversation",
            Route::Settings => "nav-settings",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Route::Overview => "Workspace status and foundation overview.",
            Route::Conversation => "Local conversation workspace with simulated offline responses.",
            Route::Settings => "Foundation details and planned configuration boundaries.",
        }
    }

    pub fn shortcut_hint(self) -> &'static str {
        match self {
            Route::Overview => "Ctrl+1",
            Route::Conversation => "Ctrl+2",
            Route::Settings => "Ctrl+3",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_route_is_overview() {
        assert_eq!(Route::default(), Route::Overview);
    }

    #[test]
    fn all_routes_have_distinct_ids_and_labels() {
        assert_eq!(Route::ALL.len(), 3);
        for (i, a) in Route::ALL.iter().enumerate() {
            assert!(!a.label().is_empty());
            assert!(!a.id().is_empty());
            assert!(!a.description().is_empty());
            assert!(!a.shortcut_hint().is_empty());
            for b in &Route::ALL[i + 1..] {
                assert_ne!(a.id(), b.id());
                assert_ne!(a.label(), b.label());
            }
        }
    }
}
