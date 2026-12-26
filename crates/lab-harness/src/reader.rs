//! The reader's side of the lab protocol, as a state machine.
//!
//! It decides; the bridge has the radios. What the operator asks for and what the bridge reports
//! come in, instructions for the bridge go out. It does no I/O, and the challenges it sends come
//! from a source it is handed, so that tests can know them.

use std::collections::{BTreeMap, VecDeque};

use lab_protocol::{
    CHALLENGE_LEN, Credential, DEFAULT_PASSPHRASE, Verdict, apdu,
    bridge::{FromBridge, ToBridge, VERSION},
    hex,
};

/// How many lines the log keeps.
pub const LOG_LINES: usize = 200;

/// Where a challenge comes from.
pub type Challenges<'a> = &'a mut dyn FnMut() -> [u8; CHALLENGE_LEN];

/// What the operator can ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Ask the bridge which framing it speaks.
    Hello,
    /// Start or stop advertising over Bluetooth.
    ToggleAdvertising,
    /// Challenge the connected phone now, as if someone touched the reader.
    Challenge,
    /// Drop the connected phone.
    Drop,
    /// Start or stop looking for an NFC card.
    TogglePolling,
    /// Whether to challenge a phone as soon as it is ready, without waiting for a touch.
    ToggleAutomatic,
    /// Enrol the credential derived from this passphrase instead.
    Enrol(String),
}

/// Which phone, for a bridge that holds several connections at once. One that holds a single
/// connection calls its phone 0.
pub type Phone = u16;

/// An instruction for the bridge, and the phone it concerns when it concerns one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tell {
    pub phone: Phone,
    pub instruction: ToBridge,
}

/// A report from the bridge, and the phone it is about when it is about one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    pub phone: Phone,
    pub report: FromBridge,
}

/// One connected phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhoneLink {
    /// [`Bluetooth::Connected`], [`Bluetooth::Ready`] or [`Bluetooth::Challenged`].
    pub state: Bluetooth,
    /// The last verdict this phone was given.
    pub last: Option<Verdict>,
    challenge: Option<[u8; CHALLENGE_LEN]>,
}

/// Where the reader stands over Bluetooth: with one phone, or, taking the furthest along, with
/// all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Bluetooth {
    Idle,
    Advertising,
    /// A phone is connected but has not asked for challenges yet.
    Connected,
    /// A phone is waiting for a challenge.
    Ready,
    /// A challenge is out and unanswered.
    Challenged,
}

/// Where the reader stands with a card over NFC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nfc {
    Idle,
    Polling,
    Selecting,
    Challenged,
    /// The verdict is on its way to the card.
    Telling,
    /// The exchange is over; the card is still in the field.
    Done,
}

/// The reader's state.
#[derive(Debug)]
pub struct Reader {
    credential: Credential,
    pub automatic: bool,
    pub advertising: bool,
    /// Every phone connected over Bluetooth.
    pub phones: BTreeMap<Phone, PhoneLink>,
    pub nfc: Nfc,
    /// The framing version the bridge reported, once it has.
    pub bridge: Option<u8>,
    /// The card in the field, by its anticollision identifier.
    pub card: Option<String>,
    pub granted: u32,
    pub refused: u32,
    /// The last verdict given over each radio.
    pub last_bluetooth: Option<Verdict>,
    pub last_nfc: Option<Verdict>,
    challenge: Option<[u8; CHALLENGE_LEN]>,
    log: VecDeque<String>,
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            credential: Credential::from_passphrase(DEFAULT_PASSPHRASE),
            automatic: true,
            advertising: false,
            phones: BTreeMap::new(),
            nfc: Nfc::Idle,
            bridge: None,
            card: None,
            granted: 0,
            refused: 0,
            last_bluetooth: None,
            last_nfc: None,
            challenge: None,
            log: VecDeque::new(),
        }
    }
}

impl Reader {
    /// The enrolled credential's identifier, in hexadecimal.
    #[must_use]
    pub fn enrolled(&self) -> String {
        hex(&self.credential.id)
    }

    /// What happened, oldest first.
    pub fn log(&self) -> impl DoubleEndedIterator<Item = &str> + ExactSizeIterator {
        self.log.iter().map(String::as_str)
    }

    /// Adds a line to the log; the program around the reader has things to say too.
    pub fn say(&mut self, line: impl Into<String>) {
        if self.log.len() == LOG_LINES {
            self.log.pop_front();
        }
        self.log.push_back(line.into());
    }

    fn count(&mut self, verdict: Verdict) {
        if verdict.granted() {
            self.granted += 1;
        } else {
            self.refused += 1;
        }
    }

    /// Where the reader stands over Bluetooth as a whole.
    #[must_use]
    pub fn bluetooth(&self) -> Bluetooth {
        let furthest = self.phones.values().map(|phone| phone.state).max();
        furthest.unwrap_or(if self.advertising {
            Bluetooth::Advertising
        } else {
            Bluetooth::Idle
        })
    }

