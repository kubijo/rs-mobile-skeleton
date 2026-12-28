//! The protocol over NFC, where the phone plays a contactless card.
//!
//! A reader selects the lab's application, then sends
//! the challenge and the verdict, each in a command frame.
//! The card answers each with data and two status bytes.

use crate::{Challenge, Credential, Verdict, fixed_bytes};

fixed_bytes! {
    /// Names an application on a card.
    ApplicationId, 7
}

/// The lab's own.
/// `F0` opens the range reserved for private use.
pub const AID: ApplicationId = ApplicationId::new([0xF0, 0x4C, 0x41, 0x42, 0x4B, 0x45, 0x59]);

/// The version of this protocol, which a card reports when selected.
const VERSION: u8 = 1;

fixed_bytes! {
    /// The bytes that end an answer, by ISO 7816-4.
    Status, 2
}

impl Status {
    pub const OK: Self = Self::new([0x90, 0x00]);
    pub const NOT_FOUND: Self = Self::new([0x6A, 0x82]);
    pub const NOT_SUPPORTED: Self = Self::new([0x6D, 0x00]);
    pub const WRONG_LENGTH: Self = Self::new([0x67, 0x00]);

    /// An answer that ends in this.
    #[must_use]
    pub fn after(&self, data: &[u8]) -> Vec<u8> {
        [data, self.as_bytes()].concat()
    }
}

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

/// The reader's first command.
#[must_use]
pub fn select() -> Vec<u8> {
    command(CLA_ISO, INS_SELECT, 0x04, AID.as_bytes())
}

#[must_use]
pub fn challenge(challenge: &Challenge) -> Vec<u8> {
    command(CLA_LAB, INS_CHALLENGE, 0x00, challenge.as_bytes())
}

/// Sent only so that the phone can show it.
#[must_use]
pub fn verdict(verdict: Verdict) -> Vec<u8> {
    command(CLA_LAB, INS_VERDICT, 0x00, &[verdict.to_byte()])
}

/// What the card took a command to be, for the phone's log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Understood {
    Selected,
    /// It was a challenge, which has its response.
    Answered,
    Verdict(Verdict),
    /// Anything else.
    Refused,
}

/// The card's side: the answer to a command, and what the command was.
#[must_use]
pub fn answer(credential: &Credential, command: &[u8]) -> (Vec<u8>, Understood) {
    let refuse = |status: Status| (status.after(&[]), Understood::Refused);

    let [class, instruction, p1, _p2, length, rest @ ..] = command else {
        return refuse(Status::WRONG_LENGTH);
    };
    // A trailing byte with the expected answer's length is ignored.
    let length = usize::from(*length);
    let Some(data) = rest.get(..length) else {
        return refuse(Status::WRONG_LENGTH);
    };

    match (*class, *instruction) {
        (CLA_ISO, INS_SELECT) if *p1 == 0x04 => {
            if data == AID.as_bytes() {
                (Status::OK.after(&[VERSION]), Understood::Selected)
            } else {
                refuse(Status::NOT_FOUND)
            }
        }
        (CLA_LAB, INS_CHALLENGE) => match Challenge::try_from(data) {
            Ok(challenge) => (
                Status::OK.after(credential.respond(&challenge).as_bytes()),
                Understood::Answered,
            ),
            Err(_) => refuse(Status::WRONG_LENGTH),
        },
        (CLA_LAB, INS_VERDICT) => match data {
            [byte] => (
                Status::OK.after(&[]),
                Understood::Verdict(Verdict::from_byte(*byte)),
            ),
            _ => refuse(Status::WRONG_LENGTH),
        },
        _ => refuse(Status::NOT_SUPPORTED),
    }
}

/// The reader's side: the data of an answer that ends in [`Status::OK`].
#[must_use]
pub fn accepted(answer: &[u8]) -> Option<&[u8]> {
    answer.strip_suffix(Status::OK.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the default credential's card answers.
    fn answer_to(command: &[u8]) -> Vec<u8> {
        answer(&Credential::default(), command).0
    }

    #[test]
    fn a_whole_exchange_grants() {
        let card = Credential::default();
        let reader = Credential::default();
        let nonce = Challenge::new([9; Challenge::LEN]);

        let (selected, what) = answer(&card, &select());
        assert_eq!(what, Understood::Selected);
        assert_eq!(accepted(&selected), Some(&[VERSION][..]));

        let (answered, what) = answer(&card, &challenge(&nonce));
        assert_eq!(what, Understood::Answered);
        let judged = reader.judge(&nonce, accepted(&answered).unwrap());
        assert_eq!(judged, Verdict::Granted);

        let (acknowledged, what) = answer(&card, &verdict(judged));
        assert_eq!(what, Understood::Verdict(Verdict::Granted));
        assert_eq!(acknowledged, [0x90, 0x00]);
    }

    #[test]
    fn another_application_is_not_found() {
        let mut other = select();
        *other.last_mut().unwrap() ^= 0xff;
        let (bytes, what) = answer(&Credential::default(), &other);
        assert_eq!(what, Understood::Refused);
        assert_eq!(bytes, *Status::NOT_FOUND.as_bytes());
        assert!(accepted(&bytes).is_none());
    }

    #[test]
    fn a_select_with_an_expected_length_byte_still_selects() {
        let mut with_le = select();
        with_le.push(0x00);
        let (_, what) = answer(&Credential::default(), &with_le);
        assert_eq!(what, Understood::Selected);
    }

    #[test]
    fn a_short_challenge_and_a_truncated_frame_are_wrong_lengths() {
        let short = command(CLA_LAB, INS_CHALLENGE, 0x00, &[1, 2, 3]);
        let truncated = &challenge(&Challenge::new([0; Challenge::LEN]))[..10];
        for command in [&short, truncated, &[0x80]] {
            assert_eq!(answer_to(command), *Status::WRONG_LENGTH.as_bytes());
        }
    }

    #[test]
    fn an_unknown_command_is_not_supported() {
        let unknown = command(CLA_LAB, 0x77, 0x00, &[]);
        assert_eq!(answer_to(&unknown), *Status::NOT_SUPPORTED.as_bytes());
    }
}
