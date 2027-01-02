//! The app's frame:
//!  - which screens there are
//!  - which one is showing
//!  - how one is opened from outside the app
//!  - what the bar that switches between them measures
//!
//! The bar's colours are the [`Theme`](crate::Theme)'s.

use std::ops::Add;

use crate::app;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Enum)]
pub enum Screen {
    #[default]
    Timer,
    History,
    About,
}

impl Screen {
    /// In the order the bar shows them.
    pub const ALL: [Self; 3] = [Self::Timer, Self::History, Self::About];

    fn title(self) -> &'static str {
        match self {
            Self::Timer => "Timer",
            Self::History => "History",
            Self::About => "About",
        }
    }

    /// Names its glyph, and the screen in a link.
    ///
    /// A shortcut on someone's home screen holds such a link,
    /// so a name that has been released must keep its meaning.
    fn name(self) -> &'static str {
        match self {
            Self::Timer => "timer",
            Self::History => "history",
            Self::About => "about",
        }
    }

    fn icon(self) -> GlyphName {
        GlyphName(self.name().to_owned())
    }

    fn link(self) -> ScreenLink {
        ScreenLink(format!("{}://{}", app::ID, self.name()))
    }
}

/// Opens a screen from outside the app, as `APP.ID://SCREEN`.
///
/// Any other app can send one, so a link only ever chooses what is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenLink(String);

uniffi::custom_newtype!(ScreenLink, String);

impl ScreenLink {
    fn screen(&self) -> Option<Screen> {
        let path = self.0.strip_prefix(app::ID)?.strip_prefix("://")?;
        // Some systems end a link that has only a host with a slash.
        let name = path.strip_suffix('/').unwrap_or(path);
        Screen::ALL.into_iter().find(|screen| screen.name() == name)
    }
}

#[uniffi::export]
#[must_use]
pub fn link_to(screen: Screen) -> ScreenLink {
    screen.link()
}

/// An entry in the menu that a long press on the app's icon opens.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Shortcut {
    pub title: String,
    pub icon: GlyphName,
    /// Also what tells it from the others.
    pub link: ScreenLink,
}

/// In the order the bar shows their screens.
#[uniffi::export]
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    Screen::ALL
        .into_iter()
        .map(|screen| Shortcut {
            title: screen.title().to_owned(),
            icon: screen.icon(),
            link: screen.link(),
        })
        .collect()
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

    /// Does nothing if `link` names no screen.
    pub fn open(&mut self, link: &ScreenLink) {
        if let Some(screen) = link.screen() {
            self.selected = screen;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_starts_on_the_timer() {
        let shell = ShellMachine::default();
        assert_eq!(shell.selected(), Screen::Timer);
        let selected: Vec<bool> = shell.tabs().iter().map(|tab| tab.selected).collect();
        assert_eq!(selected, [true, false, false]);
    }

    #[test]
    fn every_shortcut_opens_its_own_screen() {
        for (shortcut, screen) in shortcuts().into_iter().zip(Screen::ALL) {
            let mut shell = ShellMachine::default();
            shell.open(&shortcut.link);
            assert_eq!(shell.selected(), screen);
        }
    }

    #[test]
    fn a_link_may_end_with_a_slash() {
        let mut shell = ShellMachine::default();
        shell.open(&ScreenLink(format!("{}/", Screen::History.link().0)));
        assert_eq!(shell.selected(), Screen::History);
    }

    #[test]
    fn a_link_to_no_screen_changes_nothing() {
        for link in [
            String::new(),
            "history".to_owned(),
            "https://history".to_owned(),
            format!("{}://nowhere", app::ID),
            format!("{}://history/today", app::ID),
        ] {
            let mut shell = ShellMachine::default();
            shell.select(Screen::About);
            shell.open(&ScreenLink(link.clone()));
            assert_eq!(shell.selected(), Screen::About, "{link}");
        }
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
