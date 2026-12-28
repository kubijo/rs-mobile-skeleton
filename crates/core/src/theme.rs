//! The app's colours by what they are for.
//!
//! Each is one from the [`Swatch`], or made from those by mixing and shading.
//! A view asks for the purpose and never for the colour,
//! so a change here or in the swatch reaches every screen.

use crate::{Appearance, Colour, Share, colour::Swatch};

/// What each colour is for.
///
/// Those named `on_…` are for what is written on the other.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Theme {
    /// Whether this is light on dark, for what
    /// the system itself draws over the view.
    pub dark: bool,
    /// Behind everything.
    pub background: Colour,
    /// What belongs together, set apart from the background.
    pub raised: Colour,
    pub text: Colour,
    /// Text that explains other text.
    pub quiet_text: Colour,
    /// The edge of a control.
    pub outline: Colour,
    /// What can be pressed, or is switched on.
    pub accent: Colour,
    pub on_accent: Colour,
    /// The one picked out of several.
    pub chosen: Colour,
    pub on_chosen: Colour,
    /// What went wrong, or cannot be undone.
    pub danger: Colour,
    pub on_danger: Colour,
    /// The ring round what a keyboard or a remote control is on.
    pub focused: Colour,
    pub bar: BarColours,
}

/// The bar of tabs, which is the same in either theme.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BarColours {
    pub background: Colour,
    /// The selected tab's glyph, title and line.
    pub selected: Colour,
    pub unselected: Colour,
    pub focused: Colour,
}

/// The theme for what the person chose,
/// on a device that is itself set to dark or to light.
#[uniffi::export]
#[must_use]
pub fn theme(appearance: Appearance, device_is_dark: bool) -> Theme {
    let dark = match appearance {
        Appearance::Auto => device_is_dark,
        Appearance::Light => false,
        Appearance::Dark => true,
    };
    let swatch = Swatch::default();
    if dark {
        Theme::dark(swatch)
    } else {
        Theme::light(swatch)
    }
}

impl Theme {
    fn light(swatch: Swatch) -> Self {
        let Swatch {
            ink,
            paper,
            amber,
            red,
        } = swatch;
        Self {
            dark: false,
            background: paper,
            raised: paper.mix(ink, Share::percent(6.0)),
            text: ink,
            quiet_text: ink.mix(paper, Share::percent(25.0)),
            outline: ink.mix(paper, Share::percent(45.0)),
            accent: ink,
            on_accent: paper,
            chosen: paper.mix(amber, Share::percent(40.0)),
            on_chosen: ink,
            danger: red,
            on_danger: paper,
            focused: ink,
            bar: BarColours::from(swatch),
        }
    }

    fn dark(swatch: Swatch) -> Self {
        let Swatch {
            ink,
            paper,
            amber,
            red,
        } = swatch;
        Self {
            dark: true,
            background: ink.darker(Share::percent(10.0)),
            raised: ink,
            text: paper,
            quiet_text: paper.mix(ink, Share::percent(25.0)),
            outline: paper.mix(ink, Share::percent(45.0)),
            accent: amber,
            on_accent: ink,
            chosen: ink.mix(amber, Share::percent(30.0)),
            on_chosen: paper,
            danger: red.lighter(Share::percent(20.0)),
            on_danger: ink,
            focused: paper,
            bar: BarColours::from(swatch),
        }
    }
}

impl From<Swatch> for BarColours {
    fn from(swatch: Swatch) -> Self {
        Self {
            background: swatch.ink,
            selected: swatch.amber,
            unselected: swatch.paper.mix(swatch.ink, Share::percent(40.0)),
            focused: swatch.paper,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Contrast;

    /// The least contrast WCAG 2.1 asks for between text and what it is on.
    const TEXT: Contrast = Contrast::to_one(4.5);
    /// The same for the parts of a control.
    const CONTROL: Contrast = Contrast::to_one(3.0);

    fn both() -> [Theme; 2] {
        [Appearance::Light, Appearance::Dark].map(|chosen| theme(chosen, false))
    }

    #[track_caller]
    fn assert_contrast(what: &str, colour: Colour, on: Colour, least: Contrast) {
        let contrast = colour.contrast(on);
        assert!(contrast >= least, "{what}: {contrast:?} is under {least:?}");
    }

    #[test]
    fn the_device_decides_only_when_left_to() {
        for device_is_dark in [false, true] {
            assert_eq!(theme(Appearance::Auto, device_is_dark).dark, device_is_dark);
            assert!(!theme(Appearance::Light, device_is_dark).dark);
            assert!(theme(Appearance::Dark, device_is_dark).dark);
        }
    }

    #[test]
    fn everything_can_be_read() {
        for theme in both() {
            for ground in [theme.background, theme.raised] {
                assert_contrast("text", theme.text, ground, TEXT);
                assert_contrast("quiet text", theme.quiet_text, ground, TEXT);
                assert_contrast("accent", theme.accent, ground, TEXT);
                assert_contrast("danger", theme.danger, ground, TEXT);
                assert_contrast("outline", theme.outline, ground, CONTROL);
                assert_contrast("focused", theme.focused, ground, CONTROL);
            }
            assert_contrast("on accent", theme.on_accent, theme.accent, TEXT);
            assert_contrast("on chosen", theme.on_chosen, theme.chosen, TEXT);
            assert_contrast("on danger", theme.on_danger, theme.danger, TEXT);
        }
    }

    #[test]
    fn everything_on_the_bar_can_be_read() {
        for BarColours {
            background,
            selected,
            unselected,
            focused,
        } in both().map(|theme| theme.bar)
        {
            assert_contrast("selected", selected, background, TEXT);
            assert_contrast("unselected", unselected, background, TEXT);
            assert_contrast("focused", focused, background, CONTROL);
        }
    }
}
