//! The app's frame:
//!  - which screens there are
//!  - which one is showing
//!  - what the bar that switches between them measures
//!
//! The bar's colours are the [`Theme`](crate::Theme)'s.

use std::ops::Add;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Enum)]
pub enum Screen {
    /// The lock.
    #[default]
    Key,
    Lab,
    About,
}

impl Screen {
    /// In the order the bar shows them.
    pub const ALL: [Self; 3] = [Self::Key, Self::Lab, Self::About];

    fn title(self) -> &'static str {
        match self {
            Self::Key => "Key",
            Self::Lab => "Lab",
            Self::About => "About",
        }
    }

    fn icon(self) -> GlyphName {
        let name = match self {
            Self::Key => "key",
            Self::Lab => "lab",
            Self::About => "about",
        };
        GlyphName(name.to_owned())
    }
}

/// Names the glyph `assets/tabs/NAME.svg`,
/// which the build turns into code for the view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlyphName(String);

uniffi::custom_newtype!(GlyphName, String);

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TabItem {
    pub screen: Screen,
    pub title: String,
    pub icon: GlyphName,
    pub selected: bool,
}

/// A length on the screen, in the unit each platform
/// lays out in, which both define as a 160th of an inch.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Length(f32);

uniffi::custom_newtype!(Length, f32);

impl Length {
    #[must_use]
    pub const fn dp(dp: f32) -> Self {
        Self(dp)
    }
}

impl Add for Length {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

/// A size of text, which grows with what
/// the person has set for the whole device.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct TextSize(f32);

uniffi::custom_newtype!(TextSize, f32);

impl TextSize {
    #[must_use]
    pub const fn sp(sp: f32) -> Self {
        Self(sp)
    }

    /// As long as the person has changed nothing.
    #[must_use]
    pub const fn unscaled(self) -> Length {
        Length(self.0)
    }
}

/// The bar's measurements,
/// along the bottom of a narrow view or down the side of a wide one.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BarStyle {
    /// The height of a tab, and so of the bar along the bottom,
    /// not counting what the system keeps clear below it.
    pub height: Length,
    /// The width of the bar down the side.
    pub rail_width: Length,
    pub icon_size: Length,
    pub label_size: TextSize,
    /// Between a glyph and its title.
    pub gap: Length,
    /// The thickness of the line that marks the selected tab.
    pub indicator_height: Length,
    /// How far that line stops short of the tab's edges.
    pub indicator_inset: Length,
}

#[uniffi::export]
#[must_use]
pub fn bar_style() -> BarStyle {
    BarStyle {
        height: Length::dp(64.0),
        rail_width: Length::dp(80.0),
        icon_size: Length::dp(24.0),
        label_size: TextSize::sp(12.0),
        gap: Length::dp(4.0),
        indicator_height: Length::dp(3.0),
        indicator_inset: Length::dp(20.0),
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ShellMachine {
    selected: Screen,
}

impl ShellMachine {
    #[must_use]
    pub fn tabs(&self) -> Vec<TabItem> {
        Screen::ALL
            .into_iter()
            .map(|screen| TabItem {
                screen,
                title: screen.title().to_owned(),
                icon: screen.icon(),
                selected: screen == self.selected,
            })
            .collect()
    }

    #[must_use]
    pub fn selected(&self) -> Screen {
        self.selected
    }

    pub fn select(&mut self, screen: Screen) {
        self.selected = screen;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_starts_on_the_key() {
        let shell = ShellMachine::default();
        assert_eq!(shell.selected(), Screen::Key);
        let selected: Vec<bool> = shell.tabs().iter().map(|tab| tab.selected).collect();
        assert_eq!(selected, [true, false, false]);
    }

    #[test]
    fn selecting_moves_the_one_selection() {
        let mut shell = ShellMachine::default();
        shell.select(Screen::About);
        let tabs = shell.tabs();
        assert_eq!(tabs.iter().filter(|tab| tab.selected).count(), 1);
        assert_eq!(tabs[2].title, "About");
        assert!(tabs[2].selected);
    }

    #[test]
    fn every_tab_has_a_glyph_and_every_glyph_a_tab() {
        let directory = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tabs");
        let mut glyphs: Vec<String> = std::fs::read_dir(directory)
            .expect("assets/tabs exists")
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        glyphs.sort();
        let mut wanted: Vec<String> = Screen::ALL
            .into_iter()
            .map(|tab| format!("{}.svg", tab.icon().0))
            .collect();
        wanted.sort();
        assert_eq!(glyphs, wanted);
    }

    #[test]
    fn a_tab_fits_its_own_height() {
        let style = bar_style();
        let label = style.label_size.unscaled();
        let stacked = style.indicator_height + style.icon_size + style.gap + label;
        assert!(stacked < style.height);
    }
}
