//! The app's state and logic, shared by every platform.
//!
//! A shell holds a [`Core`] and sends it [`Event`]s,
//! then draws the [`ViewState`] it gets back
//! and performs the [`Effect`]s.
//!
//! Nothing here does I/O, so `cargo test` reaches all of it.

mod colour;
mod lab;
mod machine;
mod settings;
mod shell;
mod theme;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use lab_protocol::{Uuid, ble, ranging};

pub use colour::{Colour, Contrast, Opacity, Share};
pub use settings::{
    Appearance, Settings, SettingsEffect, SettingsEvent, SettingsMachine, SettingsStep,
    VERSION as SETTINGS_VERSION,
};
pub use shell::{BarStyle, GlyphName, Length, Screen, ShellMachine, TabItem, TextSize, bar_style};
pub use theme::{BarColours, Theme, theme};

pub use lab::{
    Acceleration, Attempt, FiraSession, LabEffect, LabEvent, LabMachine, LabStep, LabView, Link,
    Radio, Ranger, Ranging, ReaderId, ReaderView, RotationRate, Trend, Trigger,
};
pub use machine::{Effect, Event, LockState, Machine, RELOCK_AFTER, Step, TimerId, ViewState};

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

/// Safe to call from any thread.
#[derive(Debug, Default, uniffi::Object)]
pub struct Core {
    machine: Mutex<Machine>,
}

#[uniffi::export]
impl Core {
    #[uniffi::constructor]
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    #[must_use]
    pub fn view(&self) -> ViewState {
        self.machine().view()
    }

    pub fn handle(&self, event: Event) -> Step {
        let mut machine = self.machine();
        let effects = machine.handle(event);
        Step {
            view: machine.view(),
            effects,
        }
    }
}

impl Core {
    /// A panic under the lock leaves plain data behind,
    /// which is still good to use.
    fn machine(&self) -> MutexGuard<'_, Machine> {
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

/// The wireless lab. Safe to call from any thread,
/// as a platform's radios may report on one of their own.
#[derive(Debug, Default, uniffi::Object)]
pub struct Lab {
    machine: Mutex<LabMachine>,
}

#[uniffi::export]
impl Lab {
    #[uniffi::constructor]
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    #[must_use]
    pub fn view(&self) -> LabView {
        self.machine().view()
    }

    pub fn handle(&self, event: LabEvent) -> LabStep {
        self.machine().handle(event)
    }
}

impl Lab {
    fn machine(&self) -> MutexGuard<'_, LabMachine> {
        self.machine.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The lab's Bluetooth services and their characteristics,
/// for a platform's radio code.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LabIdentifiers {
    pub service: Uuid,
    pub challenge: Uuid,
    pub response: Uuid,
    pub verdict: Uuid,
    /// A reader may not have this characteristic.
    pub signal: Uuid,
    /// A reader may not have this service.
    pub ranging_service: Uuid,
    pub ranging_write: Uuid,
    pub ranging_notify: Uuid,
}

#[uniffi::export]
#[must_use]
pub fn lab_identifiers() -> LabIdentifiers {
    LabIdentifiers {
        service: ble::SERVICE,
        challenge: ble::CHALLENGE,
        response: ble::RESPONSE,
        verdict: ble::VERDICT,
        signal: ble::SIGNAL,
        ranging_service: ranging::SERVICE,
        ranging_write: ranging::WRITE,
        ranging_notify: ranging::NOTIFY,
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

    #[test]
    fn a_step_carries_the_view_that_follows_the_event() {
        let core = Core::new();
        let step = core.handle(Event::ToggleRequested);
        assert_eq!(step.view, core.view());
        assert_eq!(step.view.lock, LockState::Unlocked);
        assert_eq!(step.effects.len(), 1);
    }
}
