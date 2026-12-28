//! What the harness and the radio bridge say to each other.
//!
//! The harness, on the development machine, makes the decisions;
//! the bridge is the device that has the radios.
//! Each message is one frame: a tag byte, then the payload.

use std::fmt;

use crate::{Challenge, SignalStrength, Verdict, hex, ranging::Distance};

/// A version of this framing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FramingVersion(u8);

/// The one spoken here.
pub const VERSION: FramingVersion = FramingVersion(1);

impl fmt::Display for FramingVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// What a card calls itself so that a reader can tell it
/// from the others in its field. A phone makes up a new one each time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardId(Vec<u8>);

impl CardId {
    #[must_use]
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

impl fmt::Display for CardId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&hex(&self.0))
    }
}

/// Why a bridge could not do something. Each has codes of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FailureCode(u8);

impl FailureCode {
    #[must_use]
    pub const fn new(code: u8) -> Self {
        Self(code)
    }
}

impl fmt::Display for FailureCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The harness's instructions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToBridge {
    /// Answered by [`FromBridge::Hello`].
    Hello,
    /// Start or stop advertising the lab's service.
    BleAdvertise(bool),
    BleChallenge(Challenge),
    BleVerdict(Verdict),
    BleDisconnect,
    /// Start or stop looking for a card.
    NfcPoll(bool),
    /// A command frame for the card in the field.
    NfcExchange(Vec<u8>),
}

/// The bridge's reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FromBridge {
    /// What the bridge speaks.
    Hello(FramingVersion),
    BleConnected,
    /// The phone asked to be notified of challenges: it is ready for one.
    BleSubscribed,
    /// What the phone wrote, which may not be a response at all.
    BleResponse(Vec<u8>),
    BleDisconnected,
    /// How far the phone is.
    ///
    /// A bridge with an ultra-wideband radio agrees the session with
    /// the phone on its own, over the [`ranging`](crate::ranging) service.
    Ranged(Distance),
    RangingEnded,
    /// How strongly the bridge hears the phone.
    SignalAtReader(SignalStrength),
    /// How strongly the phone says it hears the bridge.
    SignalAtPhone(SignalStrength),
    NfcCardFound(CardId),
    /// The card's answer to [`ToBridge::NfcExchange`].
    NfcAnswer(Vec<u8>),
    NfcCardLost,
    /// Someone pressed the bridge's own button.
    Touched,
    /// It could not do what it was asked.
    Failed(FailureCode),
}

/// Not one of this framing's frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable;

const HELLO: u8 = 0x01;
const BLE_ADVERTISE: u8 = 0x10;
const BLE_CHALLENGE: u8 = 0x11;
const BLE_VERDICT: u8 = 0x12;
const BLE_DISCONNECT: u8 = 0x13;
const NFC_POLL: u8 = 0x20;
const NFC_EXCHANGE: u8 = 0x21;

const BLE_CONNECTED: u8 = 0x90;
const BLE_SUBSCRIBED: u8 = 0x91;
const BLE_RESPONSE: u8 = 0x92;
const BLE_DISCONNECTED: u8 = 0x93;
const RANGED: u8 = 0x94;
const RANGING_ENDED: u8 = 0x95;
const SIGNAL_AT_READER: u8 = 0x96;
const SIGNAL_AT_PHONE: u8 = 0x97;
const NFC_CARD_FOUND: u8 = 0xA0;
const NFC_ANSWER: u8 = 0xA1;
const NFC_CARD_LOST: u8 = 0xA2;
const TOUCHED: u8 = 0xB0;
const FAILED: u8 = 0xEE;

fn frame(tag: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + payload.len());
    out.push(tag);
    out.extend_from_slice(payload);
    out
}

