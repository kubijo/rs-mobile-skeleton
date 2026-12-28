//! What a phone and a reader in the wireless lab say to each other.
//! It is a test rig's protocol, not a product's.
//!
//!  1. The reader sends a random challenge.
//!  2. The phone answers with its credential's identifier
//!     and a keyed hash of the challenge.
//!  3. The reader says whether it grants entry.
//!
//! Over Bluetooth Low Energy these are characteristic values,
//! and over NFC they are wrapped in frames ([`apdu`]).

pub mod apdu;
pub mod bridge;
mod bytes;
pub mod ranging;
mod signal;

use std::fmt;

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

pub use bytes::WrongLength;
use bytes::fixed_bytes;
pub use signal::SignalStrength;
pub use uuid::Uuid;

/// The Bluetooth service a reader advertises, and its characteristics.
pub mod ble {
    use uuid::{Uuid, uuid};

    pub const SERVICE: Uuid = uuid!("7b1e0001-5c3a-4f0e-9d2b-6a8c4e1f0a01");
    /// Notified by the reader.
    pub const CHALLENGE: Uuid = uuid!("7b1e0002-5c3a-4f0e-9d2b-6a8c4e1f0a01");
    /// Written by the phone.
    pub const RESPONSE: Uuid = uuid!("7b1e0003-5c3a-4f0e-9d2b-6a8c4e1f0a01");
    /// Notified by the reader: one byte, a [`Verdict`](super::Verdict).
    pub const VERDICT: Uuid = uuid!("7b1e0004-5c3a-4f0e-9d2b-6a8c4e1f0a01");
    /// Written by the phone: one byte, the [`SignalStrength`](super::SignalStrength)
    /// it hears the reader at. It takes no part in the exchange,
    /// and a reader that records nothing goes without it.
    pub const SIGNAL: Uuid = uuid!("7b1e0005-5c3a-4f0e-9d2b-6a8c4e1f0a01");
}

/// Sixteen bits that come from a reader's device itself,
/// which it advertises as manufacturer-specific data.
///
/// A phone knows a reader by the address it advertises from,
/// which a new firmware or another adapter may change.
/// The tag stays, so the phone can tell that it is the same reader.
///
/// It is not in the name: beside the lab's 128-bit service,
/// the Flipper's radio leaves room for no more than five letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReaderTag(u16);

impl ReaderTag {
    /// The company the data is filed under: the one the Bluetooth SIG
    /// keeps for testing, as the lab is no product.
    pub const COMPANY: u16 = 0xFFFF;

    #[must_use]
    pub const fn from_bits(bits: u16) -> Self {
        Self(bits)
    }

    /// Folds an identifier the device has of its own,
    /// such as an address, two bytes at a time.
    #[must_use]
    pub fn folded(identifier: &[u8]) -> Self {
        let bits = identifier.chunks(2).fold(0, |bits, pair| {
            let high = pair[0];
            let low = pair.get(1).copied().unwrap_or(0);
            bits ^ u16::from_be_bytes([high, low])
        });
        Self(bits)
    }

    /// What is advertised under [`ReaderTag::COMPANY`]:
    /// the tag, most significant byte first.
    #[must_use]
    pub const fn payload(self) -> [u8; 2] {
        self.0.to_be_bytes()
    }

    /// The tag in manufacturer-specific data as advertised:
    /// the company's identifier, least significant byte first,
    /// then its data. Another company's, or another length, is none.
    #[must_use]
    pub fn from_manufacturer_data(data: &[u8]) -> Option<Self> {
        let [low, high, payload @ ..] = data else {
            return None;
        };
        if u16::from_le_bytes([*low, *high]) != Self::COMPANY {
            return None;
        }
        let bits: [u8; 2] = payload.try_into().ok()?;
        Some(Self(u16::from_be_bytes(bits)))
    }
}

impl fmt::Display for ReaderTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04X}", self.0)
    }
}

fixed_bytes! {
    /// What a reader asks a phone to answer,
    /// new and random each time.
    Challenge, 16
}

fixed_bytes! {
    /// Tells a reader which credential it is being shown.
    CredentialId, 8
}

