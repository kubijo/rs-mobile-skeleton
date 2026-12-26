//! The app's frame: which screens there are, which one is showing, and how the bar that
//! switches between them looks.
//!
//! Both platforms draw that bar from their own views, and from nothing but what is here: the
//! tabs in order, their titles, and one set of measurements and colours. That is what makes it
//! the same bar on both. Each tab's glyph is `assets/tabs/NAME.svg`, which the build renders
//! for each platform; [`TabItem::icon`] is that name.

/// A screen the bar can switch to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Enum)]
pub enum Screen {
    /// The lock, which is what the app is for.
    #[default]
    Key,
    /// The wireless lab.
    Lab,
    /// What this build is.
    About,
}

impl Screen {
    /// Every tab, in the order the bar shows them.
    pub const ALL: [Self; 3] = [Self::Key, Self::Lab, Self::About];

    fn title(self) -> &'static str {
        match self {
            Self::Key => "Key",
            Self::Lab => "Lab",
            Self::About => "About",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Key => "key",
            Self::Lab => "lab",
            Self::About => "about",
        }
    }
}

/// One tab, as the bar shows it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TabItem {
    pub screen: Screen,
    pub title: String,
    /// The glyph's name: `assets/tabs/NAME.svg`.
    pub icon: String,
    pub selected: bool,
}

/// How the bar looks. Lengths are in the unit each platform lays out in, which both define as
/// a 160th of an inch; colours are `0xAARRGGBB`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BarStyle {
    /// The bar's height, not counting what the system keeps clear below it.
    pub height: f32,
    /// The side of a glyph's square.
    pub icon_size: f32,
    /// The size of a title's text.
    pub label_size: f32,
    /// The gap between a glyph and its title.
    pub gap: f32,
    /// The thickness of the line over the selected tab.
    pub indicator_height: f32,
    /// How far that line stops short of the tab's edges.
    pub indicator_inset: f32,
    pub background: u32,
    /// The selected tab's glyph, title and line.
    pub selected: u32,
    /// Every other tab's glyph and title.
    pub unselected: u32,
}

/// The one bar style.
#[uniffi::export]
#[must_use]
pub fn bar_style() -> BarStyle {
    BarStyle {
        height: 64.0,
        icon_size: 24.0,
        label_size: 12.0,
        gap: 4.0,
        indicator_height: 3.0,
        indicator_inset: 20.0,
        // The icon's own dark blue-grey, with its pale grey and a warm accent.
        background: 0xFF1F_2937,
        selected: 0xFFFB_BF24,
        unselected: 0xFF9C_A3AF,
    }
}

/// Which screen is showing.
#[derive(Debug, Clone, Copy, Default)]
pub struct ShellMachine {
    selected: Screen,
}

impl ShellMachine {
    /// The bar's tabs, in order.
    #[must_use]
    pub fn tabs(&self) -> Vec<TabItem> {
        Screen::ALL
            .into_iter()
            .map(|screen| TabItem {
                screen,
                title: screen.title().to_owned(),
                icon: screen.icon().to_owned(),
                selected: screen == self.selected,
            })
            .collect()
    }

    #[must_use]
    pub fn selected(&self) -> Screen {
        self.selected
    }

    /// Switches to `screen`.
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

    /// The build renders a glyph for every file in `assets/tabs`; a tab without one would
    /// compile on neither platform, and a glyph without a tab is dead weight.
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
            .map(|tab| format!("{}.svg", tab.icon()))
            .collect();
        wanted.sort();
        assert_eq!(glyphs, wanted);
    }

    #[test]
    fn the_style_is_opaque_and_fits_its_own_height() {
        let style = bar_style();
        for colour in [style.background, style.selected, style.unselected] {
            assert_eq!(colour >> 24, 0xFF);
        }
        let stacked = style.indicator_height + style.icon_size + style.gap + style.label_size;
        assert!(stacked < style.height);
    }
}
