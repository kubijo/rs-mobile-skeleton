//! A colour that can be worked with, and not only shown.
//!
//! It is held in OKLCH: lightness, chroma and hue,
//! laid out so that equal steps look equal.
//!
//! What is written down and what a screen takes is sRGB,
//! so it is converted on its way in and on its way out.

mod swatch;

pub(crate) use swatch::Swatch;

use palette::{
    Darken, FromColor, Lighten, Mix, Oklab, OklabHue, Oklaba, Oklch, Oklcha, ShiftHue, Srgb, Srgba,
    color_difference::{EuclideanDistance, Wcag21RelativeContrast},
    convert::{FromColorUnclamped, IntoColorUnclamped},
    rgb::channels::Argb,
};

/// A colour and its opacity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colour(Oklcha);

uniffi::custom_type!(Colour, u32, {
    lower: |colour| colour.to_argb(),
    try_lift: |argb| Ok(Colour::from_argb(argb)),
});

/// How much of something, from none of it to all of it.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Share(f32);

impl Share {
    #[must_use]
    pub fn percent(percent: f32) -> Self {
        Self(percent.clamp(0.0, 100.0) / 100.0)
    }
}

/// From 0, which cannot be seen,
/// to 100 per cent, which nothing shows through.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Opacity(f32);

impl Opacity {
    #[must_use]
    pub fn percent(percent: f32) -> Self {
        Self(percent.clamp(0.0, 100.0) / 100.0)
    }
}

/// How well one colour can be told from another, as WCAG 2.1 has it:
/// from 1 to one, which is not at all, to 21 to one.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Contrast(f32);

impl Contrast {
    #[must_use]
    pub const fn to_one(ratio: f32) -> Self {
        Self(ratio)
    }
}

impl Colour {
    /// An opaque colour, written `0xRRGGBB`.
    ///
    /// Private, so that only the [`Swatch`] can name a colour by its number.
    fn rgb(rgb: u32) -> Self {
        Self::from_argb(0xFF00_0000 | rgb)
    }

    /// A colour with its opacity first, written `0xAARRGGBB`.
    fn from_argb(argb: u32) -> Self {
        Srgba::from_u32::<Argb>(argb).into()
    }

    #[must_use]
    pub fn to_argb(self) -> u32 {
        Srgba::<u8>::from(self).into_u32::<Argb>()
    }

    #[must_use]
    pub fn opacity(self) -> Opacity {
        Opacity(self.0.alpha)
    }

    #[must_use]
    pub fn with_opacity(mut self, opacity: Opacity) -> Self {
        self.0.alpha = opacity.0;
        self
    }

    /// Lighter by a share of the way from black
    /// to white, whatever it starts from.
    #[must_use]
    pub fn lighter(self, by: Share) -> Self {
        Self(self.0.lighten_fixed(by.0))
    }

    /// Darker by a share of the way from white
    /// to black, whatever it starts from.
    #[must_use]
    pub fn darker(self, by: Share) -> Self {
        Self(self.0.darken_fixed(by.0))
    }

    /// The same lightness and chroma,
    /// with the hue so much further round.
    #[must_use]
    pub fn turned(self, by: OklabHue) -> Self {
        Self(self.0.shift_hue(by.into_degrees()))
    }

    /// This colour with a `share` of `other` in it.
    ///
    /// They are mixed in a straight line, in Oklab,
    /// and by their opacities: the clearer one counts for less.
    #[must_use]
    pub fn mix(self, other: Self, share: Share) -> Self {
        let one = Oklaba::from(self).premultiply();
        let other = Oklaba::from(other).premultiply();
        one.mix(other, share.0).unpremultiply().into()
    }

    /// Opacity is left out of it.
    #[must_use]
    pub fn contrast(self, other: Self) -> Contrast {
        Contrast(self.to_srgb().relative_contrast(other.to_srgb()))
    }