impl ToBridge {
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::Hello => frame(HELLO, &[]),
            Self::BleAdvertise(on) => frame(BLE_ADVERTISE, &[u8::from(*on)]),
            Self::BleChallenge(challenge) => frame(BLE_CHALLENGE, challenge.as_bytes()),
            Self::BleVerdict(verdict) => frame(BLE_VERDICT, &[verdict.to_byte()]),
            Self::BleDisconnect => frame(BLE_DISCONNECT, &[]),
            Self::NfcPoll(on) => frame(NFC_POLL, &[u8::from(*on)]),
            Self::NfcExchange(command) => frame(NFC_EXCHANGE, command),
        }
    }

    /// For tests and simulators: no real bridge is written in Rust.
    ///
    /// # Errors
    ///
    /// When the tag or the length is not one of this framing's.
    pub fn decode(bytes: &[u8]) -> Result<Self, Unreadable> {
        match bytes {
            [HELLO] => Ok(Self::Hello),
            [BLE_ADVERTISE, on] => Ok(Self::BleAdvertise(*on != 0)),
            [BLE_CHALLENGE, challenge @ ..] => challenge
                .try_into()
                .map(Self::BleChallenge)
                .map_err(|_| Unreadable),
            [BLE_VERDICT, byte] => Ok(Self::BleVerdict(Verdict::from_byte(*byte))),
            [BLE_DISCONNECT] => Ok(Self::BleDisconnect),
            [NFC_POLL, on] => Ok(Self::NfcPoll(*on != 0)),
            [NFC_EXCHANGE, command @ ..] => Ok(Self::NfcExchange(command.to_vec())),
            _ => Err(Unreadable),
        }
    }
}

