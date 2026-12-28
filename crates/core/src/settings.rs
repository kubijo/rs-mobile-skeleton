//! What the person has chosen, and the form it is kept in.
//!
//! A platform only keeps a piece of text and never looks inside.
//! It is JSON, with a `version` beside the settings.
//!
//! To change the shape of the settings, leave the old one here,
//! add the new one, raise [`VERSION`], and give
//! [`SettingsMachine::open`] an arm that turns old into new.

use serde::{Deserialize, Serialize};

/// The version this build writes.
pub const VERSION: u32 = 1;

/// Which [`Theme`](crate::Theme) the app wears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Whatever the device is set to, changing with it.
    #[default]
    Auto,
    Light,
    Dark,
}

/// The settings, always in their current shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Record)]
pub struct Settings {
    pub appearance: Appearance,
}

/// Something the person changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SettingsEvent {
    AppearanceChosen { appearance: Appearance },
}

/// Something the platform is asked to do.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SettingsEffect {
    /// Keep `text` for the app's next start, over what was there.
    Save { text: String },
}

/// The settings after an event, and what to do about it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SettingsStep {
    pub settings: Settings,
    pub effects: Vec<SettingsEffect>,
}

/// Read first, to know which shape the rest has.
#[derive(Deserialize)]
struct Versioned {
    version: u32,
}

#[derive(Serialize, Deserialize)]
struct V1 {
    version: u32,
    theme: Appearance,
}

/// The state of the kept text when the app started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    /// Written by this version.
    Current,
    /// Missing, or written by an older version: to be replaced.
    Stale,
    /// Unreadable, or written by a newer build.
    ///
    /// The defaults are used, but the text stays until the person
    /// changes something, in case that newer build comes back.
    Foreign,
}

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
                    VERSION => serde_json::from_str::<V1>(text).ok().map(|v1| {
                        let appearance = v1.theme;
                        (Settings { appearance }, Found::Current)
                    }),
                    _ => None,
                });
        let (settings, found) = read.unwrap_or((Settings::default(), Found::Foreign));
        Self { settings, found }
    }

    #[must_use]
    pub fn settings(&self) -> Settings {
        self.settings
    }

    /// To be called once, when the app starts.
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
            SettingsEvent::AppearanceChosen { appearance } => self.settings.appearance = appearance,
        }
        SettingsStep {
            settings: self.settings,
            effects: vec![self.save()],
        }
    }

    fn save(&self) -> SettingsEffect {
        let stored = V1 {
            version: VERSION,
            theme: self.settings.appearance,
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
        assert_eq!(step.settings.appearance, Appearance::Auto);
        assert_eq!(saved(&step), r#"{"version":1,"theme":"auto"}"#);
    }

    #[test]
    fn a_choice_is_kept_and_read_back() {
        let mut machine = SettingsMachine::open(None);
        let step = machine.handle(SettingsEvent::AppearanceChosen {
            appearance: Appearance::Dark,
        });
        assert_eq!(step.settings.appearance, Appearance::Dark);

        let mut again = SettingsMachine::open(Some(saved(&step)));
        let step = again.start();
        assert_eq!(step.settings.appearance, Appearance::Dark);
        assert_eq!(step.effects, NONE, "what is current is not written again");
    }

    #[test]
    fn a_newer_builds_writing_is_left_alone_until_something_changes() {
        let newer = r#"{"version":2,"theme":"dark","accent":"teal"}"#;
        let mut machine = SettingsMachine::open(Some(newer));
        let step = machine.start();
        assert_eq!(step.settings, Settings::default());
        assert_eq!(step.effects, NONE);

        let step = machine.handle(SettingsEvent::AppearanceChosen {
            appearance: Appearance::Light,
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
