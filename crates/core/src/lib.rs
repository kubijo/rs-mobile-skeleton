//! The app's state and logic, shared by every platform shell.
//!
//! A shell holds one [`Core`], sends it an [`Event`] whenever something happens, draws the
//! [`ViewState`] it gets back and performs the [`Effect`]s. The core itself does no I/O, which is
//! what lets the whole of it be tested on a development machine with `cargo test`.

mod lab;
mod machine;
mod settings;
mod shell;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub use settings::{
    Settings, SettingsEffect, SettingsEvent, SettingsMachine, SettingsStep, Theme,
    VERSION as SETTINGS_VERSION,
};
pub use shell::{BarStyle, Screen, ShellMachine, TabItem, bar_style};

pub use lab::{
    FiraSession, LabEffect, LabEvent, LabMachine, LabStep, LabView, Link, Radio, Ranger, Ranging,
    ReaderView, Trend, Trigger,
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

/// The one object a shell holds. Safe to call from any thread.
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

    /// What to show right now.
    #[must_use]
    pub fn view(&self) -> ViewState {
        self.machine().view()
    }

    /// Applies `event`. The shell draws the returned view and performs the returned effects.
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
    /// The machine holds plain data and every change to it completes or panics before the lock
    /// is released, so a poisoned lock still guards a consistent value.
    fn machine(&self) -> MutexGuard<'_, Machine> {
        self.machine.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The app's frame, held by whatever draws the bar of tabs.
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

    /// The bar's tabs, in order, one of them selected.
    #[must_use]
    pub fn tabs(&self) -> Vec<TabItem> {
        self.frame().tabs()
    }

    /// Switches to `screen` and returns the bar as it now is.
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

/// The person's settings, held by whatever shows and keeps them.
#[derive(Debug, uniffi::Object)]
pub struct Preferences {
    machine: Mutex<SettingsMachine>,
}

#[uniffi::export]
impl Preferences {
    /// `stored` is the text the platform kept the last time it was asked to, if it has any.
    #[uniffi::constructor]
    #[must_use]
    // The bindings hand strings over by value.
    #[allow(clippy::needless_pass_by_value)]
    pub fn new(stored: Option<String>) -> Arc<Self> {
        Arc::new(Self {
            machine: Mutex::new(SettingsMachine::open(stored.as_deref())),
        })
    }

    /// The first step, to be taken once when the app starts.
    pub fn start(&self) -> SettingsStep {
        self.machine().start()
    }

    /// Applies `event`. The caller shows the returned settings and performs the returned effects.
    pub fn handle(&self, event: SettingsEvent) -> SettingsStep {
        self.machine().handle(event)
    }
}

impl Preferences {
    fn machine(&self) -> MutexGuard<'_, SettingsMachine> {
        self.machine.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The wireless lab's own object, held by the lab screen. Safe to call from any thread:
/// radio callbacks arrive on whichever one the platform likes.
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

    /// What to show right now.
    #[must_use]
    pub fn view(&self) -> LabView {
        self.machine().view()
    }

    /// Applies `event`. The shell draws the returned view and performs the returned effects.
    pub fn handle(&self, event: LabEvent) -> LabStep {
        self.machine().handle(event)
    }
}

impl Lab {
    fn machine(&self) -> MutexGuard<'_, LabMachine> {
        self.machine.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What the radio code needs to know of the lab protocol: which service to scan for, which
/// characteristics carry what, and which NFC application to answer as.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LabIdentifiers {
    pub service: String,
    pub challenge: String,
    pub response: String,
    pub verdict: String,
    /// The characteristic that carries ranging messages both ways; a reader may not have it.
    pub ranging: String,
    /// The NFC application identifier, in hexadecimal.
    pub application: String,
}

#[uniffi::export]
#[must_use]
pub fn lab_identifiers() -> LabIdentifiers {
    LabIdentifiers {
        service: lab_protocol::ble::SERVICE.to_owned(),
        challenge: lab_protocol::ble::CHALLENGE.to_owned(),
        response: lab_protocol::ble::RESPONSE.to_owned(),
        verdict: lab_protocol::ble::VERDICT.to_owned(),
        ranging: lab_protocol::ble::RANGING.to_owned(),
        application: lab_protocol::hex(&lab_protocol::apdu::AID).to_uppercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_is_named_as_app_toml_names_it() {
        let info = app_info();
        assert_eq!(info.name, "Skeleton");
        assert_eq!(info.id, "com.example.skeleton");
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
