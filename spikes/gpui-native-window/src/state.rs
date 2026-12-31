#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavSection {
    Overview,
    Conversation,
    Settings,
}

impl NavSection {
    pub const ALL: [NavSection; 3] = [
        NavSection::Overview,
        NavSection::Conversation,
        NavSection::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            NavSection::Overview => "Overview",
            NavSection::Conversation => "Conversation",
            NavSection::Settings => "Settings",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            NavSection::Overview => "nav-overview",
            NavSection::Conversation => "nav-conversation",
            NavSection::Settings => "nav-settings",
        }
    }
}

#[derive(Debug)]
pub struct SpikeState {
    pub active_section: NavSection,
    pub counter: i32,
    pub heartbeat_ticks: u64,
    pub simulated_error: Option<String>,
}

impl Default for SpikeState {
    fn default() -> Self {
        Self {
            active_section: NavSection::Overview,
            counter: 0,
            heartbeat_ticks: 0,
            simulated_error: None,
        }
    }
}

impl SpikeState {
    pub fn select_section(&mut self, section: NavSection) {
        self.active_section = section;
    }

    pub fn increment(&mut self) {
        self.counter = self.counter.saturating_add(1);
    }

    pub fn decrement(&mut self) {
        self.counter = self.counter.saturating_sub(1);
    }

    pub fn reset_counter(&mut self) {
        self.counter = 0;
    }

    pub fn tick(&mut self) {
        self.heartbeat_ticks = self.heartbeat_ticks.saturating_add(1);
    }

    pub fn toggle_simulated_error(&mut self) {
        if self.simulated_error.is_some() {
            self.simulated_error = None;
        } else {
            self.simulated_error = Some(
                "Simulated error: engine binary not configured (expected in Spike A).".to_string(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_switches_active_section() {
        let mut state = SpikeState::default();
        assert_eq!(state.active_section, NavSection::Overview);

        state.select_section(NavSection::Conversation);
        assert_eq!(state.active_section, NavSection::Conversation);

        state.select_section(NavSection::Settings);
        assert_eq!(state.active_section, NavSection::Settings);
    }

    #[test]
    fn counter_updates_and_resets() {
        let mut state = SpikeState::default();
        state.increment();
        state.increment();
        assert_eq!(state.counter, 2);

        state.decrement();
        assert_eq!(state.counter, 1);

        state.reset_counter();
        assert_eq!(state.counter, 0);
    }

    #[test]
    fn heartbeat_increments() {
        let mut state = SpikeState::default();
        state.tick();
        state.tick();
        assert_eq!(state.heartbeat_ticks, 2);
    }

    #[test]
    fn simulated_error_toggles() {
        let mut state = SpikeState::default();
        assert!(state.simulated_error.is_none());

        state.toggle_simulated_error();
        assert!(state.simulated_error.is_some());

        state.toggle_simulated_error();
        assert!(state.simulated_error.is_none());
    }
}
