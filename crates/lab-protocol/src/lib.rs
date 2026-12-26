//! The wireless lab's protocol: what a phone and a reader say to each other.
//!
//! It is a test rig's protocol, not a product's. A reader sends a random challenge; the phone
//! answers with its credential's identifier and a keyed hash of the challenge; the reader says
//! whether it grants entry. The same three messages travel over Bluetooth Low Energy, as
//! characteristic values, and over NFC, wrapped in command and response frames.
//!
//! Both sides use this crate: the phone's core to answer, the harness to challenge and to judge.
//! It does no I/O and holds no state.

pub mod apdu;
pub mod bridge;
pub mod ranging;

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

/// The Bluetooth service a reader advertises, and its characteristics.
pub mod ble {
    /// The service a phone scans for.
    pub const SERVICE: &str = "7b1e0001-5c3a-4f0e-9d2b-6a8c4e1f0a01";
    /// Reader to phone, by notification: a challenge.
    pub const CHALLENGE: &str = "7b1e0002-5c3a-4f0e-9d2b-6a8c4e1f0a01";
    /// Phone to reader, by write: the response to the last challenge.
    pub const RESPONSE: &str = "7b1e0003-5c3a-4f0e-9d2b-6a8c4e1f0a01";
    /// Reader to phone, by notification: one byte, a [`Verdict`](super::Verdict).
    pub const VERDICT: &str = "7b1e0004-5c3a-4f0e-9d2b-6a8c4e1f0a01";
    /// Both ways, by write and by notification: the [`ranging`](super::ranging) messages. Only a
    /// reader with an ultra-wideband radio has it.
    pub const RANGING: &str = "7b1e0005-5c3a-4f0e-9d2b-6a8c4e1f0a01";
}

/// How long a challenge is.
pub const CHALLENGE_LEN: usize = 16;
/// How long a credential's identifier is.
pub const ID_LEN: usize = 8;
/// How much of the keyed hash a response carries.
pub const MAC_LEN: usize = 16;
/// A response: the identifier, then the truncated keyed hash.
pub const RESPONSE_LEN: usize = ID_LEN + MAC_LEN;

/// The passphrase both sides derive the lab's credential from unless told otherwise.
pub const DEFAULT_PASSPHRASE: &str = "skeleton-lab";

/// What a phone proves it holds: an identifier the reader looks up, and the key behind it.
#[derive(Clone, PartialEq, Eq)]
pub struct Credential {
    pub id: [u8; ID_LEN],
    key: [u8; 32],
}

impl std::fmt::Debug for Credential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The key stays out of logs, even a lab's.
        write!(f, "Credential({})", hex(&self.id))
    }
}

impl Credential {
    /// Derives a credential from a passphrase, so that typing the same words into the phone and
    /// the harness enrols the phone.
    #[must_use]
    pub fn from_passphrase(passphrase: &str) -> Self {
        let key: [u8; 32] = Sha256::digest(passphrase.as_bytes()).into();
        let digest = Sha256::new()
            .chain_update(b"id")
            .chain_update(key)
            .finalize();
        let mut id = [0; ID_LEN];
        id.copy_from_slice(&digest[..ID_LEN]);
        Self { id, key }
    }

    /// The same identifier with a different key: what a reader should refuse.
    #[must_use]
    pub fn forged(&self) -> Self {
        let key: [u8; 32] = Sha256::new()
            .chain_update(b"forged")
            .chain_update(self.key)
            .finalize()
            .into();
        Self { id: self.id, key }
    }

    fn mac(&self, challenge: &[u8]) -> [u8; MAC_LEN] {
        let mut mac =
            Hmac::<Sha256>::new_from_slice(&self.key).expect("HMAC takes a key of any length");
        mac.update(challenge);
        mac.update(&self.id);
        let full = mac.finalize().into_bytes();
        let mut out = [0; MAC_LEN];
        out.copy_from_slice(&full[..MAC_LEN]);
        out
    }

    /// The phone's answer to `challenge`, or `None` when the challenge is not one.
    #[must_use]
    pub fn respond(&self, challenge: &[u8]) -> Option<[u8; RESPONSE_LEN]> {
        if challenge.len() != CHALLENGE_LEN {
            return None;
        }
        let mut out = [0; RESPONSE_LEN];
        out[..ID_LEN].copy_from_slice(&self.id);
        out[ID_LEN..].copy_from_slice(&self.mac(challenge));
        Some(out)
    }

