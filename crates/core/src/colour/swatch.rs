//! The few colours the whole app is made of.
//!
//! No other module can write a colour as a number.
//! What a colour is for is the [`Theme`](crate::Theme)'s to say.

use super::Colour;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Swatch {
    /// The icon's dark blue-grey.
    pub(crate) ink: Colour,
    /// The icon's near white.
    pub(crate) paper: Colour,
    pub(crate) amber: Colour,
    pub(crate) red: Colour,
}

impl Default for Swatch {
    fn default() -> Self {
        Self {
            ink: Colour::rgb(0x001F_2937),
            paper: Colour::rgb(0x00F9_FAFB),
            amber: Colour::rgb(0x00FB_BF24),
            red: Colour::rgb(0x00B9_1C1C),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_drawn_in_ink_paper_and_amber() {
        let Swatch {
            ink, paper, amber, ..
        } = Swatch::default();
        let icon = include_str!("../../../../assets/icon.svg");
        let colours: Vec<&str> = icon.split("=\"#").skip(1).map(|rest| &rest[..6]).collect();
        assert_ne!(colours.len(), 0, "the icon names no colour");
        for written in colours {
            let colour = Colour::rgb(u32::from_str_radix(written, 16).unwrap());
            assert!(
                [ink, paper, amber].contains(&colour),
                "#{written} is none of them"
            );
        }
    }
}
