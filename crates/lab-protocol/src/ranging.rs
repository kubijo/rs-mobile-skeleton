//! What a phone and a reader say to each other to start measuring the distance between them.
//!
//! Ultra-wideband radios measure distance and nothing else: the two sides have to agree on a
//! session over another radio first. Here that is the lab's Bluetooth service, on one more
//! characteristic, [`ble::RANGING`](crate::ble::RANGING). The phone writes to it and the reader
//! notifies on it; each value is one message, a tag byte and then the payload.
//!
//! There are two kinds of phone. An Android phone ranges with any radio that follows the `FiRa`
//! consortium's specifications, and the two sides only need each other's short address and a
//! handful of numbers, which [`Session`] carries. An iPhone ranges only with a radio whose
//! firmware implements Apple's accessory protocol: that firmware produces a block of bytes for the
//! phone, the phone produces one for the firmware, and neither is meant to be read on the way.
//!
//! A reader with no ultra-wideband radio simply does not have the characteristic.

/// How long a short ultra-wideband address is.
pub const ADDRESS_LEN: usize = 2;
/// How long the key material of a session with a static scrambled timestamp sequence is: a
/// two-byte vendor identifier, then a six-byte initialisation vector.
pub const KEY_LEN: usize = 8;

/// The channel the lab ranges on: 7987.2 MHz, which is open to ultra-wideband in most of the
/// world, the European Union included.
pub const CHANNEL: u8 = 9;
/// The preamble code the lab ranges with.
pub const PREAMBLE: u8 = 9;
/// How often the two sides measure, in milliseconds. Android calls this its frequent rate.
pub const INTERVAL_MS: u32 = 120;
/// How long one slot of a ranging round is, in the standard's own unit: 2400 of them are 2 ms.
pub const SLOT_RSTU: u16 = 2400;
/// How many slots a ranging round has.
pub const SLOTS_PER_ROUND: u8 = 6;

/// A `FiRa` session, as the reader offers it: one phone, two-way ranging with the result sent
/// back afterwards, and a static scrambled timestamp sequence. The reader controls the session
/// and starts each round; the phone answers.
///
/// A static sequence stops an eavesdropper who has not seen this message. It does not stop a
/// relay, and it is not what a product would ship: that takes a key provisioned through a secure
/// channel, which is outside a lab's reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: u32,
    pub channel: u8,
    pub preamble: u8,
    /// The reader's own short address.
    pub reader: [u8; ADDRESS_LEN],
    pub key: [u8; KEY_LEN],
}

/// What kind of ranging a phone can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phone {
    /// A `FiRa` radio, with the short address it will answer on.
    Fira { address: [u8; ADDRESS_LEN] },
    /// An iPhone, which wants an accessory's configuration data.
    Apple,
}

/// Why a reader will not range with a phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The reader's radio is already ranging with another phone.
    Busy,
    /// The reader's radio cannot range with this kind of phone.
    WrongKind,
    /// The reader's radio failed; its log says how.
    Failed,
}

impl Refusal {
    fn to_byte(self) -> u8 {
        match self {
            Self::Busy => 0x01,
            Self::WrongKind => 0x02,
            Self::Failed => 0x03,
        }
    }

    fn from_byte(byte: u8) -> Self {
        match byte {
            0x01 => Self::Busy,
            0x02 => Self::WrongKind,
            _ => Self::Failed,
        }
    }

    /// A few words for a screen or a log.
    #[must_use]
    pub fn describe(self) -> &'static str {
        match self {
            Self::Busy => "the reader is ranging with another phone",
            Self::WrongKind => "the reader's radio cannot range with this kind of phone",
            Self::Failed => "the reader's radio failed",
        }
    }
}

/// What a phone writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FromPhone {
    /// The phone can range, and how.
    Hello(Phone),
    /// An iPhone's answer to [`FromReader::Accessory`], for the reader's firmware.
    Shareable(Vec<u8>),
    /// The phone has stopped ranging.
    Stop,
}

/// What a reader notifies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FromReader {
    /// The session to join. The reader is already ranging on it.
    Offer(Session),
    /// The reader's firmware's configuration data, for an iPhone.
    Accessory(Vec<u8>),
    /// The reader will not range.
    Refused(Refusal),
}

/// A value that was not one of this protocol's messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable;

const HELLO: u8 = 0x01;
const OFFER: u8 = 0x02;
const SHAREABLE: u8 = 0x03;
const ACCESSORY: u8 = 0x04;
const STOP: u8 = 0x05;
const REFUSED: u8 = 0x06;

const KIND_FIRA: u8 = 0x00;
const KIND_APPLE: u8 = 0x01;

