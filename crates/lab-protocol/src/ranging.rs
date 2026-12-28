//! How a phone and an accessory agree to measure the distance
//! between them.
//!
//! Ultra-wideband radios only measure, so this goes over Bluetooth.
//! The exchange is the one from Apple's sample for third-party
//! accessories. The chip makers' firmware follows it and extends it
//! to Android, so a board that runs that firmware works as shipped.
//!
//! It has a [`SERVICE`] of its own, beside the lab's.
//! Each value is one message: a tag byte, then the payload.
//!
//!  1. The phone says which kind it is, with
//!     [`FromPhone::InitializeApple`] or
//!     [`FromPhone::InitializeAndroid`].
//!  2. The accessory sends its side: [`FromAccessory::Initialized`].
//!     For Android that is an [`Accessory`],
//!     and for an iPhone a block that only iOS reads.
//!  3. The phone sends its own: [`FromPhone::ConfigureAndStart`].
//!     From Android that is a [`PhoneConfig`],
//!     and from an iPhone a block that only the firmware reads.
//!  4. The accessory says [`FromAccessory::Started`], and both range.

use std::fmt;

use uuid::{Uuid, uuid};

use crate::fixed_bytes;

/// The usual identifiers of a serial port over Bluetooth,
/// which is what Apple's sample uses.
pub const SERVICE: Uuid = uuid!("6e400001-b5a3-f393-e0a9-e50e24dcca9e");
/// Written by the phone.
pub const WRITE: Uuid = uuid!("6e400002-b5a3-f393-e0a9-e50e24dcca9e");
/// Notified by the accessory.
pub const NOTIFY: Uuid = uuid!("6e400003-b5a3-f393-e0a9-e50e24dcca9e");

/// How far a phone is from a reader, up to 655 metres,
/// which is further than the radio reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Distance(u16);

impl Distance {
    #[must_use]
    pub const fn from_centimetres(centimetres: u16) -> Self {
        Self(centimetres)
    }

    #[must_use]
    pub const fn centimetres(self) -> u16 {
        self.0
    }

    #[must_use]
    pub const fn saturating_add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }

    #[must_use]
    pub const fn saturating_sub(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0))
    }
}

/// In whole centimetres, with the unit.
impl fmt::Display for Distance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} cm", self.0)
    }
}

fixed_bytes! {
    /// What one radio calls the other during a session.
    ShortAddress, 2
}

fixed_bytes! {
    /// A two-byte vendor identifier and a six-byte initialisation vector,
    /// for a static scrambled timestamp sequence.
    SessionKey, 8
}

/// Picked at random by the phone, for one session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionId(u32);

impl SessionId {
    #[must_use]
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:08x}", self.0)
    }
}

/// An ultra-wideband channel, by its number in IEEE 802.15.4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Channel(u8);

impl Channel {
    #[must_use]
    pub const fn new(number: u8) -> Self {
        Self(number)
    }

    #[must_use]
    pub const fn number(self) -> u8 {
        self.0
    }
}

/// The pattern a packet opens with, by its index in IEEE 802.15.4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preamble(u8);

impl Preamble {
    #[must_use]
    pub const fn new(index: u8) -> Self {
        Self(index)
    }

    #[must_use]
    pub const fn index(self) -> u8 {
        self.0
    }
}

/// 7987.2 MHz, which is open to ultra-wideband in most of the world,
/// the European Union included.
pub const CHANNEL: Channel = Channel::new(9);
pub const PREAMBLE: Preamble = Preamble::new(10);
/// What the accessory's firmware expects of an Android phone.
///
/// It is the same for everyone, so it keeps nobody out.
/// A product would provision a key through a secure channel.
pub const KEY: SessionKey = SessionKey::new([0x08, 0x07, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06]);

/// Two-way ranging with one peer
/// and a static scrambled timestamp sequence.
const PROFILE: u8 = 1;
/// The accessory starts each round, and the phone answers.
const ACCESSORY_CONTROLS: u8 = 1;
/// The version of the exchange, as the demo apps send it.
const SPEC: [u8; 4] = [0x01, 0x00, 0x00, 0x00];

/// What an accessory tells an Android phone about itself,
/// as far as the lab needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accessory {
    pub address: ShortAddress,
}

impl Accessory {
    /// Sixteen bytes of versions and capabilities, then the address.
    pub const LEN: usize = 18;

    /// # Errors
    ///
    /// When there is less than [`Self::LEN`] of it.
    pub fn parse(data: &[u8]) -> Result<Self, Unreadable> {
        data.get(Self::LEN - ShortAddress::LEN..Self::LEN)
            .and_then(|bytes| ShortAddress::try_from(bytes).ok())
            .map(|address| Self { address })
            .ok_or(Unreadable)
    }
}

/// The session an Android phone picks, as it tells the accessory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhoneConfig {
    pub session: SessionId,
    /// The address the phone will answer on.
    pub address: ShortAddress,
}

impl PhoneConfig {
    /// In the order the accessory's firmware reads it.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = SPEC.to_vec();
        out.extend_from_slice(&self.session.get().to_be_bytes());
        out.extend_from_slice(&[
            PREAMBLE.index(),
            CHANNEL.number(),
            PROFILE,
            ACCESSORY_CONTROLS,
        ]);
        out.extend_from_slice(self.address.as_bytes());
        out
    }
}

