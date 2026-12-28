//! Values that are a fixed number of bytes.

use std::fmt;

/// Bytes of another length than the value they were taken for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrongLength {
    pub wanted: usize,
    pub got: usize,
}

impl fmt::Display for WrongLength {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} bytes instead of {}", self.got, self.wanted)
    }
}

impl std::error::Error for WrongLength {}

/// Defines a type that holds so many bytes and is shown in hexadecimal,
/// so that one such value cannot stand in for another.
macro_rules! fixed_bytes {
    ($(#[$attribute:meta])* $name:ident, $length:expr) => {
        $(#[$attribute])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct $name([u8; $length]);

        impl $name {
            pub const LEN: usize = $length;

            #[must_use]
            pub const fn new(bytes: [u8; Self::LEN]) -> Self {
                Self(bytes)
            }

            #[must_use]
            pub const fn as_bytes(&self) -> &[u8; Self::LEN] {
                &self.0
            }
        }

        impl TryFrom<&[u8]> for $name {
            type Error = $crate::WrongLength;

            fn try_from(bytes: &[u8]) -> Result<Self, Self::Error> {
                bytes.try_into().map(Self).map_err(|_| $crate::WrongLength {
                    wanted: Self::LEN,
                    got: bytes.len(),
                })
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&$crate::hex(&self.0))
            }
        }
    };
}

pub(crate) use fixed_bytes;