/// How much of the keyed hash a response carries.
const MAC_LEN: usize = 16;

fixed_bytes! {
    /// The credential's identifier, then the truncated hash.
    Response, CredentialId::LEN + MAC_LEN
}

/// The words that a credential is derived from.
#[derive(Clone, PartialEq, Eq)]
pub struct Passphrase(String);

impl Passphrase {
    #[must_use]
    pub fn new(words: impl Into<String>) -> Self {
        Self(words.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The one both sides use unless told otherwise.
impl Default for Passphrase {
    fn default() -> Self {
        Self::new("skeleton-lab")
    }
}

impl fmt::Debug for Passphrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Out of logs, for the same reason as the key.
        f.write_str("Passphrase(…)")
    }
}

/// What proves a credential, and is itself never sent.
#[derive(Clone, PartialEq, Eq)]
struct Key([u8; 32]);

/// An identifier for the reader to look up, and the key behind it.
#[derive(Clone, PartialEq, Eq)]
pub struct Credential {
    pub id: CredentialId,
    key: Key,
}

impl fmt::Debug for Credential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The key stays out of logs, even a lab's.
        write!(f, "Credential({})", self.id)
    }
}

/// The one from the default [`Passphrase`].
impl Default for Credential {
    fn default() -> Self {
        Self::from_passphrase(&Passphrase::default())
    }
}

impl Credential {
    /// The same words typed into the phone and the harness enrol the phone.
    #[must_use]
    pub fn from_passphrase(passphrase: &Passphrase) -> Self {
        let key: [u8; 32] = Sha256::digest(passphrase.as_str().as_bytes()).into();
        let digest = Sha256::new()
            .chain_update(b"id")
            .chain_update(key)
            .finalize();
        let mut id = [0; CredentialId::LEN];
        id.copy_from_slice(&digest[..CredentialId::LEN]);
        Self {
            id: CredentialId::new(id),
            key: Key(key),
        }
    }

    /// The same identifier with another key, for a reader to refuse.
    #[must_use]
    pub fn forged(&self) -> Self {
        let key: [u8; 32] = Sha256::new()
            .chain_update(b"forged")
            .chain_update(self.key.0)
            .finalize()
            .into();
        Self {
            id: self.id,
            key: Key(key),
        }
    }

    fn mac(&self, challenge: &Challenge) -> [u8; MAC_LEN] {
        let mut mac =
            Hmac::<Sha256>::new_from_slice(&self.key.0).expect("HMAC takes a key of any length");
        mac.update(challenge.as_bytes());
        mac.update(self.id.as_bytes());
        let full = mac.finalize().into_bytes();
        let mut out = [0; MAC_LEN];
        out.copy_from_slice(&full[..MAC_LEN]);
        out
    }

    #[must_use]
    pub fn respond(&self, challenge: &Challenge) -> Response {
        let mut out = [0; Response::LEN];
        out[..CredentialId::LEN].copy_from_slice(self.id.as_bytes());
        out[CredentialId::LEN..].copy_from_slice(&self.mac(challenge));
        Response::new(out)
    }

    /// `response` is whatever came back, which may not be one.
    #[must_use]
    pub fn judge(&self, challenge: &Challenge, response: &[u8]) -> Verdict {
        let Ok(response) = Response::try_from(response) else {
            return Verdict::Malformed;
        };
        let (id, mac) = response.as_bytes().split_at(CredentialId::LEN);
        if id != self.id.as_bytes() {
            return Verdict::UnknownCredential;
        }
        // Compared in full, so that the time it takes gives nothing away.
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
    Granted,
    /// The identifier is not enrolled.
    UnknownCredential,
    /// The identifier is, but the keyed hash is wrong.
    BadProof,
    /// The response is not the right shape.
    Malformed,
}

impl Verdict {
    #[must_use]
    pub fn granted(self) -> bool {
        self == Self::Granted
    }

    #[must_use]
    pub fn to_byte(self) -> u8 {
        match self {
            Self::Granted => 0x01,
            Self::UnknownCredential => 0x02,
            Self::BadProof => 0x03,
            Self::Malformed => 0x04,
        }
    }