/// What a phone writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FromPhone {
    InitializeApple,
    InitializeAndroid,
    ConfigureAndStart(Vec<u8>),
    Stop,
}

/// What an accessory notifies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FromAccessory {
    Initialized(Vec<u8>),
    Started,
    Stopped,
}

/// Not one of this exchange's messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable;

const INITIALIZE_APPLE: u8 = 0x0A;
const INITIALIZE_ANDROID: u8 = 0xA5;
const CONFIGURE_AND_START: u8 = 0x0B;
const STOP: u8 = 0x0C;

const INITIALIZED: u8 = 0x01;
const STARTED: u8 = 0x02;
const STOPPED: u8 = 0x03;

impl FromPhone {
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::InitializeApple => vec![INITIALIZE_APPLE],
            Self::InitializeAndroid => vec![INITIALIZE_ANDROID],
            Self::ConfigureAndStart(data) => {
                let mut out = vec![CONFIGURE_AND_START];
                out.extend_from_slice(data);
                out
            }
            Self::Stop => vec![STOP],
        }
    }

    /// # Errors
    ///
    /// When it is not one of these messages.
    pub fn decode(bytes: &[u8]) -> Result<Self, Unreadable> {
        match bytes {
            [INITIALIZE_APPLE] => Ok(Self::InitializeApple),
            [INITIALIZE_ANDROID] => Ok(Self::InitializeAndroid),
            [CONFIGURE_AND_START, data @ ..] if !data.is_empty() => {
                Ok(Self::ConfigureAndStart(data.to_vec()))
            }
            [STOP] => Ok(Self::Stop),
            _ => Err(Unreadable),
        }
    }
}

impl FromAccessory {
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::Initialized(data) => {
                let mut out = vec![INITIALIZED];
                out.extend_from_slice(data);
                out
            }
            Self::Started => vec![STARTED],
            Self::Stopped => vec![STOPPED],
        }
    }

    /// # Errors
    ///
    /// When it is not one of these messages.
    pub fn decode(bytes: &[u8]) -> Result<Self, Unreadable> {
        match bytes {
            [INITIALIZED, data @ ..] if !data.is_empty() => Ok(Self::Initialized(data.to_vec())),
            [STARTED] => Ok(Self::Started),
            [STOPPED] => Ok(Self::Stopped),
            _ => Err(Unreadable),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_a_phone_writes_survives_the_trip() {
        for message in [
            FromPhone::InitializeApple,
            FromPhone::InitializeAndroid,
            FromPhone::ConfigureAndStart(vec![9; 30]),
            FromPhone::Stop,
        ] {
            assert_eq!(FromPhone::decode(&message.encode()), Ok(message));
        }
    }

    #[test]
    fn everything_an_accessory_notifies_survives_the_trip() {
        for message in [
            FromAccessory::Initialized(vec![7; 37]),
            FromAccessory::Started,
            FromAccessory::Stopped,
        ] {
            assert_eq!(FromAccessory::decode(&message.encode()), Ok(message));
        }
    }

    /// The layout is that of a published Android demo for this firmware.
    #[test]
    fn an_android_phones_session_is_laid_out_as_the_firmware_reads_it() {
        let config = PhoneConfig {
            session: SessionId::new(0x1234_5678),
            address: ShortAddress::new([0xAB, 0xCD]),
        };
        assert_eq!(
            config.encode(),
            [
                0x01, 0x00, 0x00, 0x00, 0x12, 0x34, 0x56, 0x78, 10, 9, 1, 1, 0xAB, 0xCD
            ]
        );
    }

    /// Twenty bytes each way, unless the phone asks for more.
    /// An iPhone does that on its own.
    #[test]
    fn an_android_exchange_fits_the_smallest_packet() {
        let config = PhoneConfig {
            session: SessionId::new(1),
            address: ShortAddress::new([0, 0]),
        };
        let written = FromPhone::ConfigureAndStart(config.encode()).encode();
        let notified = FromAccessory::Initialized(vec![0; Accessory::LEN]).encode();
        assert!(written.len() <= 20);
        assert!(notified.len() <= 20);
    }

    #[test]
    fn an_accessorys_address_is_the_last_two_bytes() {
        let mut data = vec![0; Accessory::LEN];
        data[16] = 0x4C;
        data[17] = 0x42;
        assert_eq!(
            Accessory::parse(&data),
            Ok(Accessory {
                address: ShortAddress::new([0x4C, 0x42])
            })
        );
        assert_eq!(Accessory::parse(&data[..17]), Err(Unreadable));
    }

    #[test]
    fn what_is_not_a_message_is_unreadable() {
        assert_eq!(FromPhone::decode(&[]), Err(Unreadable));
        assert_eq!(FromPhone::decode(&[CONFIGURE_AND_START]), Err(Unreadable));
        assert_eq!(FromAccessory::decode(&[INITIALIZED]), Err(Unreadable));
        assert_eq!(FromAccessory::decode(&[0x77]), Err(Unreadable));
    }
}