impl FromPhone {
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::Hello(Phone::Fira { address }) => {
                let mut out = vec![HELLO, KIND_FIRA];
                out.extend_from_slice(address);
                out
            }
            Self::Hello(Phone::Apple) => vec![HELLO, KIND_APPLE],
            Self::Shareable(data) => {
                let mut out = vec![SHAREABLE];
                out.extend_from_slice(data);
                out
            }
            Self::Stop => vec![STOP],
        }
    }

    /// Reads what a phone wrote.
    ///
    /// # Errors
    ///
    /// When the value's tag or length is not one of this protocol's.
    pub fn decode(bytes: &[u8]) -> Result<Self, Unreadable> {
        match bytes {
            [HELLO, KIND_FIRA, first, second] => Ok(Self::Hello(Phone::Fira {
                address: [*first, *second],
            })),
            [HELLO, KIND_APPLE] => Ok(Self::Hello(Phone::Apple)),
            [SHAREABLE, data @ ..] if !data.is_empty() => Ok(Self::Shareable(data.to_vec())),
            [STOP] => Ok(Self::Stop),
            _ => Err(Unreadable),
        }
    }
}

impl FromReader {
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::Offer(session) => {
                let mut out = vec![OFFER];
                out.extend_from_slice(&session.id.to_le_bytes());
                out.push(session.channel);
                out.push(session.preamble);
                out.extend_from_slice(&session.reader);
                out.extend_from_slice(&session.key);
                out
            }
            Self::Accessory(data) => {
                let mut out = vec![ACCESSORY];
                out.extend_from_slice(data);
                out
            }
            Self::Refused(refusal) => vec![REFUSED, refusal.to_byte()],
        }
    }

    /// Reads what a reader notified.
    ///
    /// # Errors
    ///
    /// When the value's tag or length is not one of this protocol's.
    pub fn decode(bytes: &[u8]) -> Result<Self, Unreadable> {
        match bytes {
            [
                OFFER,
                id @ ..,
                channel,
                preamble,
                first,
                second,
                k0,
                k1,
                k2,
                k3,
                k4,
                k5,
                k6,
                k7,
            ] => {
                let id = <[u8; 4]>::try_from(id).map_err(|_| Unreadable)?;
                Ok(Self::Offer(Session {
                    id: u32::from_le_bytes(id),
                    channel: *channel,
                    preamble: *preamble,
                    reader: [*first, *second],
                    key: [*k0, *k1, *k2, *k3, *k4, *k5, *k6, *k7],
                }))
            }
            [ACCESSORY, data @ ..] if !data.is_empty() => Ok(Self::Accessory(data.to_vec())),
            [REFUSED, byte] => Ok(Self::Refused(Refusal::from_byte(*byte))),
            _ => Err(Unreadable),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        Session {
            id: 0x1234_5678,
            channel: CHANNEL,
            preamble: PREAMBLE,
            reader: [0xAA, 0xBB],
            key: [1, 2, 3, 4, 5, 6, 7, 8],
        }
    }

    #[test]
    fn everything_a_phone_writes_survives_the_trip() {
        for message in [
            FromPhone::Hello(Phone::Fira {
                address: [0x12, 0x34],
            }),
            FromPhone::Hello(Phone::Apple),
            FromPhone::Shareable(vec![9; 40]),
            FromPhone::Stop,
        ] {
            assert_eq!(FromPhone::decode(&message.encode()), Ok(message));
        }
    }

    #[test]
    fn everything_a_reader_notifies_survives_the_trip() {
        for message in [
            FromReader::Offer(session()),
            FromReader::Accessory(vec![7; 60]),
            FromReader::Refused(Refusal::Busy),
            FromReader::Refused(Refusal::WrongKind),
            FromReader::Refused(Refusal::Failed),
        ] {
            assert_eq!(FromReader::decode(&message.encode()), Ok(message));
        }
    }

    /// A phone that never asked for a larger packet gets twenty bytes of a notification. An
    /// offer has to arrive whole on such a phone; the accessory data is for iPhones, which ask.
    #[test]
    fn an_offer_fits_the_smallest_packet() {
        assert!(FromReader::Offer(session()).encode().len() <= 20);
    }

    #[test]
    fn what_is_not_a_message_is_unreadable() {
        assert_eq!(FromPhone::decode(&[]), Err(Unreadable));
        assert_eq!(FromPhone::decode(&[HELLO, KIND_FIRA, 1]), Err(Unreadable));
        assert_eq!(FromPhone::decode(&[SHAREABLE]), Err(Unreadable));
        assert_eq!(FromReader::decode(&[OFFER, 1, 2, 3]), Err(Unreadable));
        assert_eq!(FromReader::decode(&[ACCESSORY]), Err(Unreadable));
        assert_eq!(FromReader::decode(&[0x77]), Err(Unreadable));
    }

    #[test]
    fn an_unknown_refusal_is_a_failure() {
        assert_eq!(
            FromReader::decode(&[REFUSED, 0xEE]),
            Ok(FromReader::Refused(Refusal::Failed))
        );
    }
}