    fn challenge_phone(&mut self, phone: Phone, challenges: Challenges, why: &str) -> Vec<Tell> {
        let challenge = challenges();
        let link = self.phones.entry(phone).or_insert(PhoneLink {
            state: Bluetooth::Ready,
            last: None,
            challenge: None,
        });
        link.challenge = Some(challenge);
        link.state = Bluetooth::Challenged;
        self.say(format!(
            "bluetooth: phone {phone}: challenge {} ({why})",
            hex(&challenge)
        ));
        vec![Tell {
            phone,
            instruction: ToBridge::BleChallenge(challenge),
        }]
    }

    /// Challenges every phone whose state is one of `states`.
    fn challenge_those(
        &mut self,
        states: &[Bluetooth],
        challenges: Challenges,
        why: &str,
    ) -> Vec<Tell> {
        let waiting: Vec<Phone> = self
            .phones
            .iter()
            .filter(|(_, link)| states.contains(&link.state))
            .map(|(phone, _)| *phone)
            .collect();
        waiting
            .into_iter()
            .flat_map(|phone| self.challenge_phone(phone, challenges, why))
            .collect()
    }

    /// Applies what the operator asked for, for a bridge that holds one phone. The tests speak
    /// of one phone; the program always says which.
    #[cfg(test)]
    pub fn ask(&mut self, ask: Ask, challenges: Challenges) -> Vec<ToBridge> {
        let told = self.asked(ask, challenges);
        told.into_iter().map(|tell| tell.instruction).collect()
    }

    /// Applies what the bridge reported, for a bridge that holds one phone.
    #[cfg(test)]
    pub fn report(&mut self, report: FromBridge, challenges: Challenges) -> Vec<ToBridge> {
        let told = self.heard(Heard { phone: 0, report }, challenges);
        told.into_iter().map(|tell| tell.instruction).collect()
    }

    /// Applies what the operator asked for.
    pub fn asked(&mut self, ask: Ask, challenges: Challenges) -> Vec<Tell> {
        let all = |instruction| {
            vec![Tell {
                phone: 0,
                instruction,
            }]
        };
        match ask {
            Ask::Hello => all(ToBridge::Hello),
            Ask::ToggleAdvertising => {
                self.advertising = !self.advertising;
                self.say(if self.advertising {
                    "bluetooth: advertising"
                } else {
                    "bluetooth: stopped"
                });
                all(ToBridge::BleAdvertise(self.advertising))
            }
            Ask::Challenge => {
                let told = self.challenge_those(
                    &[Bluetooth::Ready, Bluetooth::Challenged],
                    challenges,
                    "asked",
                );
                if told.is_empty() {
                    self.say("bluetooth: no phone is waiting for a challenge");
                }
                told
            }
            Ask::Drop => {
                if self.phones.is_empty() {
                    return all(ToBridge::BleDisconnect);
                }
                self.phones
                    .keys()
                    .map(|phone| Tell {
                        phone: *phone,
                        instruction: ToBridge::BleDisconnect,
                    })
                    .collect()
            }
            Ask::TogglePolling => {
                let on = self.nfc == Nfc::Idle;
                self.nfc = if on { Nfc::Polling } else { Nfc::Idle };
                self.card = None;
                self.say(if on { "nfc: polling" } else { "nfc: stopped" });
                all(ToBridge::NfcPoll(on))
            }
            Ask::ToggleAutomatic => {
                self.automatic = !self.automatic;
                self.say(if self.automatic {
                    "challenging as soon as a phone is ready"
                } else {
                    "challenging only on a touch or on request"
                });
                Vec::new()
            }
            Ask::Enrol(passphrase) => {
                self.credential = Credential::from_passphrase(&passphrase);
                self.say(format!("enrolled credential {}", self.enrolled()));
                Vec::new()
            }
        }
    }

