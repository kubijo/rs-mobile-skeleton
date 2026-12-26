//! The reader's side of the lab protocol, as a state machine.
//!
//! It decides; the bridge has the radios. What the operator asks for and what the bridge reports
//! come in, instructions for the bridge go out. It does no I/O, and the challenges it sends come
//! from a source it is handed, so that tests can know them.
//!
//! Ranging is the same from here: the reader agrees a session with a phone through the bridge,
//! and leaves [`RangeOrder`]s for whoever holds the ultra-wideband radio to collect.

use std::collections::{BTreeMap, VecDeque};

use lab_protocol::{
    CHALLENGE_LEN, Credential, DEFAULT_PASSPHRASE, Verdict, apdu,
    bridge::{FromBridge, ToBridge, VERSION},
    hex,
    ranging::{
        ADDRESS_LEN, CHANNEL, FromPhone, FromReader, KEY_LEN, PREAMBLE, Phone as RangingPhone,
        Refusal, Session,
    },
};

use crate::ranger::{RangeOrder, RangeReport};

/// How many lines the log keeps.
pub const LOG_LINES: usize = 200;
/// The distance, in centimetres, within which a phone counts as at the door.
pub const APPROACH_CM: u16 = 100;
/// How far a phone has to step back before coming close counts again.
pub const REARM_CM: u16 = 150;
/// The reader's own ultra-wideband address. Any two bytes would do.
pub const READER_ADDRESS: [u8; ADDRESS_LEN] = [0x4C, 0x42];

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
    /// Whether to challenge a phone when it comes within [`APPROACH_CM`], as measured by the
    /// reader's own radio.
    ToggleApproach,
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

/// The reader's state. Its switches are switches, hence the booleans.
#[allow(clippy::struct_excessive_bools)]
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
    /// Whether there is an ultra-wideband radio to give orders to.
    pub ranger: bool,
    /// The phone the radio is ranging with.
    pub ranging: Option<Phone>,
    /// The last distance to it, in centimetres.
    pub distance: Option<u16>,
    /// Whether coming within [`APPROACH_CM`] gets a phone challenged.
    pub approach: bool,
    /// Whether the phone has been far enough away since it was last challenged for coming close.
    armed: bool,
    orders: Vec<RangeOrder>,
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
            ranger: false,
            ranging: None,
            distance: None,
            approach: false,
            armed: true,
            orders: Vec::new(),
            challenge: None,
            log: VecDeque::new(),
        }
    }
}

impl Reader {
    /// A reader that has an ultra-wideband radio to give orders to, or has none.
    #[must_use]
    pub fn new(ranger: bool) -> Self {
        Self {
            ranger,
            ..Self::default()
        }
    }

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

    /// The orders for the ultra-wideband radio that have piled up since the last call.
    pub fn orders(&mut self) -> Vec<RangeOrder> {
        std::mem::take(&mut self.orders)
    }

    fn stop_ranging(&mut self, why: &str) {
        if self.ranging.take().is_some() {
            self.distance = None;
            self.armed = true;
            self.orders.push(RangeOrder::Stop);
            self.say(format!("ranging: stopped ({why})"));
        }
    }

