//! The app's state and logic, shared by every platform.
//!
//! A platform holds a [`Focus`] and sends it [`FocusEvent`]s,
//! then draws the [`FocusView`] it gets back
//! and performs the [`FocusEffect`]s.
//!
//! Nothing here does I/O, so `cargo test` reaches all of it.

mod colour;
mod focus;
mod settings;
mod shell;
mod theme;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub use colour::{Colour, Contrast, Opacity, Share};
pub use focus::{
    Announcement, DayView, FocusEffect, FocusEvent, FocusFrame, FocusMachine, FocusStep, FocusView,
    LENGTHS as FOCUS_LENGTHS, LengthChoice, Moment, Session, UtcOffset, VERSION as FOCUS_VERSION,
    focus_ahead,
};
pub use settings::{
    Appearance, Settings, SettingsEffect, SettingsEvent, SettingsMachine, SettingsStep,
    VERSION as SETTINGS_VERSION,
};
pub use shell::{
    BarStyle, GlyphName, Length, Screen, ScreenLink, ShellMachine, Shortcut, TabItem, TextSize,
    bar_style, link_to, shortcuts,
};
pub use theme::{BarColours, Theme, theme};

uniffi::setup_scaffolding!();

mod app {
    include!(concat!(env!("OUT_DIR"), "/app.rs"));
}

/// How the app is named and versioned, as `app.toml` has it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AppInfo {
    pub name: String,
    pub id: String,
    pub version: String,
    pub build: u32,
}

#[uniffi::export]
#[must_use]
pub fn app_info() -> AppInfo {
    AppInfo {
        name: app::NAME.to_owned(),
        id: app::ID.to_owned(),
        version: app::VERSION.to_owned(),
        build: app::BUILD,
    }
}

/// The focus timer. Safe to call from any thread.
#[derive(Debug, uniffi::Object)]
pub struct Focus {
    machine: Mutex<FocusMachine>,
}

#[uniffi::export]
impl Focus {
    /// `stored` is the text last saved, if any was.
    #[uniffi::constructor]
    #[must_use]
    // The bindings hand strings over by value.
    #[allow(clippy::needless_pass_by_value)]
    pub fn new(stored: Option<String>) -> Arc<Self> {
        Arc::new(Self {
            machine: Mutex::new(FocusMachine::open(stored.as_deref())),
        })
    }

    pub fn handle(&self, event: FocusEvent, now: Moment) -> FocusStep {
        self.machine().handle(event, now)
    }
}

impl Focus {
    /// A panic under the lock leaves plain data behind,
    /// which is still good to use.
    fn machine(&self) -> MutexGuard<'_, FocusMachine> {
        self.machine.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The app's frame: its screens and the bar of tabs.
#[derive(Debug, Default, uniffi::Object)]
pub struct Shell {
    machine: Mutex<ShellMachine>,
}

#[uniffi::export]
impl Shell {
    #[uniffi::constructor]
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// In the bar's order, one of them selected.
    #[must_use]
    pub fn tabs(&self) -> Vec<TabItem> {
        self.frame().tabs()
    }

    /// Returns the tabs as they now are.
    pub fn select(&self, screen: Screen) -> Vec<TabItem> {
        let mut frame = self.frame();
        frame.select(screen);
        frame.tabs()
    }

    /// Selects the screen `link` names, or none if it names none.
    /// Returns the tabs as they now are.
    // The bindings hand strings over by value.
    #[allow(clippy::needless_pass_by_value)]
    pub fn open(&self, link: ScreenLink) -> Vec<TabItem> {
        let mut frame = self.frame();
        frame.open(&link);
        frame.tabs()
    }
}

impl Shell {
    fn frame(&self) -> MutexGuard<'_, ShellMachine> {
        self.machine.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The person's [`Settings`].
#[derive(Debug, uniffi::Object)]
pub struct Preferences {
    machine: Mutex<SettingsMachine>,
}

#[uniffi::export]
impl Preferences {
    /// `stored` is the text last saved, if any was.
    #[uniffi::constructor]
    #[must_use]
    // The bindings hand strings over by value.
    #[allow(clippy::needless_pass_by_value)]
    pub fn new(stored: Option<String>) -> Arc<Self> {
        Arc::new(Self {
            machine: Mutex::new(SettingsMachine::open(stored.as_deref())),
        })
    }

    /// To be called once, when the app starts.
    pub fn start(&self) -> SettingsStep {
        self.machine().start()
    }

    pub fn handle(&self, event: SettingsEvent) -> SettingsStep {
        self.machine().handle(event)
    }
}

impl Preferences {
    fn machine(&self) -> MutexGuard<'_, SettingsMachine> {
        self.machine.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_is_named_as_app_toml_names_it() {
        let path = app_config::AppConfig::workspace_path();
        let app = app_config::AppConfig::load(&path)
            .expect("app.toml loads")
            .app;
        let info = app_info();
        assert_eq!(info.name, app.name);
        assert_eq!(info.id, app.id);
        assert_eq!(info.version, app.version);
        assert_eq!(info.build, app.build);
    }
}