    /// The reader's judgement of `response` to the `challenge` it sent.
    #[must_use]
    pub fn judge(&self, challenge: &[u8], response: &[u8]) -> Verdict {
        if challenge.len() != CHALLENGE_LEN || response.len() != RESPONSE_LEN {
            return Verdict::Malformed;
        }
        let (id, mac) = response.split_at(ID_LEN);
        if id != self.id {
            return Verdict::UnknownCredential;
        }
        // Compared in full every time: a lab still should not teach the wrong habit.
        let expected = self.mac(challenge);
        let differing = expected
            .iter()
            .zip(mac)
            .fold(0, |sum, (left, right)| sum | (left ^ right));
        if differing == 0 {
            Verdict::Granted
        } else {
            Verdict::BadProof
        }
    }
}

/// What a reader decides, and tells the phone in one byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The credential is known and the proof holds.
    Granted,
    /// No credential with that identifier is enrolled.
    UnknownCredential,
    /// The identifier is known but the keyed hash is wrong.
    BadProof,
    /// The response was not the right shape.
    Malformed,
}

impl Verdict {
    #[must_use]
    pub fn granted(self) -> bool {
        self == Self::Granted
    }

    /// The byte that travels.
    #[must_use]
    pub fn to_byte(self) -> u8 {
        match self {
            Self::Granted => 0x01,
            Self::UnknownCredential => 0x02,
            Self::BadProof => 0x03,
            Self::Malformed => 0x04,
        }
    }

    /// Reads the byte that travelled. Anything unrecognised is a refusal.
    #[must_use]
    pub fn from_byte(byte: u8) -> Self {
        match byte {
            0x01 => Self::Granted,
            0x02 => Self::UnknownCredential,
            0x03 => Self::BadProof,
            _ => Self::Malformed,
        }
    }

    /// A few words for a screen or a log.
    #[must_use]
    pub fn describe(self) -> &'static str {
        match self {
            Self::Granted => "granted",
            Self::UnknownCredential => "refused: unknown credential",
            Self::BadProof => "refused: wrong key",
            Self::Malformed => "refused: malformed response",
        }
    }
}

/// Bytes as lowercase hexadecimal, for readouts and logs.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHALLENGE: [u8; CHALLENGE_LEN] = [7; CHALLENGE_LEN];

    #[test]
    fn the_same_passphrase_enrols_the_phone() {
        let phone = Credential::from_passphrase("open sesame");
        let reader = Credential::from_passphrase("open sesame");
        let response = phone.respond(&CHALLENGE).unwrap();
        assert_eq!(reader.judge(&CHALLENGE, &response), Verdict::Granted);
    }

    #[test]
    fn a_forged_key_is_refused_as_a_bad_proof() {
        let reader = Credential::from_passphrase(DEFAULT_PASSPHRASE);
        let response = reader.forged().respond(&CHALLENGE).unwrap();
        assert_eq!(reader.judge(&CHALLENGE, &response), Verdict::BadProof);
    }

    #[test]
    fn another_passphrase_is_an_unknown_credential() {
        let reader = Credential::from_passphrase(DEFAULT_PASSPHRASE);
        let response = Credential::from_passphrase("someone else")
            .respond(&CHALLENGE)
            .unwrap();
        assert_eq!(
            reader.judge(&CHALLENGE, &response),
            Verdict::UnknownCredential
        );
    }

    #[test]
    fn a_response_does_not_answer_another_challenge() {
        let credential = Credential::from_passphrase(DEFAULT_PASSPHRASE);
        let response = credential.respond(&CHALLENGE).unwrap();
        let replayed_against = [8; CHALLENGE_LEN];
        assert_eq!(
            credential.judge(&replayed_against, &response),
            Verdict::BadProof
        );
    }

    #[test]
    fn wrong_lengths_are_malformed() {
        let credential = Credential::from_passphrase(DEFAULT_PASSPHRASE);
        assert!(credential.respond(&[0; 3]).is_none());
        assert_eq!(credential.judge(&CHALLENGE, &[0; 5]), Verdict::Malformed);
    }

    #[test]
    fn a_verdict_survives_the_trip() {
        for verdict in [
            Verdict::Granted,
            Verdict::UnknownCredential,
            Verdict::BadProof,
            Verdict::Malformed,
        ] {
            assert_eq!(Verdict::from_byte(verdict.to_byte()), verdict);
        }
        assert_eq!(Verdict::from_byte(0xff), Verdict::Malformed);
    }

    #[test]
    fn the_key_stays_out_of_debug_output() {
        let credential = Credential::from_passphrase(DEFAULT_PASSPHRASE);
        assert_eq!(
            format!("{credential:?}"),
            format!("Credential({})", hex(&credential.id))
        );
    }
}