    /// Answers a phone's ranging message.
    fn ranging_heard(&mut self, phone: Phone, bytes: &[u8], challenges: Challenges) -> Vec<Tell> {
        let refuse = |refusal| {
            vec![Tell {
                phone,
                instruction: ToBridge::BleRanging(FromReader::Refused(refusal).encode()),
            }]
        };
        match FromPhone::decode(bytes) {
            Ok(FromPhone::Hello(RangingPhone::Fira { address })) => {
                if !self.ranger {
                    self.say(format!("ranging: phone {phone} asked, with no radio here"));
                    return refuse(Refusal::Failed);
                }
                if self.ranging.is_some_and(|other| other != phone) {
                    self.say(format!("ranging: phone {phone} asked; the radio is busy"));
                    return refuse(Refusal::Busy);
                }
                // The same source as the challenges: enough randomness for an identifier and
                // a key, and tests can know both.
                let random = challenges();
                let mut id = [0; 4];
                id.copy_from_slice(&random[..4]);
                let mut key = [0; KEY_LEN];
                key.copy_from_slice(&random[4..4 + KEY_LEN]);
                let session = Session {
                    // Zero means "no session" to more than one radio.
                    id: (u32::from_le_bytes(id) & 0x7FFF_FFFF).max(1),
                    channel: CHANNEL,
                    preamble: PREAMBLE,
                    reader: READER_ADDRESS,
                    key,
                };
                self.ranging = Some(phone);
                self.distance = None;
                self.armed = true;
                self.orders.push(RangeOrder::Start {
                    session: session.clone(),
                    peer: address,
                });
                self.say(format!(
                    "ranging: phone {phone} at {}, session {:08x}",
                    hex(&address),
                    session.id
                ));
                vec![Tell {
                    phone,
                    instruction: ToBridge::BleRanging(FromReader::Offer(session).encode()),
                }]
            }
            Ok(FromPhone::Hello(RangingPhone::Apple)) => {
                self.say(format!(
                    "ranging: phone {phone} is an iPhone; that takes Apple's firmware on the radio"
                ));
                refuse(Refusal::WrongKind)
            }
            Ok(FromPhone::Shareable(_)) => {
                self.say(format!(
                    "ranging: phone {phone} sent data for firmware this radio does not run"
                ));
                Vec::new()
            }
            Ok(FromPhone::Stop) => {
                if self.ranging == Some(phone) {
                    self.stop_ranging("the phone stopped");
                }
                Vec::new()
            }
            Err(_) => {
                self.say(format!(
                    "ranging: phone {phone}: a message of {} bytes, ignored",
                    bytes.len()
                ));
                Vec::new()
            }
        }
    }