    /// This colour, or the nearest that sRGB has:
    /// OKLCH can name more than a screen can show.
    ///
    /// Cutting red, green and blue off at their ends
    /// would change the hue, so the chroma gives way first,
    /// until cutting makes no difference one could see.
    ///
    /// That is how CSS does it:
    /// <https://www.w3.org/TR/css-color-4/#css-gamut-mapping>.
    fn to_srgb(self) -> Srgb {
        const UNSEEN: f32 = 0.02;

        let colour = self.0.color;
        if colour.l <= 0.0 || colour.l >= 1.0 {
            return Srgb::from_color(Oklch::new(colour.l, 0.0, 0.0));
        }
        let cut = |chroma| {
            let wanted = Oklab::from_color_unclamped(Oklch { chroma, ..colour });
            let cut = Srgb::from_color(wanted);
            let unseen = Oklab::from_color_unclamped(cut).distance(wanted) < UNSEEN;
            (cut, unseen)
        };

        let (mut shown, unseen) = cut(colour.chroma);
        if unseen {
            return shown;
        }
        let (mut low, mut high) = (0.0, colour.chroma);
        (shown, _) = cut(low);
        for _ in 0..16 {
            let middle = f32::midpoint(low, high);
            if let (nearer, true) = cut(middle) {
                shown = nearer;
                low = middle;
            } else {
                high = middle;
            }
        }
        shown
    }
}

impl From<Oklcha> for Colour {
    fn from(colour: Oklcha) -> Self {
        Self(colour)
    }
}

impl From<Colour> for Oklcha {
    fn from(colour: Colour) -> Self {
        colour.0
    }
}

impl From<Oklaba> for Colour {
    fn from(colour: Oklaba) -> Self {
        Self(colour.into_color_unclamped())
    }
}

impl From<Colour> for Oklaba {
    fn from(colour: Colour) -> Self {
        colour.0.into_color_unclamped()
    }
}

impl From<Srgba<u8>> for Colour {
    fn from(colour: Srgba<u8>) -> Self {
        Self(colour.into_format::<f32, f32>().into_color_unclamped())
    }
}

impl From<Colour> for Srgba<u8> {
    fn from(colour: Colour) -> Self {
        Srgba {
            color: colour.to_srgb(),
            alpha: colour.0.alpha,
        }
        .into_format()
    }
}

/// The way to and from other crates' colours,
/// through the types `cint` defines for that.
impl cint::ColorInterop for Colour {
    type CintTy = cint::Alpha<cint::Oklch<f32>>;
}

impl From<cint::Alpha<cint::Oklch<f32>>> for Colour {
    fn from(cint::Alpha { color, alpha }: cint::Alpha<cint::Oklch<f32>>) -> Self {
        // `cint` gives the hue in radians.
        Self(Oklcha::new(color.l, color.c, color.h.to_degrees(), alpha))
    }
}

impl From<Colour> for cint::Alpha<cint::Oklch<f32>> {
    fn from(colour: Colour) -> Self {
        let Oklch { l, chroma, hue } = colour.0.color;
        Self {
            color: cint::Oklch {
                l,
                c: chroma,
                h: hue.into_radians(),
            },
            alpha: colour.0.alpha,
        }
    }
}

/// `cint` leaves changing the space to its users,
/// and most crates have only this one.
impl From<cint::Alpha<cint::EncodedSrgb<u8>>> for Colour {
    fn from(cint::Alpha { color, alpha }: cint::Alpha<cint::EncodedSrgb<u8>>) -> Self {
        Srgba::new(color.r, color.g, color.b, alpha).into()
    }
}

impl From<Colour> for cint::Alpha<cint::EncodedSrgb<u8>> {
    fn from(colour: Colour) -> Self {
        let (r, g, b, alpha) = Srgba::from(colour).into_components();
        Self {
            color: cint::EncodedSrgb { r, g, b },
            alpha,
        }
    }
}

#[cfg(test)]
mod tests {
    use cint::ColorInterop;

    use super::*;

    const AMBER: u32 = 0x00FB_BF24;
    const BLUE: u32 = 0x0000_00FF;

    #[test]
    fn what_is_written_down_is_what_is_shown() {
        let steps = || (0..=0xFF).step_by(5);
        for red in steps() {
            for green in steps() {
                for blue in steps() {
                    let argb = (0xFF - red) << 24 | red << 16 | green << 8 | blue;
                    assert_eq!(Colour::from_argb(argb).to_argb(), argb, "{argb:#010X}");
                }
            }
        }
    }

