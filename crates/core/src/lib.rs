//! The app's state and logic, shared by every platform shell.
//!
//! A shell holds one [`Core`], sends it an [`Event`] whenever something happens, draws the
//! [`ViewModel`] it gets back and performs the [`Effect`]s. The core itself does no I/O, which is
//! what lets the whole of it be tested on a development machine with `cargo test`.

mod machine;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub use machine::{Effect, Event, LockState, Machine, RELOCK_AFTER, Step, TimerId, ViewModel};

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
    pub fn view(&self) -> ViewModel {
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
        assert_eq!(step.view.state, LockState::Unlocked);
        assert_eq!(step.effects.len(), 1);
    }
}
