use serde::{Deserialize, Serialize};

/// Supported UI languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// English.
    #[default]
    En,
    /// Portuguese.
    Pt,
}

impl Language {
    /// Cycles to the next supported language.
    pub fn toggle(self) -> Self {
        match self {
            Self::En => Self::Pt,
            Self::Pt => Self::En,
        }
    }

    /// Short display code for UI badges.
    pub fn code(self) -> &'static str {
        match self {
            Self::En => "EN",
            Self::Pt => "PT",
        }
    }
}

/// Preferred UI color theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    /// Dark theme (default).
    #[default]
    Dark,
    /// Light theme.
    Light,
}

impl ThemeMode {
    /// Toggles between dark and light theme modes.
    pub fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

/// Static application metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppInfo {
    /// Human-readable application name.
    pub name: &'static str,
    /// Semantic version string from Cargo metadata.
    pub version: &'static str,
}

impl Default for AppInfo {
    fn default() -> Self {
        Self {
            name: "Yomu",
            version: env!("CARGO_PKG_VERSION"),
        }
    }
}

/// Core domain state independent of the UI toolkit.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppState {
    /// Static application metadata.
    pub info: AppInfo,
    /// Sample interactive counter value.
    pub counter: i64,
    /// Active UI language.
    pub language: Language,
}

impl AppState {
    /// Increments the sample counter.
    pub fn increment(&mut self) {
        self.counter = self.counter.saturating_add(1);
    }

    /// Decrements the sample counter.
    pub fn decrement(&mut self) {
        self.counter = self.counter.saturating_sub(1);
    }

    /// Resets the sample counter back to zero.
    pub fn reset_counter(&mut self) {
        self.counter = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counter_operations_are_consistent() {
        let mut state = AppState::default();
        assert_eq!(state.counter, 0);

        state.increment();
        state.increment();
        assert_eq!(state.counter, 2);

        state.decrement();
        assert_eq!(state.counter, 1);

        state.reset_counter();
        assert_eq!(state.counter, 0);
    }

    #[test]
    fn counter_saturates_at_bounds() {
        let mut state = AppState {
            counter: i64::MAX,
            ..Default::default()
        };
        state.increment();
        assert_eq!(state.counter, i64::MAX);

        state.counter = i64::MIN;
        state.decrement();
        assert_eq!(state.counter, i64::MIN);
    }

    #[test]
    fn language_toggle_round_trips() {
        assert_eq!(Language::En.toggle(), Language::Pt);
        assert_eq!(Language::Pt.toggle(), Language::En);
        assert_eq!(Language::En.code(), "EN");
        assert_eq!(Language::Pt.code(), "PT");
    }
}