    /// Applies what the ultra-wideband radio reported.
    pub fn ranged(&mut self, report: RangeReport, challenges: Challenges) -> Vec<Tell> {
        let Some(phone) = self.ranging else {
            return Vec::new();
        };
        match report {
            RangeReport::Distance(centimetres) => {
                if self.distance.is_none() {
                    self.say(format!("ranging: phone {phone} at {centimetres} cm"));
                }
                self.distance = Some(centimetres);
                if centimetres >= REARM_CM {
                    self.armed = true;
                }
                let ready = self
                    .phones
                    .get(&phone)
                    .is_some_and(|link| link.state == Bluetooth::Ready);
                if self.approach && self.armed && ready && centimetres <= APPROACH_CM {
                    self.armed = false;
                    return self.challenge_phone(
                        phone,
                        challenges,
                        &format!("within reach, {centimetres} cm"),
                    );
                }
                Vec::new()
            }
            RangeReport::Missed => Vec::new(),
            RangeReport::Failed(reason) => {
                self.ranging = None;
                self.distance = None;
                self.say(format!("ranging: {reason}"));
                vec![Tell {
                    phone,
                    instruction: ToBridge::BleRanging(
                        FromReader::Refused(Refusal::Failed).encode(),
                    ),
                }]
            }
        }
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
            Ask::ToggleApproach => {
                self.approach = !self.approach;
                self.say(if !self.approach {
                    "coming close no longer gets a phone challenged".to_owned()
                } else if self.ranger {
                    format!("challenging a phone that comes within {APPROACH_CM} cm")
                } else {
                    format!(
                        "challenging a phone that comes within {APPROACH_CM} cm, once there is a radio to measure with"
                    )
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
                if self.ranging == Some(phone) {
                    self.stop_ranging("the phone left");
                }
                Vec::new()
            }
            FromBridge::BleRanging(bytes) => self.ranging_heard(phone, &bytes, challenges),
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
    const NOBODY_TOLD: [Tell; 0] = [];
    const NO_ORDERS: [RangeOrder; 0] = [];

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

    fn hello() -> FromBridge {
        FromBridge::BleRanging(
            FromPhone::Hello(RangingPhone::Fira {
                address: [0x12, 0x34],
            })
            .encode(),
        )
    }

    /// A reader with a radio and a phone that is ready and ranging.
    fn ranging() -> Reader {
        let mut reader = Reader {
            ranger: true,
            automatic: false,
            ..Reader::default()
        };
        let mut challenges = fixed;
        reader.report(FromBridge::BleConnected, &mut challenges);
        reader.report(FromBridge::BleSubscribed, &mut challenges);
        let offered = reader.report(hello(), &mut challenges);
        let session = Session {
            id: u32::from_le_bytes([6; 4]),
            channel: CHANNEL,
            preamble: PREAMBLE,
            reader: READER_ADDRESS,
            key: [6; KEY_LEN],
        };
        assert_eq!(
            offered,
            [ToBridge::BleRanging(
                FromReader::Offer(session.clone()).encode()
            )]
        );
        assert_eq!(
            reader.orders(),
            [RangeOrder::Start {
                session,
                peer: [0x12, 0x34],
            }]
        );
        reader
    }

    #[test]
    fn a_phone_that_asks_is_offered_a_session_and_the_radio_is_started() {
        let mut reader = ranging();
        assert_eq!(reader.ranging, Some(0));
        // Collected once, the orders are gone.
        assert_eq!(reader.orders(), NO_ORDERS);
    }

    #[test]
    fn coming_within_reach_challenges_once_until_the_phone_steps_back() {
        let mut reader = ranging();
        let mut challenges = fixed;
        reader.ask(Ask::ToggleApproach, &mut challenges);

        let far = reader.ranged(RangeReport::Distance(300), &mut challenges);
        assert_eq!(far, NOBODY_TOLD);
        let near = reader.ranged(RangeReport::Distance(90), &mut challenges);
        assert_eq!(
            near,
            [Tell {
                phone: 0,
                instruction: ToBridge::BleChallenge(fixed()),
            }]
        );
        let response = phone().respond(&fixed()).unwrap().to_vec();
        reader.report(FromBridge::BleResponse(response), &mut challenges);
        assert_eq!(reader.granted, 1);

        // Still at the door: no second challenge.
        assert_eq!(
            reader.ranged(RangeReport::Distance(60), &mut challenges),
            NOBODY_TOLD
        );
        // Away and back: another.
        reader.ranged(RangeReport::Distance(200), &mut challenges);
        assert_eq!(
            reader
                .ranged(RangeReport::Distance(80), &mut challenges)
                .len(),
            1
        );
        assert_eq!(reader.distance, Some(80));
    }

    #[test]
    fn without_approach_a_distance_is_only_shown() {
        let mut reader = ranging();
        let mut challenges = fixed;
        assert_eq!(
            reader.ranged(RangeReport::Distance(10), &mut challenges),
            NOBODY_TOLD
        );
        assert_eq!(reader.distance, Some(10));
    }

    #[test]
    fn a_second_phone_and_an_iphone_are_refused() {
        let mut reader = ranging();
        let mut challenges = fixed;
        let busy = reader.heard(
            Heard {
                phone: 1,
                report: hello(),
            },
            &mut challenges,
        );
        assert_eq!(
            busy,
            [Tell {
                phone: 1,
                instruction: ToBridge::BleRanging(FromReader::Refused(Refusal::Busy).encode()),
            }]
        );
        let apple = reader.report(
            FromBridge::BleRanging(FromPhone::Hello(RangingPhone::Apple).encode()),
            &mut challenges,
        );
        assert_eq!(
            apple,
            [ToBridge::BleRanging(
                FromReader::Refused(Refusal::WrongKind).encode()
            )]
        );
        assert_eq!(reader.orders(), NO_ORDERS);
    }

    #[test]
    fn a_phone_leaving_or_stopping_stops_the_radio() {
        for goodbye in [
            FromBridge::BleDisconnected,
            FromBridge::BleRanging(FromPhone::Stop.encode()),
        ] {
            let mut reader = ranging();
            let mut challenges = fixed;
            reader.ranged(RangeReport::Distance(50), &mut challenges);
            reader.report(goodbye, &mut challenges);
            assert_eq!(reader.orders(), [RangeOrder::Stop]);
            assert_eq!(reader.ranging, None);
            assert_eq!(reader.distance, None);
        }
    }

    #[test]
    fn a_radio_that_fails_is_reported_to_the_phone() {
        let mut reader = ranging();
        let mut challenges = fixed;
        let told = reader.ranged(RangeReport::Failed("no answer".to_owned()), &mut challenges);
        assert_eq!(
            told,
            [Tell {
                phone: 0,
                instruction: ToBridge::BleRanging(FromReader::Refused(Refusal::Failed).encode()),
            }]
        );
        assert_eq!(reader.ranging, None);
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
