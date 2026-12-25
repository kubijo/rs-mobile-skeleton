//! What the harness and the radio bridge say to each other.
//!
//! The reader's decisions are made on the development machine, by the harness. The bridge is the
//! device that has the radios: it advertises, relays what a phone writes, and exchanges NFC frames
//! on request. Each message is one frame: a tag byte, then the payload.

use crate::CHALLENGE_LEN;

/// The version of this framing. A bridge reports it in [`FromBridge::Hello`].
pub const VERSION: u8 = 1;

/// The harness's instructions to the bridge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToBridge {
    /// Ask the bridge to say which framing it speaks.
    Hello,
    /// Start or stop advertising the lab's Bluetooth service.
    BleAdvertise(bool),
    /// Notify the connected phone of a challenge.
    BleChallenge([u8; CHALLENGE_LEN]),
    /// Notify the connected phone of a verdict byte.
    BleVerdict(u8),
    /// Drop the connected phone.
    BleDisconnect,
    /// Start or stop looking for a contactless card.
    NfcPoll(bool),
    /// Send a command frame to the card in the field and report its answer.
    NfcExchange(Vec<u8>),
}

/// What the bridge reports to the harness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FromBridge {
    /// The framing version the bridge speaks.
    Hello(u8),
    /// A phone connected over Bluetooth.
    BleConnected,
    /// The phone asked to be notified of challenges: it is ready for one.
    BleSubscribed,
    /// The phone wrote a response.
    BleResponse(Vec<u8>),
    /// The phone is gone.
    BleDisconnected,
    /// A card entered the field; its anticollision identifier follows.
    NfcCardFound(Vec<u8>),
    /// The card's answer to the last [`ToBridge::NfcExchange`].
    NfcAnswer(Vec<u8>),
    /// The card left the field.
    NfcCardLost,
    /// Someone pressed the bridge's own button: a touch on the reader.
    Touched,
    /// The bridge could not do what it was asked; a code for its log follows.
    Failed(u8),
}

/// A frame that was not one of this framing's.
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
            Self::BleChallenge(challenge) => frame(BLE_CHALLENGE, challenge),
            Self::BleVerdict(byte) => frame(BLE_VERDICT, &[*byte]),
            Self::BleDisconnect => frame(BLE_DISCONNECT, &[]),
            Self::NfcPoll(on) => frame(NFC_POLL, &[u8::from(*on)]),
            Self::NfcExchange(command) => frame(NFC_EXCHANGE, command),
        }
    }

    /// Reads a frame. The bridge itself is not written in Rust; this is for tests and simulators.
    ///
    /// # Errors
    ///
    /// When the frame's tag or length is not one of this framing's.
    pub fn decode(bytes: &[u8]) -> Result<Self, Unreadable> {
        match bytes {
            [HELLO] => Ok(Self::Hello),
            [BLE_ADVERTISE, on] => Ok(Self::BleAdvertise(*on != 0)),
            [BLE_CHALLENGE, challenge @ ..] => challenge
                .try_into()
                .map(Self::BleChallenge)
                .map_err(|_| Unreadable),
            [BLE_VERDICT, byte] => Ok(Self::BleVerdict(*byte)),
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
            Self::Hello(version) => frame(HELLO, &[*version]),
            Self::BleConnected => frame(BLE_CONNECTED, &[]),
            Self::BleSubscribed => frame(BLE_SUBSCRIBED, &[]),
            Self::BleResponse(response) => frame(BLE_RESPONSE, response),
            Self::BleDisconnected => frame(BLE_DISCONNECTED, &[]),
            Self::NfcCardFound(identifier) => frame(NFC_CARD_FOUND, identifier),
            Self::NfcAnswer(answer) => frame(NFC_ANSWER, answer),
            Self::NfcCardLost => frame(NFC_CARD_LOST, &[]),
            Self::Touched => frame(TOUCHED, &[]),
            Self::Failed(code) => frame(FAILED, &[*code]),
        }
    }

    /// Reads a frame from the bridge.
    ///
    /// # Errors
    ///
    /// When the frame's tag or length is not one of this framing's.
    pub fn decode(bytes: &[u8]) -> Result<Self, Unreadable> {
        match bytes {
            [HELLO, version] => Ok(Self::Hello(*version)),
            [BLE_CONNECTED] => Ok(Self::BleConnected),
            [BLE_SUBSCRIBED] => Ok(Self::BleSubscribed),
            [BLE_RESPONSE, response @ ..] => Ok(Self::BleResponse(response.to_vec())),
            [BLE_DISCONNECTED] => Ok(Self::BleDisconnected),
            [NFC_CARD_FOUND, identifier @ ..] => Ok(Self::NfcCardFound(identifier.to_vec())),
            [NFC_ANSWER, answer @ ..] => Ok(Self::NfcAnswer(answer.to_vec())),
            [NFC_CARD_LOST] => Ok(Self::NfcCardLost),
            [TOUCHED] => Ok(Self::Touched),
            [FAILED, code] => Ok(Self::Failed(*code)),
            _ => Err(Unreadable),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_instruction_survives_the_trip() {
        for message in [
            ToBridge::Hello,
            ToBridge::BleAdvertise(true),
            ToBridge::BleAdvertise(false),
            ToBridge::BleChallenge([3; CHALLENGE_LEN]),
            ToBridge::BleVerdict(1),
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
            FromBridge::NfcCardFound(vec![4, 5, 6, 7]),
            FromBridge::NfcAnswer(vec![0x90, 0x00]),
            FromBridge::NfcCardLost,
            FromBridge::Touched,
            FromBridge::Failed(9),
        ] {
            assert_eq!(FromBridge::decode(&message.encode()), Ok(message));
        }
    }

    #[test]
    fn what_is_not_a_frame_is_unreadable() {
        assert_eq!(ToBridge::decode(&[]), Err(Unreadable));
        assert_eq!(ToBridge::decode(&[0x77]), Err(Unreadable));
        assert_eq!(ToBridge::decode(&[BLE_CHALLENGE, 1, 2]), Err(Unreadable));
        assert_eq!(FromBridge::decode(&[HELLO]), Err(Unreadable));
        assert_eq!(FromBridge::decode(&[BLE_CONNECTED, 0]), Err(Unreadable));
    }
}
