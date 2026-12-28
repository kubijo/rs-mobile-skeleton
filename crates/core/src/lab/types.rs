//! The lab's measurements and identifiers.
//!
//! What each becomes in Kotlin is in `uniffi.toml`.

use std::ops::Neg;

use lab_protocol::{
    Passphrase, SignalStrength, Uuid,
    ranging::{Channel, Distance, Preamble, SessionId, SessionKey, ShortAddress},
};

/// Tells one reader from another, in the platform's own form:
/// a Bluetooth address from Android, and from iOS an identifier
/// that only this phone knows the reader by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaderId(String);

uniffi::custom_newtype!(ReaderId, String);

impl ReaderId {
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

/// How much stronger one signal is than another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Decibels(pub(super) i32);

impl Neg for Decibels {
    type Output = Self;

    fn neg(self) -> Self {
        Self(-self.0)
    }
}

/// A running average of signal strengths, in sixteenths
/// of a dBm so that whole numbers keep the fractions.
#[derive(Debug, Clone, Copy)]
pub(super) struct Average(i32);

impl Average {
    const PARTS: i32 = 16;

    pub(super) fn of(strength: SignalStrength) -> Self {
        Self(i32::from(strength.dbm()) * Self::PARTS)
    }

    /// Goes one `part`th of the way to what was just heard.
    pub(super) fn follow(&mut self, heard: SignalStrength, part: i32) {
        self.0 += (Self::of(heard).0 - self.0) / part;
    }

    pub(super) fn strength(self) -> SignalStrength {
        let dbm = i8::try_from(self.0 / Self::PARTS)
            .expect("BUG: an average lies between the strengths it follows");
        SignalStrength::from_dbm(dbm)
    }

    pub(super) fn lead_over(self, other: Self) -> Decibels {
        Decibels((self.0 - other.0) / Self::PARTS)
    }
}

/// How hard the phone is being moved, without gravity.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
pub struct Acceleration(f32);

uniffi::custom_newtype!(Acceleration, f32);

impl Acceleration {
    #[must_use]
    pub const fn from_g(g: f32) -> Self {
        Self(g)
    }

    #[must_use]
    pub const fn g(self) -> f32 {
        self.0
    }
}

/// How fast the phone is being turned.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
pub struct RotationRate(f32);

uniffi::custom_newtype!(RotationRate, f32);

impl RotationRate {
    #[must_use]
    pub const fn from_radians_per_second(rate: f32) -> Self {
        Self(rate)
    }

    #[must_use]
    pub const fn radians_per_second(self) -> f32 {
        self.0
    }
}

uniffi::custom_type!(Uuid, String, {
    remote,
    lower: |uuid| uuid.to_string(),
    try_lift: |text| Ok(text.parse()?),
});

uniffi::custom_type!(Passphrase, String, {
    remote,
    lower: |passphrase| passphrase.as_str().to_owned(),
    try_lift: |words| Ok(Passphrase::new(words)),
});

uniffi::custom_type!(SignalStrength, i8, {
    remote,
    lower: |strength| strength.dbm(),
    try_lift: |dbm| Ok(SignalStrength::from_dbm(dbm)),
});

uniffi::custom_type!(Distance, u16, {
    remote,
    lower: |distance| distance.centimetres(),
    try_lift: |centimetres| Ok(Distance::from_centimetres(centimetres)),
});

uniffi::custom_type!(ShortAddress, Vec<u8>, {
    remote,
    lower: |address| address.as_bytes().to_vec(),
    try_lift: |bytes| Ok(bytes.as_slice().try_into()?),
});

uniffi::custom_type!(SessionId, u32, {
    remote,
    lower: |id| id.get(),
    try_lift: |id| Ok(SessionId::new(id)),
});

uniffi::custom_type!(SessionKey, Vec<u8>, {
    remote,
    lower: |key| key.as_bytes().to_vec(),
    try_lift: |bytes| Ok(bytes.as_slice().try_into()?),
});

uniffi::custom_type!(Channel, u8, {
    remote,
    lower: |channel| channel.number(),
    try_lift: |number| Ok(Channel::new(number)),
});

uniffi::custom_type!(Preamble, u8, {
    remote,
    lower: |preamble| preamble.index(),
    try_lift: |index| Ok(Preamble::new(index)),
});
