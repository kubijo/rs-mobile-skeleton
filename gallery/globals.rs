use std::sync::LazyLock;

use gallery::prelude::*;

static LIGHT: LazyLock<Icon> = LazyLock::new(|| Icon::from_svg(include_bytes!("assets/light.svg")));
static DARK: LazyLock<Icon> = LazyLock::new(|| Icon::from_svg(include_bytes!("assets/dark.svg")));

#[derive(Clone, Copy, Default, PartialEq, serde::Deserialize, serde::Serialize)]
enum Appearance {
    #[default]
    Light,
    Dark,
}

#[derive(Default, serde::Deserialize, serde::Serialize)]
pub(crate) struct Globals {
    appearance: Appearance,
}

impl Globals {
    /// By its name in Kotlin.
    pub(crate) fn appearance(&self) -> &'static str {
        match self.appearance {
            Appearance::Light => "LIGHT",
            Appearance::Dark => "DARK",
        }
    }
}

impl CatalogGlobals for Globals {
    fn controls(&mut self, controls: &mut GlobalControls<'_>) {
        self.appearance = controls.icon_buttons(
            "Appearance",
            &[
                ("Light", &LIGHT, Appearance::Light),
                ("Dark", &DARK, Appearance::Dark),
            ],
            Appearance::Light,
        );
    }
}
