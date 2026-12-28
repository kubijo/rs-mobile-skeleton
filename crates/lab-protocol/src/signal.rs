use std::fmt;

/// How strongly a radio is heard, in the whole dBm
/// that Bluetooth reports. The stronger one is the greater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SignalStrength(i8);

impl SignalStrength {
    /// What a Bluetooth radio reports when it could not measure.
    const NO_READING: i8 = 127;

    #[must_use]
    pub const fn from_dbm(dbm: i8) -> Self {
        Self(dbm)
    }

    #[must_use]
    pub const fn dbm(self) -> i8 {
        self.0
    }

    #[must_use]
    pub const fn to_byte(self) -> u8 {
        self.0.cast_unsigned()
    }

    /// Returns `None` when the radio had no reading.
    #[must_use]
    pub const fn from_byte(byte: u8) -> Option<Self> {
        match byte.cast_signed() {
            Self::NO_READING => None,
            dbm => Some(Self(dbm)),
        }
    }
}

impl fmt::Display for SignalStrength {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} dBm", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strength_survives_the_trip_as_one_byte() {
        for dbm in [-127, -60, 0, 20] {
            let strength = SignalStrength::from_dbm(dbm);
            assert_eq!(
                SignalStrength::from_byte(strength.to_byte()),
                Some(strength)
            );
        }
        assert_eq!(SignalStrength::from_dbm(-60).to_byte(), 0xC4);
    }

    #[test]
    fn no_reading_is_not_a_very_strong_signal() {
        assert_eq!(SignalStrength::from_byte(127), None);
    }
}