    /// Applies what the bridge reported.
    #[allow(clippy::too_many_lines)]
    pub fn heard(&mut self, heard: Heard, challenges: Challenges) -> Vec<Tell> {
        let Heard { phone, report } = heard;
        let nfc = |instructions: Vec<ToBridge>| -> Vec<Tell> {
            instructions
                .into_iter()
                .map(|instruction| Tell {
                    phone: 0,
                    instruction,
                })
                .collect()
        };
        match report {
            FromBridge::Hello(version) => {
                self.bridge = Some(version);
                if version == VERSION {
                    self.say(format!("bridge: speaks framing {version}"));
                } else {
                    self.say(format!(
                        "bridge: speaks framing {version}, this program speaks {VERSION}"
                    ));
                }
                Vec::new()
            }
            FromBridge::BleConnected => {
                self.phones.insert(
                    phone,
                    PhoneLink {
                        state: Bluetooth::Connected,
                        last: None,
                        challenge: None,
                    },
                );
                self.say(format!("bluetooth: phone {phone} connected"));
                Vec::new()
            }
            FromBridge::BleSubscribed => {
                if self.automatic {
                    self.challenge_phone(phone, challenges, "phone ready")
                } else {
                    let link = self.phones.entry(phone).or_insert(PhoneLink {
                        state: Bluetooth::Ready,
                        last: None,
                        challenge: None,
                    });
                    link.state = Bluetooth::Ready;
                    self.say(format!(
                        "bluetooth: phone {phone} ready; waiting for a touch"
                    ));
                    Vec::new()
                }
            }
            FromBridge::Touched => {
                let told = self.challenge_those(&[Bluetooth::Ready], challenges, "touched");
                if told.is_empty() {
                    self.say("touched, with no phone waiting");
                }
                told
            }
            FromBridge::BleResponse(response) => {
                let challenge = self
                    .phones
                    .get_mut(&phone)
                    .and_then(|link| link.challenge.take());
                let Some(challenge) = challenge else {
                    self.say(format!(
                        "bluetooth: phone {phone}: a response to no challenge, ignored"
                    ));
                    return Vec::new();
                };
                let verdict = self.credential.judge(&challenge, &response);
                if let Some(link) = self.phones.get_mut(&phone) {
                    link.state = Bluetooth::Ready;
                    link.last = Some(verdict);
                }
                self.last_bluetooth = Some(verdict);
                self.count(verdict);
                self.say(format!("bluetooth: phone {phone}: {}", verdict.describe()));
                vec![Tell {
                    phone,
                    instruction: ToBridge::BleVerdict(verdict.to_byte()),
                }]
            }
            FromBridge::BleDisconnected => {
                // The bridge goes on advertising for the next one on its own.
                self.phones.remove(&phone);
                self.say(format!("bluetooth: phone {phone} left"));
                Vec::new()
            }
            FromBridge::NfcCardFound(identifier) => {
                self.card = Some(hex(&identifier));
                self.nfc = Nfc::Selecting;
                self.say(format!("nfc: card {} in the field", hex(&identifier)));
                nfc(vec![ToBridge::NfcExchange(apdu::select())])
            }
            FromBridge::NfcAnswer(answer) => nfc(self.card_answered(&answer, challenges)),
            FromBridge::NfcCardLost => {
                self.card = None;
                self.challenge = None;
                if self.nfc != Nfc::Idle {
                    self.nfc = Nfc::Polling;
                }
                self.say("nfc: the card left");
                Vec::new()
            }
            FromBridge::Failed(code) => {
                self.say(format!("bridge: failed with code {code}"));
                Vec::new()
            }
        }
    }

