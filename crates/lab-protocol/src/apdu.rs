//! The protocol over NFC, where the phone plays a contactless card.
//!
//! A reader first selects the lab's application by its identifier, then sends the same challenge
//! and verdict as over Bluetooth, each wrapped in a command frame. The card answers each with
//! data followed by two status bytes.

use crate::{CHALLENGE_LEN, Credential, Verdict};

/// The application identifier a reader selects. `F0` opens the range reserved for private use.
pub const AID: [u8; 7] = [0xF0, 0x4C, 0x41, 0x42, 0x4B, 0x45, 0x59];

/// The protocol version a card reports when selected.
pub const VERSION: u8 = 1;

/// Status: done.
pub const OK: [u8; 2] = [0x90, 0x00];
/// Status: no such application.
pub const NOT_FOUND: [u8; 2] = [0x6A, 0x82];
/// Status: the command is not one of the lab's.
pub const NOT_SUPPORTED: [u8; 2] = [0x6D, 0x00];
/// Status: the command's data is the wrong length.
pub const WRONG_LENGTH: [u8; 2] = [0x67, 0x00];

const CLA_ISO: u8 = 0x00;
const CLA_LAB: u8 = 0x80;
const INS_SELECT: u8 = 0xA4;
const INS_CHALLENGE: u8 = 0x10;
const INS_VERDICT: u8 = 0x20;

fn command(class: u8, instruction: u8, p1: u8, data: &[u8]) -> Vec<u8> {
    let length = u8::try_from(data.len()).expect("the lab's commands are short");
    let mut out = vec![class, instruction, p1, 0x00, length];
    out.extend_from_slice(data);
    out
}

/// The reader's first command: select the lab's application.
#[must_use]
pub fn select() -> Vec<u8> {
    command(CLA_ISO, INS_SELECT, 0x04, &AID)
}

/// The reader's challenge.
#[must_use]
pub fn challenge(challenge: &[u8; CHALLENGE_LEN]) -> Vec<u8> {
    command(CLA_LAB, INS_CHALLENGE, 0x00, challenge)
}

/// The reader's verdict, sent so that the phone can show it.
#[must_use]
pub fn verdict(verdict: Verdict) -> Vec<u8> {
    command(CLA_LAB, INS_VERDICT, 0x00, &[verdict.to_byte()])
}

/// What the card understood a command to be, for the phone's log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Understood {
    /// The lab's application was selected.
    Selected,
    /// A challenge arrived and was answered.
    Answered,
    /// The reader's verdict arrived.
    Verdict(Verdict),
    /// Something else, refused with a status.
    Refused,
}

/// The card's side: the bytes to answer a command with, and what the command was.
#[must_use]
pub fn answer(credential: &Credential, command: &[u8]) -> (Vec<u8>, Understood) {
    let refuse = |status: [u8; 2]| (status.to_vec(), Understood::Refused);

    let [class, instruction, p1, _p2, length, rest @ ..] = command else {
        return refuse(WRONG_LENGTH);
    };
    // A trailing byte naming the expected answer length is allowed and ignored.
    let length = usize::from(*length);
    let Some(data) = rest.get(..length) else {
        return refuse(WRONG_LENGTH);
    };

    match (*class, *instruction) {
        (CLA_ISO, INS_SELECT) if *p1 == 0x04 => {
            if data == AID {
                let mut out = vec![VERSION];
                out.extend_from_slice(&OK);
                (out, Understood::Selected)
            } else {
                refuse(NOT_FOUND)
            }
        }
        (CLA_LAB, INS_CHALLENGE) => match credential.respond(data) {
            Some(response) => {
                let mut out = response.to_vec();
                out.extend_from_slice(&OK);
                (out, Understood::Answered)
            }
            None => refuse(WRONG_LENGTH),
        },
        (CLA_LAB, INS_VERDICT) => match data {
            [byte] => (OK.to_vec(), Understood::Verdict(Verdict::from_byte(*byte))),
            _ => refuse(WRONG_LENGTH),
        },
        _ => refuse(NOT_SUPPORTED),
    }
}

/// The reader's side: a card's answer split into its data, or `None` unless it ended in [`OK`].
#[must_use]
pub fn accepted(answer: &[u8]) -> Option<&[u8]> {
    answer.strip_suffix(&OK)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DEFAULT_PASSPHRASE;

    fn credential() -> Credential {
        Credential::from_passphrase(DEFAULT_PASSPHRASE)
    }

    #[test]
    fn a_whole_exchange_grants() {
        let card = credential();
        let reader = credential();
        let nonce = [9; CHALLENGE_LEN];

        let (selected, what) = answer(&card, &select());
        assert_eq!(what, Understood::Selected);
        assert_eq!(accepted(&selected), Some(&[VERSION][..]));

        let (answered, what) = answer(&card, &challenge(&nonce));
        assert_eq!(what, Understood::Answered);
        let judged = reader.judge(&nonce, accepted(&answered).unwrap());
        assert_eq!(judged, Verdict::Granted);

        let (acknowledged, what) = answer(&card, &verdict(judged));
        assert_eq!(what, Understood::Verdict(Verdict::Granted));
        assert_eq!(acknowledged, OK);
    }

    #[test]
    fn another_application_is_not_found() {
        let mut other = select();
        *other.last_mut().unwrap() ^= 0xff;
        let (bytes, what) = answer(&credential(), &other);
        assert_eq!(what, Understood::Refused);
        assert_eq!(bytes, NOT_FOUND);
        assert!(accepted(&bytes).is_none());
    }

    #[test]
    fn a_select_with_an_expected_length_byte_still_selects() {
        let mut with_le = select();
        with_le.push(0x00);
        assert_eq!(answer(&credential(), &with_le).1, Understood::Selected);
    }

    #[test]
    fn a_short_challenge_and_a_truncated_frame_are_wrong_lengths() {
        let short = command(CLA_LAB, INS_CHALLENGE, 0x00, &[1, 2, 3]);
        assert_eq!(answer(&credential(), &short).0, WRONG_LENGTH);
        let truncated = &challenge(&[0; CHALLENGE_LEN])[..10];
        assert_eq!(answer(&credential(), truncated).0, WRONG_LENGTH);
        assert_eq!(answer(&credential(), &[0x80]).0, WRONG_LENGTH);
    }

    #[test]
    fn an_unknown_command_is_not_supported() {
        let unknown = command(CLA_LAB, 0x77, 0x00, &[]);
        assert_eq!(answer(&credential(), &unknown).0, NOT_SUPPORTED);
    }
}