    /// A byte that is none of them is a refusal.
    #[must_use]
    pub fn from_byte(byte: u8) -> Self {
        match byte {
            0x01 => Self::Granted,
            0x02 => Self::UnknownCredential,
            0x03 => Self::BadProof,
            _ => Self::Malformed,
        }
    }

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

/// In lowercase.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    use fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHALLENGE: Challenge = Challenge::new([7; Challenge::LEN]);

    #[test]
    fn a_tag_is_read_back_from_what_it_advertises() {
        let tag = ReaderTag::from_bits(0x1A2B);
        assert_eq!(tag.to_string(), "1A2B");
        let [high, low] = tag.payload();
        assert_eq!([high, low], [0x1A, 0x2B]);
        let advertised = [0xFF, 0xFF, high, low];
        assert_eq!(ReaderTag::from_manufacturer_data(&advertised), Some(tag));
        for other in [
            &[0x4C, 0x00, 0x1A, 0x2B][..],
            &[0xFF, 0xFF, 0x1A],
            &[0xFF, 0xFF, 0x1A, 0x2B, 0x3C],
            &[0xFF],
            &[],
        ] {
            assert_eq!(ReaderTag::from_manufacturer_data(other), None, "{other:?}");
        }
    }

    #[test]
    fn a_tag_folds_the_whole_identifier() {
        assert_eq!(
            ReaderTag::folded(&[0x12, 0x34, 0x56, 0x78, 0x9A]),
            ReaderTag::from_bits(0x1234 ^ 0x5678 ^ 0x9A00)
        );
        assert_ne!(
            ReaderTag::folded(&[1, 2, 3, 4, 5, 6]),
            ReaderTag::folded(&[1, 2, 3, 4, 5, 7])
        );
    }

    fn from_words(words: &str) -> Credential {
        Credential::from_passphrase(&Passphrase::new(words))
    }

    #[test]
    fn the_same_passphrase_enrols_the_phone() {
        let response = from_words("open sesame").respond(&CHALLENGE);
        let reader = from_words("open sesame");
        assert_eq!(
            reader.judge(&CHALLENGE, response.as_bytes()),
            Verdict::Granted
        );
    }

    #[test]
    fn a_forged_key_is_refused_as_a_bad_proof() {
        let reader = Credential::default();
        let response = reader.forged().respond(&CHALLENGE);
        assert_eq!(
            reader.judge(&CHALLENGE, response.as_bytes()),
            Verdict::BadProof
        );
    }

    #[test]
    fn another_passphrase_is_an_unknown_credential() {
        let response = from_words("someone else").respond(&CHALLENGE);
        assert_eq!(
            Credential::default().judge(&CHALLENGE, response.as_bytes()),
            Verdict::UnknownCredential
        );
    }

    #[test]
    fn a_response_does_not_answer_another_challenge() {
        let credential = Credential::default();
        let response = credential.respond(&CHALLENGE);
        let replayed_against = Challenge::new([8; Challenge::LEN]);
        assert_eq!(
            credential.judge(&replayed_against, response.as_bytes()),
            Verdict::BadProof
        );
    }

    #[test]
    fn wrong_lengths_are_malformed() {
        assert_eq!(
            Challenge::try_from(&[0; 3][..]),
            Err(WrongLength { wanted: 16, got: 3 })
        );
        assert_eq!(
            Credential::default().judge(&CHALLENGE, &[0; 5]),
            Verdict::Malformed
        );
    }

    /// A phone and a reader built from different versions
    /// still have to agree. OpenSSL computed this one.
    #[test]
    fn the_default_credential_stays_the_same() {
        assert_eq!(
            Credential::default().respond(&CHALLENGE).to_string(),
            "796ff6fa8b3aed7a920bcd4c9bf91a811dc4bb78888ab74a"
        );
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
    fn secrets_stay_out_of_debug_output() {
        let credential = Credential::default();
        assert_eq!(
            format!("{credential:?}"),
            format!("Credential({})", credential.id)
        );
        assert_eq!(format!("{:?}", Passphrase::default()), "Passphrase(…)");
    }
}