    fn card_answered(&mut self, answer: &[u8], challenges: Challenges) -> Vec<ToBridge> {
        let accepted = apdu::accepted(answer);
        match (self.nfc, accepted) {
            (Nfc::Selecting, Some(_)) => {
                let challenge = challenges();
                self.challenge = Some(challenge);
                self.nfc = Nfc::Challenged;
                self.say(format!("nfc: selected; challenge {}", hex(&challenge)));
                vec![ToBridge::NfcExchange(apdu::challenge(&challenge))]
            }
            (Nfc::Selecting, None) => {
                self.nfc = Nfc::Done;
                self.say(format!(
                    "nfc: the card does not have the lab's application ({})",
                    hex(answer)
                ));
                Vec::new()
            }
            (Nfc::Challenged, _) => {
                let challenge = self.challenge.take().unwrap_or_default();
                let verdict = match accepted {
                    Some(response) => self.credential.judge(&challenge, response),
                    None => Verdict::Malformed,
                };
                self.nfc = Nfc::Telling;
                self.last_nfc = Some(verdict);
                self.count(verdict);
                self.say(format!("nfc: {}", verdict.describe()));
                vec![ToBridge::NfcExchange(apdu::verdict(verdict))]
            }
            (Nfc::Telling, _) => {
                self.nfc = Nfc::Done;
                Vec::new()
            }
            _ => {
                self.say("nfc: an answer to no command, ignored");
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTHING: [ToBridge; 0] = [];

    fn fixed() -> [u8; CHALLENGE_LEN] {
        [6; CHALLENGE_LEN]
    }

    fn phone() -> Credential {
        Credential::from_passphrase(DEFAULT_PASSPHRASE)
    }

    #[test]
    fn a_ready_phone_is_challenged_and_granted() {
        let mut reader = Reader::default();
        let mut challenges = fixed;
        assert_eq!(
            reader.ask(Ask::ToggleAdvertising, &mut challenges),
            [ToBridge::BleAdvertise(true)]
        );
        assert_eq!(
            reader.report(FromBridge::BleConnected, &mut challenges),
            NOTHING
        );
        assert_eq!(
            reader.report(FromBridge::BleSubscribed, &mut challenges),
            [ToBridge::BleChallenge(fixed())]
        );
        let response = phone().respond(&fixed()).unwrap().to_vec();
        assert_eq!(
            reader.report(FromBridge::BleResponse(response), &mut challenges),
            [ToBridge::BleVerdict(Verdict::Granted.to_byte())]
        );
        assert_eq!(reader.granted, 1);
        assert_eq!(reader.bluetooth(), Bluetooth::Ready);
    }

    #[test]
    fn without_automatic_a_touch_challenges() {
        let mut reader = Reader::default();
        let mut challenges = fixed;
        reader.ask(Ask::ToggleAutomatic, &mut challenges);
        assert_eq!(reader.report(FromBridge::Touched, &mut challenges), NOTHING);
        assert_eq!(
            reader.report(FromBridge::BleSubscribed, &mut challenges),
            NOTHING
        );
        assert_eq!(
            reader.report(FromBridge::Touched, &mut challenges),
            [ToBridge::BleChallenge(fixed())]
        );
    }

    #[test]
    fn a_forged_key_and_a_stranger_are_refused() {
        let mut reader = Reader::default();
        let mut challenges = fixed;
        for (credential, verdict) in [
            (phone().forged(), Verdict::BadProof),
            (
                Credential::from_passphrase("stranger"),
                Verdict::UnknownCredential,
            ),
        ] {
            reader.report(FromBridge::BleSubscribed, &mut challenges);
            let response = credential.respond(&fixed()).unwrap().to_vec();
            assert_eq!(
                reader.report(FromBridge::BleResponse(response), &mut challenges),
                [ToBridge::BleVerdict(verdict.to_byte())]
            );
        }
        assert_eq!(reader.refused, 2);
    }

    #[test]
    fn a_response_to_nothing_is_ignored() {
        let mut reader = Reader::default();
        let mut challenges = fixed;
        let response = phone().respond(&fixed()).unwrap().to_vec();
        assert_eq!(
            reader.report(FromBridge::BleResponse(response), &mut challenges),
            NOTHING
        );
        assert_eq!(reader.granted + reader.refused, 0);
    }

    #[test]
    fn enrolling_another_passphrase_changes_who_is_known() {
        let mut reader = Reader::default();
        let mut challenges = fixed;
        reader.ask(Ask::Enrol("another".to_owned()), &mut challenges);
        reader.report(FromBridge::BleSubscribed, &mut challenges);
        let response = phone().respond(&fixed()).unwrap().to_vec();
        reader.report(FromBridge::BleResponse(response), &mut challenges);
        assert_eq!(reader.last_bluetooth, Some(Verdict::UnknownCredential));
    }

    #[test]
    fn a_card_is_selected_challenged_and_told() {
        let mut reader = Reader::default();
        let mut challenges = fixed;
        let card = phone();
        assert_eq!(
            reader.ask(Ask::TogglePolling, &mut challenges),
            [ToBridge::NfcPoll(true)]
        );

        let mut outgoing =
            reader.report(FromBridge::NfcCardFound(vec![1, 2, 3, 4]), &mut challenges);
        let mut exchanged = 0;
        while let [ToBridge::NfcExchange(command)] = outgoing.as_slice() {
            let (answer, _) = apdu::answer(&card, command);
            outgoing = reader.report(FromBridge::NfcAnswer(answer), &mut challenges);
            exchanged += 1;
        }
        assert_eq!(exchanged, 3);
        assert_eq!(reader.nfc, Nfc::Done);
        assert_eq!(reader.last_nfc, Some(Verdict::Granted));

        reader.report(FromBridge::NfcCardLost, &mut challenges);
        assert_eq!(reader.nfc, Nfc::Polling);
        assert_eq!(reader.card, None);
    }

    #[test]
    fn a_card_without_the_application_ends_the_exchange() {
        let mut reader = Reader::default();
        let mut challenges = fixed;
        reader.ask(Ask::TogglePolling, &mut challenges);
        reader.report(FromBridge::NfcCardFound(vec![1]), &mut challenges);
        let outgoing = reader.report(
            FromBridge::NfcAnswer(apdu::NOT_FOUND.to_vec()),
            &mut challenges,
        );
        assert_eq!(outgoing, NOTHING);
        assert_eq!(reader.nfc, Nfc::Done);
        assert_eq!(reader.granted + reader.refused, 0);
    }

    #[test]
    fn the_log_is_bounded() {
        let mut reader = Reader::default();
        for index in 0..(LOG_LINES + 10) {
            reader.say(format!("line {index}"));
        }
        assert_eq!(reader.log().len(), LOG_LINES);
        assert_eq!(reader.log().next(), Some("line 10"));
    }
}