impl FromBridge {
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::Hello(version) => frame(HELLO, &[version.0]),
            Self::BleConnected => frame(BLE_CONNECTED, &[]),
            Self::BleSubscribed => frame(BLE_SUBSCRIBED, &[]),
            Self::BleResponse(response) => frame(BLE_RESPONSE, response),
            Self::BleDisconnected => frame(BLE_DISCONNECTED, &[]),
            Self::Ranged(distance) => frame(RANGED, &distance.centimetres().to_le_bytes()),
            Self::RangingEnded => frame(RANGING_ENDED, &[]),
            Self::SignalAtReader(strength) => frame(SIGNAL_AT_READER, &[strength.to_byte()]),
            Self::SignalAtPhone(strength) => frame(SIGNAL_AT_PHONE, &[strength.to_byte()]),
            Self::NfcCardFound(card) => frame(NFC_CARD_FOUND, &card.0),
            Self::NfcAnswer(answer) => frame(NFC_ANSWER, answer),
            Self::NfcCardLost => frame(NFC_CARD_LOST, &[]),
            Self::Touched => frame(TOUCHED, &[]),
            Self::Failed(code) => frame(FAILED, &[code.0]),
        }
    }

    /// # Errors
    ///
    /// When the tag or the length is not one of this framing's.
    pub fn decode(bytes: &[u8]) -> Result<Self, Unreadable> {
        match bytes {
            [HELLO, version] => Ok(Self::Hello(FramingVersion(*version))),
            [BLE_CONNECTED] => Ok(Self::BleConnected),
            [BLE_SUBSCRIBED] => Ok(Self::BleSubscribed),
            [BLE_RESPONSE, response @ ..] => Ok(Self::BleResponse(response.to_vec())),
            [BLE_DISCONNECTED] => Ok(Self::BleDisconnected),
            [RANGED, low, high] => {
                let centimetres = u16::from_le_bytes([*low, *high]);
                Ok(Self::Ranged(Distance::from_centimetres(centimetres)))
            }
            [RANGING_ENDED] => Ok(Self::RangingEnded),
            [SIGNAL_AT_READER, byte] => SignalStrength::from_byte(*byte)
                .map(Self::SignalAtReader)
                .ok_or(Unreadable),
            [SIGNAL_AT_PHONE, byte] => SignalStrength::from_byte(*byte)
                .map(Self::SignalAtPhone)
                .ok_or(Unreadable),
            [NFC_CARD_FOUND, card @ ..] => Ok(Self::NfcCardFound(CardId(card.to_vec()))),
            [NFC_ANSWER, answer @ ..] => Ok(Self::NfcAnswer(answer.to_vec())),
            [NFC_CARD_LOST] => Ok(Self::NfcCardLost),
            [TOUCHED] => Ok(Self::Touched),
            [FAILED, code] => Ok(Self::Failed(FailureCode(*code))),
            _ => Err(Unreadable),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Response, Uuid};

    #[test]
    fn every_instruction_survives_the_trip() {
        for message in [
            ToBridge::Hello,
            ToBridge::BleAdvertise(true),
            ToBridge::BleAdvertise(false),
            ToBridge::BleChallenge(Challenge::new([3; Challenge::LEN])),
            ToBridge::BleVerdict(Verdict::Granted),
            ToBridge::BleDisconnect,
            ToBridge::NfcPoll(true),
            ToBridge::NfcExchange(vec![0x00, 0xA4, 0x04, 0x00]),
        ] {
            assert_eq!(ToBridge::decode(&message.encode()), Ok(message));
        }
    }

    #[test]
    fn every_report_survives_the_trip() {
        for message in [
            FromBridge::Hello(VERSION),
            FromBridge::BleConnected,
            FromBridge::BleSubscribed,
            FromBridge::BleResponse(vec![1, 2, 3]),
            FromBridge::BleDisconnected,
            FromBridge::Ranged(Distance::from_centimetres(142)),
            FromBridge::RangingEnded,
            FromBridge::SignalAtReader(SignalStrength::from_dbm(-52)),
            FromBridge::SignalAtPhone(SignalStrength::from_dbm(-54)),
            FromBridge::NfcCardFound(CardId(vec![4, 5, 6, 7])),
            FromBridge::NfcAnswer(vec![0x90, 0x00]),
            FromBridge::NfcCardLost,
            FromBridge::Touched,
            FromBridge::Failed(FailureCode(9)),
        ] {
            assert_eq!(FromBridge::decode(&message.encode()), Ok(message));
        }
    }

    /// Both bridges are built outside this workspace,
    /// so each has a copy of the identifiers and tags.
    #[test]
    fn the_bridge_apps_header_agrees() {
        let header =
            include_str!("../../../firmware/flipper/lab_bridge/lab_ids.h").replace("\\\n", " ");
        let defined = |name: &str| -> String {
            header
                .lines()
                .find_map(|line| line.strip_prefix(&format!("#define {name} ")))
                .unwrap_or_else(|| panic!("the header does not define {name}"))
                .trim()
                .to_owned()
        };
        let number = |name: &str| -> u8 {
            let text = defined(name);
            match text.strip_prefix("0x") {
                Some(hex) => u8::from_str_radix(hex, 16),
                None => text.parse(),
            }
            .unwrap_or_else(|_| panic!("{name} is not a byte: {text}"))
        };
        // The radio stack reads a 128-bit identifier backwards.
        let reversed = |uuid: Uuid| -> String {
            let bytes: Vec<String> = uuid
                .as_bytes()
                .iter()
                .rev()
                .map(|byte| format!("0x{byte:02x}"))
                .collect();
            format!("{{{}}}", bytes.join(", "))
        };

        for (name, uuid) in [
            ("LAB_SERVICE_UUID", crate::ble::SERVICE),
            ("LAB_CHALLENGE_UUID", crate::ble::CHALLENGE),
            ("LAB_RESPONSE_UUID", crate::ble::RESPONSE),
            ("LAB_VERDICT_UUID", crate::ble::VERDICT),
        ] {
            assert_eq!(defined(name), reversed(uuid), "{name}");
        }
        assert_eq!(
            defined("LAB_COMPANY"),
            format!("0x{:04X}", crate::ReaderTag::COMPANY)
        );
        for (name, value) in [
            ("LAB_FRAMING_VERSION", VERSION.0),
            ("LAB_TO_HELLO", HELLO),
            ("LAB_TO_BLE_ADVERTISE", BLE_ADVERTISE),
            ("LAB_TO_BLE_CHALLENGE", BLE_CHALLENGE),
            ("LAB_TO_BLE_VERDICT", BLE_VERDICT),
            ("LAB_TO_BLE_DISCONNECT", BLE_DISCONNECT),
            ("LAB_TO_NFC_POLL", NFC_POLL),
            ("LAB_TO_NFC_EXCHANGE", NFC_EXCHANGE),
            ("LAB_FROM_HELLO", HELLO),
            ("LAB_FROM_BLE_CONNECTED", BLE_CONNECTED),
            ("LAB_FROM_BLE_SUBSCRIBED", BLE_SUBSCRIBED),
            ("LAB_FROM_BLE_RESPONSE", BLE_RESPONSE),
            ("LAB_FROM_BLE_DISCONNECTED", BLE_DISCONNECTED),
            ("LAB_FROM_NFC_CARD_FOUND", NFC_CARD_FOUND),
            ("LAB_FROM_NFC_ANSWER", NFC_ANSWER),
            ("LAB_FROM_NFC_CARD_LOST", NFC_CARD_LOST),
            ("LAB_FROM_TOUCHED", TOUCHED),
            ("LAB_FROM_FAILED", FAILED),
        ] {
            assert_eq!(number(name), value, "{name}");
        }
        assert_eq!(usize::from(number("LAB_CHALLENGE_LEN")), Challenge::LEN);
        assert_eq!(usize::from(number("LAB_RESPONSE_LEN")), Response::LEN);
    }

    #[test]
    fn the_board_sketchs_header_agrees() {
        let header = include_str!("../../../firmware/stella/lab_bridge/lab_ids.h");
        let defined = |name: &str| -> &str {
            header
                .lines()
                .find_map(|line| line.strip_prefix(&format!("#define {name} ")))
                .unwrap_or_else(|| panic!("the header does not define {name}"))
                .trim()
        };
        let number = |name: &str| -> usize {
            let text = defined(name);
            match text.strip_prefix("0x") {
                Some(hex) => usize::from_str_radix(hex, 16),
                None => text.parse(),
            }
            .unwrap_or_else(|_| panic!("{name} is not a number: {text}"))
        };

        for (name, uuid) in [
            ("LAB_SERVICE_UUID", crate::ble::SERVICE),
            ("LAB_CHALLENGE_UUID", crate::ble::CHALLENGE),
            ("LAB_RESPONSE_UUID", crate::ble::RESPONSE),
            ("LAB_VERDICT_UUID", crate::ble::VERDICT),
            ("LAB_SIGNAL_UUID", crate::ble::SIGNAL),
        ] {
            assert_eq!(defined(name), format!("\"{uuid}\""), "{name}");
        }
        for (name, value) in [
            ("LAB_FRAMING_VERSION", VERSION.0),
            ("LAB_TO_HELLO", HELLO),
            ("LAB_TO_BLE_ADVERTISE", BLE_ADVERTISE),
            ("LAB_TO_BLE_CHALLENGE", BLE_CHALLENGE),
            ("LAB_TO_BLE_VERDICT", BLE_VERDICT),
            ("LAB_TO_BLE_DISCONNECT", BLE_DISCONNECT),
            ("LAB_FROM_HELLO", HELLO),
            ("LAB_FROM_BLE_CONNECTED", BLE_CONNECTED),
            ("LAB_FROM_BLE_SUBSCRIBED", BLE_SUBSCRIBED),
            ("LAB_FROM_BLE_RESPONSE", BLE_RESPONSE),
            ("LAB_FROM_BLE_DISCONNECTED", BLE_DISCONNECTED),
            ("LAB_FROM_RANGED", RANGED),
            ("LAB_FROM_RANGING_ENDED", RANGING_ENDED),
            ("LAB_FROM_SIGNAL_AT_READER", SIGNAL_AT_READER),
            ("LAB_FROM_SIGNAL_AT_PHONE", SIGNAL_AT_PHONE),
            ("LAB_FROM_FAILED", FAILED),
        ] {
            assert_eq!(number(name), usize::from(value), "{name}");
        }
        assert_eq!(number("LAB_CHALLENGE_LEN"), Challenge::LEN);
        assert_eq!(number("LAB_RESPONSE_LEN"), Response::LEN);
        // The harness's own is `MARK`, in `stella.rs`.
        assert_eq!(defined("LAB_LINE_MARK"), "'@'");
    }

    #[test]
    fn what_is_not_a_frame_is_unreadable() {
        assert_eq!(ToBridge::decode(&[]), Err(Unreadable));
        assert_eq!(ToBridge::decode(&[0x77]), Err(Unreadable));
        assert_eq!(ToBridge::decode(&[BLE_CHALLENGE, 1, 2]), Err(Unreadable));
        assert_eq!(FromBridge::decode(&[HELLO]), Err(Unreadable));
        assert_eq!(FromBridge::decode(&[BLE_CONNECTED, 0]), Err(Unreadable));
        // What a phone writes is passed on unchecked.
        assert_eq!(FromBridge::decode(&[SIGNAL_AT_PHONE]), Err(Unreadable));
        assert_eq!(FromBridge::decode(&[SIGNAL_AT_PHONE, 127]), Err(Unreadable));
    }
}