    #[test]
    fn a_colour_the_screen_does_not_have_only_loses_chroma() {
        for (rgb, percent) in [
            (BLUE, 30.0),
            (AMBER, 10.0),
            (0x00FF_0000, 20.0),
            (0x0000_FF00, 10.0),
        ] {
            let by = Share::percent(percent);
            let wanted = Oklcha::from(Colour::rgb(rgb).lighter(by)).color;
            // How far a colour is from the wanted one
            // with nothing but its chroma changed.
            let astray = |shown: Srgb| {
                let shown = Oklch::from_color_unclamped(shown);
                let chroma = shown.chroma;
                Oklab::from_color_unclamped(shown)
                    .distance(Oklab::from_color_unclamped(Oklch { chroma, ..wanted }))
            };
            let ours = astray(Colour::rgb(rgb).lighter(by).to_srgb());
            let cut = astray(Srgb::from_color(wanted));
            assert!(ours < 0.021, "{rgb:#08X} went astray by {ours}");
            assert!(cut > 0.04, "{rgb:#08X} proves nothing: {cut}");
        }
    }

    #[test]
    fn a_little_lighter_is_only_a_little_different() {
        for rgb in [BLUE, AMBER, 0x00FF_0000, 0x0000_FF00] {
            let colour = Oklaba::from(Colour::rgb(rgb)).color;
            let lighter = Colour::rgb(rgb).lighter(Share::percent(0.1));
            let lighter = Colour::from_argb(lighter.to_argb());
            let step = Oklaba::from(lighter).color.distance(colour);
            assert!(step < 0.002, "{rgb:#08X} jumped by {step}");
        }
    }

    #[test]
    fn lighter_and_darker_undo_each_other() {
        let amber = Colour::rgb(AMBER);
        let (some, all) = (Share::percent(20.0), Share::percent(100.0));
        assert_eq!(amber.darker(some).lighter(some).to_argb(), amber.to_argb());
        assert_eq!(amber.lighter(all).to_argb(), 0xFFFF_FFFF);
        assert_eq!(amber.darker(all).to_argb(), 0xFF00_0000);
    }

    #[test]
    fn a_whole_turn_changes_nothing() {
        let amber = Colour::rgb(AMBER);
        let turned = |degrees| amber.turned(OklabHue::from_degrees(degrees)).to_argb();
        assert_eq!(turned(360.0), amber.to_argb());
        assert_ne!(turned(180.0), amber.to_argb());
    }

    #[test]
    fn half_way_from_black_to_white_looks_half_as_light() {
        let grey = Colour::rgb(0).mix(Colour::rgb(0x00FF_FFFF), Share::percent(50.0));
        assert!((Oklcha::from(grey).l - 0.5).abs() < 0.001);
    }

    #[test]
    fn what_cannot_be_seen_does_not_colour_a_mix() {
        let amber = Colour::rgb(AMBER);
        let unseen = Colour::rgb(BLUE).with_opacity(Opacity::percent(0.0));
        let mixed = amber.mix(unseen, Share::percent(50.0));
        let opaque = mixed.with_opacity(Opacity::percent(100.0));
        assert_eq!(opaque.to_argb(), amber.to_argb());
        assert_eq!(mixed.opacity(), Opacity::percent(50.0));
    }

    #[test]
    fn contrast_goes_from_none_to_twenty_one() {
        let (black, white) = (Colour::rgb(0), Colour::rgb(0x00FF_FFFF));
        for (one, other, ratio) in [
            (white, black, 21.0),
            (black, white, 21.0),
            (black, black, 1.0),
        ] {
            assert!((one.contrast(other).0 - ratio).abs() < 0.01);
        }
    }

    #[test]
    fn other_crates_get_the_colour_in_their_own_units() {
        let blue = Colour::rgb(BLUE).with_opacity(Opacity::percent(50.0));
        let across = blue.into_cint();
        assert!((across.color.h - -1.6746).abs() < 0.001, "in radians");
        assert_eq!(Colour::from_cint(across).to_argb(), blue.to_argb());

        let across = cint::Alpha::<cint::EncodedSrgb<u8>>::from(blue);
        assert_eq!(across, [0, 0, 0xFF, 0x80].into());
        assert_eq!(Colour::from(across).to_argb(), blue.to_argb());
    }
}
