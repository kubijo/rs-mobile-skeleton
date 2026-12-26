//! What the person has chosen for the app, and the one form it is kept in on a device.
//!
//! The core owns the settings end to end: their types, their defaults, how they are written
//! down and how an older writing is brought up to date. A platform contributes one thing, a
//! place to keep a piece of text. It hands over what it has kept when the app starts, and is
//! asked to keep a new text whenever something changes; it never looks inside.
//!
//! The text is JSON with a `version` beside the settings. To change the shape of the settings:
//! keep the old shape here as it was, add the new one, raise [`VERSION`], and add an arm to
//! [`SettingsMachine::open`] that turns the old into the new. A device that last ran an older
//! build is then migrated the first time the new one starts.

use serde::{Deserialize, Serialize};

/// The version this build writes.
pub const VERSION: u32 = 1;

/// Which colours the app wears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Whatever the device is set to, changing with it.
    #[default]
    Auto,
    Light,
    Dark,
}

/// The settings as the app uses them: always the current shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Record)]
pub struct Settings {
    pub theme: Theme,
}

/// Something the person changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SettingsEvent {
    ThemeChosen { theme: Theme },
}

/// Something the platform is asked to do.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SettingsEffect {
    /// Keep `text` where it will be found the next time the app starts, replacing what was there.
    Save { text: String },
}

/// The settings after an event, and what the platform is asked to do about it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SettingsStep {
    pub settings: Settings,
    pub effects: Vec<SettingsEffect>,
}

/// Only the version, read first to know which shape the rest has.
#[derive(Deserialize)]
struct Versioned {
    version: u32,
}

/// The first shape.
#[derive(Serialize, Deserialize)]
struct V1 {
    version: u32,
    theme: Theme,
}

/// How the kept text was found when the app started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    /// Written by this version: nothing to do.
    Current,
    /// Nothing kept yet, or an older version's writing, now brought up to date: worth keeping.
    Stale,
    /// Unreadable, or written by a newer build. The defaults are used, and the text is left
    /// alone until the person changes something, in case that newer build comes back.
    Foreign,
}

/// The settings and how they change.
#[derive(Debug)]
pub struct SettingsMachine {
    settings: Settings,
    found: Found,
}

impl Default for SettingsMachine {
    fn default() -> Self {
        Self::open(None)
    }
}

impl SettingsMachine {
    /// Reads what the platform kept, if anything, bringing an older version's writing up to date.
    #[must_use]
    pub fn open(stored: Option<&str>) -> Self {
        let Some(text) = stored else {
            return Self {
                settings: Settings::default(),
                found: Found::Stale,
            };
        };
        let read =
            serde_json::from_str::<Versioned>(text)
                .ok()
                .and_then(|versioned| match versioned.version {
                    // An older version gets an arm of its own here, ending in the current shape.
                    VERSION => serde_json::from_str::<V1>(text)
                        .ok()
                        .map(|v1| (Settings { theme: v1.theme }, Found::Current)),
                    _ => None,
                });
        let (settings, found) = read.unwrap_or((Settings::default(), Found::Foreign));
        Self { settings, found }
    }

    #[must_use]
    pub fn settings(&self) -> Settings {
        self.settings
    }

    /// The first step, taken once when the app starts: the settings as read, and a request to
    /// keep them if what was read is worth replacing.
    pub fn start(&mut self) -> SettingsStep {
        let effects = if self.found == Found::Stale {
            vec![self.save()]
        } else {
            Vec::new()
        };
        self.found = Found::Current;
        SettingsStep {
            settings: self.settings,
            effects,
        }
    }

    pub fn handle(&mut self, event: SettingsEvent) -> SettingsStep {
        match event {
            SettingsEvent::ThemeChosen { theme } => self.settings.theme = theme,
        }
        SettingsStep {
            settings: self.settings,
            effects: vec![self.save()],
        }
    }

    fn save(&self) -> SettingsEffect {
        let stored = V1 {
            version: VERSION,
            theme: self.settings.theme,
        };
        SettingsEffect::Save {
            // A struct of plain fields cannot fail to serialise.
            text: serde_json::to_string(&stored).unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: [SettingsEffect; 0] = [];

    fn saved(step: &SettingsStep) -> &str {
        match step.effects.as_slice() {
            [SettingsEffect::Save { text }] => text,
            other => panic!("expected one save, got {other:?}"),
        }
    }

    #[test]
    fn a_first_start_uses_the_defaults_and_keeps_them() {
        let mut machine = SettingsMachine::open(None);
        let step = machine.start();
        assert_eq!(step.settings.theme, Theme::Auto);
        assert_eq!(saved(&step), r#"{"version":1,"theme":"auto"}"#);
    }

    #[test]
    fn a_choice_is_kept_and_read_back() {
        let mut machine = SettingsMachine::open(None);
        let step = machine.handle(SettingsEvent::ThemeChosen { theme: Theme::Dark });
        assert_eq!(step.settings.theme, Theme::Dark);

        let mut again = SettingsMachine::open(Some(saved(&step)));
        let step = again.start();
        assert_eq!(step.settings.theme, Theme::Dark);
        assert_eq!(step.effects, NONE, "what is current is not written again");
    }

    #[test]
    fn a_newer_builds_writing_is_left_alone_until_something_changes() {
        let newer = r#"{"version":2,"theme":"dark","accent":"teal"}"#;
        let mut machine = SettingsMachine::open(Some(newer));
        let step = machine.start();
        assert_eq!(step.settings, Settings::default());
        assert_eq!(step.effects, NONE);

        let step = machine.handle(SettingsEvent::ThemeChosen {
            theme: Theme::Light,
        });
        assert_eq!(saved(&step), r#"{"version":1,"theme":"light"}"#);
    }

    #[test]
    fn unreadable_text_falls_back_to_the_defaults() {
        for text in [
            "",
            "not json",
            r#"{"theme":"dark"}"#,
            r#"{"version":1,"theme":"plaid"}"#,
        ] {
            let mut machine = SettingsMachine::open(Some(text));
            let step = machine.start();
            assert_eq!(step.settings, Settings::default(), "{text}");
            assert_eq!(step.effects, NONE, "{text}");
        }
    }
}
