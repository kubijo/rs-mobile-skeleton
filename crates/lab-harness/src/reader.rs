//! The reader's side of the lab protocol, as a state machine.
//!
//! What the operator asks for and what the bridge reports come in,
//! and instructions for the bridge go out.
//! It does no I/O, and is handed its source of [`Challenges`],
//! so that tests can know them.
//!
//! It is told the time the same way, through [`Reader::clock`].

use std::{
    collections::{BTreeMap, VecDeque},
    fmt,
    time::Duration,
};

use lab_protocol::{
    Challenge, Credential, CredentialId, Passphrase, SignalStrength, Verdict, apdu,
    bridge::{CardId, FramingVersion, FromBridge, ToBridge, VERSION},
    hex,
    ranging::Distance,
};

pub const LOG_LINES: usize = 200;
/// Within this a phone counts as at the door.
pub const APPROACH: Distance = Distance::from_centimetres(100);
/// How far a phone has to step back before coming close counts again.
pub const REARM: Distance = Distance::from_centimetres(150);

pub type Challenges<'a> = &'a mut dyn FnMut() -> Challenge;

/// How a line of the log reads: as news,
/// as a success, as a warning, or as a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Good,
    Odd,
    Bad,
}

/// A line of the log, and when it was said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Since the harness started,
    /// to within one of its ticks.
    pub at: Duration,
    pub tone: Tone,
    pub text: String,
}

impl Note {
    /// The time as the log shows it:
    /// seconds, to the hundredth.
    #[must_use]
    pub fn stamp(&self) -> String {
        format!("{:>8.2}", self.at.as_secs_f64())
    }
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.stamp(), self.text)
    }
}

fn tone(verdict: Verdict) -> Tone {
    if verdict.granted() {
        Tone::Good
    } else {
        Tone::Bad
    }
}

/// How long something took, as the log says it.
fn took(since: Option<Duration>, now: Duration, after: &str) -> String {
    since.map_or_else(String::new, |since| {
        format!(
            ", {:.2} s after {after}",
            now.saturating_sub(since).as_secs_f64()
        )
    })
}

/// What the operator can ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Hello,
    ToggleAdvertising,
    /// Challenge now, as if someone touched the reader.
    Challenge,
    /// Drop the connected phones.
    Drop,
    /// Start or stop looking for an NFC card.
    TogglePolling,
    /// Whether to challenge a phone as soon as it is ready.
    ToggleAutomatic,
    /// Whether to challenge a phone that comes within [`APPROACH`].
    ToggleApproach,
    /// Enrol the credential derived from this passphrase instead.
    Enrol(Passphrase),
}

/// The number a bridge knows a connected phone by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Phone(u16);

impl Phone {
    /// What a bridge that holds a single connection calls it.
    /// It also stands where no phone is meant.
    pub const FIRST: Self = Self(0);

    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

impl fmt::Display for Phone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// An instruction, and the phone it concerns if it concerns one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tell {
    pub phone: Phone,
    pub instruction: ToBridge,
}

/// A report, and the phone it is about if it is about one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    pub phone: Phone,
    pub report: FromBridge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhoneLink {
    /// [`Bluetooth::Connected`] or further.
    pub state: Bluetooth,
    pub last: Option<Verdict>,
    /// How strongly the reader last heard the phone, and the phone the reader.
    pub signal_at_reader: Option<SignalStrength>,
    pub signal_at_phone: Option<SignalStrength>,
    challenge: Option<Challenge>,
    /// When the phone connected,
    /// until its first verdict.
    connected_at: Option<Duration>,
    /// When the unanswered challenge went out.
    challenged_at: Option<Duration>,
}

impl PhoneLink {
    const fn new(state: Bluetooth) -> Self {
        Self {
            state,
            last: None,
            signal_at_reader: None,
            signal_at_phone: None,
            challenge: None,
            connected_at: None,
            challenged_at: None,
        }
    }
}

/// How far the reader is with one phone,
/// or with the one that is furthest along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Bluetooth {
    Idle,
    Advertising,
    /// The phone has not asked for challenges yet.
    Connected,
    /// The phone waits for a challenge.
    Ready,
    /// The challenge is unanswered.
    Challenged,
}

/// How far the reader is with a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nfc {
    Idle,
    Polling,
    Selecting,
    Challenged(Challenge),
    /// The verdict is on its way to the card.
    Telling,
    /// The card is still in the field.
    Done,
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Debug)]
pub struct Reader {
    credential: Credential,
    pub automatic: bool,
    pub advertising: bool,
    pub phones: BTreeMap<Phone, PhoneLink>,
    pub nfc: Nfc,
    /// What it has said it speaks.
    pub bridge: Option<FramingVersion>,
    /// The one in the field.
    pub card: Option<CardId>,
    pub granted: u32,
    pub refused: u32,
    pub last_bluetooth: Option<Verdict>,
    pub last_nfc: Option<Verdict>,
    /// Whether the bridge has an ultra-wideband radio.
    pub ranger: bool,
    /// The phone it is ranging with.
    pub ranging: Option<Phone>,
    /// To that phone.
    pub distance: Option<Distance>,
    /// See [`Ask::ToggleApproach`].
    pub approach: bool,
    /// Whether the phone has stepped back to [`REARM`]
    /// since coming close last got it challenged.
    armed: bool,
    /// Why the bridge cannot be reached.
    fault: Option<String>,
    /// The time, as last told.
    now: Duration,
    /// When the card in the field arrived,
    /// until its verdict.
    card_at: Option<Duration>,
    /// When the card's challenge went out.
    card_challenged_at: Option<Duration>,
    log: VecDeque<Note>,
    /// How many lines have been said in all,
    /// including those the log has let go.
    said: usize,
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            credential: Credential::default(),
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
            fault: None,
            now: Duration::ZERO,
            card_at: None,
            card_challenged_at: None,
            log: VecDeque::new(),
            said: 0,
        }
    }
}

impl Reader {
    #[must_use]
    pub fn new(ranger: bool) -> Self {
        Self {
            ranger,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn enrolled(&self) -> CredentialId {
        self.credential.id
    }

    /// Sets the time from here on, as the time since the harness started.
    /// Every line said is stamped with it, and rounds are timed by it.
    pub const fn clock(&mut self, since_start: Duration) {
        self.now = since_start;
    }

    /// The text of each line, oldest first.
    #[cfg(test)]
    pub fn log(&self) -> impl DoubleEndedIterator<Item = &str> + ExactSizeIterator {
        self.log.iter().map(|note| note.text.as_str())
    }

    /// Oldest first.
    pub fn notes(&self) -> impl DoubleEndedIterator<Item = &Note> + ExactSizeIterator {
        self.log.iter()
    }

    /// How many lines have been said in all,
    /// so that a writer can tell which are new.
    #[must_use]
    pub const fn said(&self) -> usize {
        self.said
    }

    /// Empties the log, oldest line first.
    pub fn take_log(&mut self) -> impl Iterator<Item = Note> + use<> {
        std::mem::take(&mut self.log).into_iter()
    }

    pub fn say(&mut self, line: impl Into<String>) {
        self.say_as(Tone::Plain, line);
    }

    pub fn say_as(&mut self, tone: Tone, line: impl Into<String>) {
        if self.log.len() == LOG_LINES {
            self.log.pop_front();
        }
        self.log.push_back(Note {
            at: self.now,
            tone,
            text: line.into(),
        });
        self.said += 1;
    }

    /// Says a fault only when it is new,
    /// as a bridge that is gone reports it many times a second.
    pub fn bridge_fault(&mut self, fault: Option<String>) {
        if let Some(reason) = &fault
            && self.fault != fault
        {
            self.say_as(Tone::Bad, format!("bridge: {reason}"));
        }
        self.fault = fault;
    }

    fn count(&mut self, verdict: Verdict) {
        if verdict.granted() {
            self.granted += 1;
        } else {
            self.refused += 1;
        }
    }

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
        let link = self
            .phones
            .entry(phone)
            .or_insert(PhoneLink::new(Bluetooth::Ready));
        link.challenge = Some(challenge);
        link.challenged_at = Some(self.now);
        link.state = Bluetooth::Challenged;
        self.say(format!(
            "bluetooth: phone {phone}: challenge {challenge} ({why})"
        ));
        vec![Tell {
            phone,
            instruction: ToBridge::BleChallenge(challenge),
        }]
    }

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

    fn ranging_over(&mut self, why: &str) {
        if let Some(phone) = self.ranging.take() {
            self.distance = None;
            self.armed = true;
            self.say(format!("ranging: phone {phone}: over ({why})"));
        }
    }

    fn ranged(&mut self, phone: Phone, distance: Distance, challenges: Challenges) -> Vec<Tell> {
        if self.ranging != Some(phone) {
            self.ranging = Some(phone);
            self.armed = true;
            self.say(format!("ranging: phone {phone} at {distance}"));
        }
        self.distance = Some(distance);
        if distance >= REARM {
            self.armed = true;
        }
        let ready = self
            .phones
            .get(&phone)
            .is_some_and(|link| link.state == Bluetooth::Ready);
        if self.approach && self.armed && ready && distance <= APPROACH {
            self.armed = false;
            return self.challenge_phone(phone, challenges, &format!("within reach, {distance}"));
        }
        Vec::new()
    }

    /// [`Self::asked`], for a bridge that holds one phone.
    #[cfg(test)]
    pub fn ask(&mut self, ask: Ask, challenges: Challenges) -> Vec<ToBridge> {
        let told = self.asked(ask, challenges);
        told.into_iter().map(|tell| tell.instruction).collect()
    }

    /// [`Self::heard`], for a bridge that holds one phone.
    #[cfg(test)]
    pub fn report(&mut self, report: FromBridge, challenges: Challenges) -> Vec<ToBridge> {
        let phone = Phone::FIRST;
        let told = self.heard(Heard { phone, report }, challenges);
        told.into_iter().map(|tell| tell.instruction).collect()
    }

    pub fn asked(&mut self, ask: Ask, challenges: Challenges) -> Vec<Tell> {
        let all = |instruction| {
            vec![Tell {
                phone: Phone::FIRST,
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
                    format!("challenging a phone that comes within {APPROACH}")
                } else {
                    format!(
                        "challenging a phone that comes within {APPROACH}, once the bridge can measure"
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

    #[allow(clippy::too_many_lines)]
    pub fn heard(&mut self, heard: Heard, challenges: Challenges) -> Vec<Tell> {
        let Heard { phone, report } = heard;
        let nfc = |instructions: Vec<ToBridge>| -> Vec<Tell> {
            instructions
                .into_iter()
                .map(|instruction| Tell {
                    phone: Phone::FIRST,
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
                    self.say_as(
                        Tone::Bad,
                        format!("bridge: speaks framing {version}, this program speaks {VERSION}"),
                    );
                }
                Vec::new()
            }
            FromBridge::BleConnected => {
                let mut link = PhoneLink::new(Bluetooth::Connected);
                link.connected_at = Some(self.now);
                self.phones.insert(phone, link);
                self.say(format!("bluetooth: phone {phone} connected"));
                Vec::new()
            }
            FromBridge::BleSubscribed => {
                if self.automatic {
                    self.challenge_phone(phone, challenges, "phone ready")
                } else {
                    let link = self
                        .phones
                        .entry(phone)
                        .or_insert(PhoneLink::new(Bluetooth::Ready));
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
                    self.say_as(Tone::Odd, "touched, with no phone waiting");
                }
                told
            }
            FromBridge::BleResponse(response) => {
                let taken = self.phones.get_mut(&phone).and_then(|link| {
                    let challenge = link.challenge.take()?;
                    Some((
                        challenge,
                        link.challenged_at.take(),
                        link.connected_at.take(),
                    ))
                });
                let Some((challenge, challenged_at, connected_at)) = taken else {
                    self.say_as(
                        Tone::Odd,
                        format!("bluetooth: phone {phone}: a response to no challenge, ignored"),
                    );
                    return Vec::new();
                };
                let verdict = self.credential.judge(&challenge, &response);
                if let Some(link) = self.phones.get_mut(&phone) {
                    link.state = Bluetooth::Ready;
                    link.last = Some(verdict);
                }
                self.last_bluetooth = Some(verdict);
                self.count(verdict);
                let timing = took(challenged_at, self.now, "the challenge")
                    + &took(connected_at, self.now, "connecting");
                self.say_as(
                    tone(verdict),
                    format!("bluetooth: phone {phone}: {}{timing}", verdict.describe()),
                );
                vec![Tell {
                    phone,
                    instruction: ToBridge::BleVerdict(verdict),
                }]
            }
            FromBridge::BleDisconnected => {
                // The bridge goes on advertising on its own.
                self.phones.remove(&phone);
                self.say(format!("bluetooth: phone {phone} left"));
                if self.ranging == Some(phone) {
                    self.ranging_over("the phone left");
                }
                Vec::new()
            }
            FromBridge::Ranged(distance) => self.ranged(phone, distance, challenges),
            FromBridge::RangingEnded => {
                if self.ranging == Some(phone) {
                    self.ranging_over("the radio stopped");
                }
                Vec::new()
            }
            FromBridge::SignalAtReader(strength) => {
                if let Some(link) = self.phones.get_mut(&phone) {
                    link.signal_at_reader = Some(strength);
                }
                Vec::new()
            }
            FromBridge::SignalAtPhone(strength) => {
                if let Some(link) = self.phones.get_mut(&phone) {
                    link.signal_at_phone = Some(strength);
                }
                Vec::new()
            }
            FromBridge::NfcCardFound(card) => {
                self.say(format!("nfc: card {card} in the field"));
                self.card = Some(card);
                self.card_at = Some(self.now);
                self.nfc = Nfc::Selecting;
                nfc(vec![ToBridge::NfcExchange(apdu::select())])
            }
            FromBridge::NfcAnswer(answer) => nfc(self.card_answered(&answer, challenges)),
            FromBridge::NfcCardLost => {
                self.card = None;
                if self.nfc != Nfc::Idle {
                    self.nfc = Nfc::Polling;
                }
                self.say("nfc: the card left");
                Vec::new()
            }
            FromBridge::Failed(code) => {
                self.say_as(Tone::Bad, format!("bridge: failed with code {code}"));
                Vec::new()
            }
        }
    }

    fn card_answered(&mut self, answer: &[u8], challenges: Challenges) -> Vec<ToBridge> {
        let accepted = apdu::accepted(answer);
        match (self.nfc, accepted) {
            (Nfc::Selecting, Some(_)) => {
                let challenge = challenges();
                self.nfc = Nfc::Challenged(challenge);
                self.card_challenged_at = Some(self.now);
                self.say(format!("nfc: selected; challenge {challenge}"));
                vec![ToBridge::NfcExchange(apdu::challenge(&challenge))]
            }
            (Nfc::Selecting, None) => {
                self.nfc = Nfc::Done;
                self.say_as(
                    Tone::Odd,
                    format!(
                        "nfc: the card does not have the lab's application ({})",
                        hex(answer)
                    ),
                );
                Vec::new()
            }
            (Nfc::Challenged(challenge), _) => {
                let verdict = match accepted {
                    Some(response) => self.credential.judge(&challenge, response),
                    None => Verdict::Malformed,
                };
                self.nfc = Nfc::Telling;
                self.last_nfc = Some(verdict);
                self.count(verdict);
                let timing = took(self.card_challenged_at.take(), self.now, "the challenge")
                    + &took(self.card_at.take(), self.now, "the card arrived");
                self.say_as(
                    tone(verdict),
                    format!("nfc: {}{timing}", verdict.describe()),
                );
                vec![ToBridge::NfcExchange(apdu::verdict(verdict))]
            }
            (Nfc::Telling, _) => {
                self.nfc = Nfc::Done;
                Vec::new()
            }
            _ => {
                self.say_as(Tone::Odd, "nfc: an answer to no command, ignored");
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

    fn fixed() -> Challenge {
        Challenge::new([6; Challenge::LEN])
    }

    fn phone() -> Credential {
        Credential::default()
    }

    fn ranged(centimetres: u16) -> FromBridge {
        FromBridge::Ranged(Distance::from_centimetres(centimetres))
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
        let response = phone().respond(&fixed()).as_bytes().to_vec();
        assert_eq!(
            reader.report(FromBridge::BleResponse(response), &mut challenges),
            [ToBridge::BleVerdict(Verdict::Granted)]
        );
        assert_eq!(reader.granted, 1);
        assert_eq!(reader.bluetooth(), Bluetooth::Ready);
    }

    #[test]
    fn a_verdict_says_how_long_the_round_took_and_is_stamped() {
        let mut reader = Reader::default();
        let mut challenges = fixed;
        let at = |millis| Duration::from_millis(millis);
        reader.report(FromBridge::BleConnected, &mut challenges);
        reader.clock(at(900));
        reader.report(FromBridge::BleSubscribed, &mut challenges);
        reader.clock(at(1250));
        let response = phone().respond(&fixed()).as_bytes().to_vec();
        reader.report(FromBridge::BleResponse(response), &mut challenges);

        let verdict = reader.notes().last().unwrap();
        assert_eq!(
            verdict.text,
            "bluetooth: phone 0: granted, 0.35 s after the challenge, 1.25 s after connecting"
        );
        assert_eq!(verdict.tone, Tone::Good);
        assert_eq!(verdict.at, at(1250));

        // A second round on the same connection
        // is timed from its challenge alone.
        reader.clock(at(5000));
        reader.ask(Ask::Challenge, &mut challenges);
        reader.clock(at(5200));
        let forged = Credential::from_passphrase(&Passphrase::new("someone else"));
        let response = forged.respond(&fixed()).as_bytes().to_vec();
        reader.report(FromBridge::BleResponse(response), &mut challenges);
        let verdict = reader.notes().last().unwrap();
        assert!(
            verdict.text.ends_with(", 0.20 s after the challenge"),
            "{}",
            verdict.text
        );
        assert_eq!(verdict.tone, Tone::Bad);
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
                Credential::from_passphrase(&Passphrase::new("stranger")),
                Verdict::UnknownCredential,
            ),
        ] {
            reader.report(FromBridge::BleSubscribed, &mut challenges);
            let response = credential.respond(&fixed()).as_bytes().to_vec();
            assert_eq!(
                reader.report(FromBridge::BleResponse(response), &mut challenges),
                [ToBridge::BleVerdict(verdict)]
            );
        }
        assert_eq!(reader.refused, 2);
    }

    #[test]
    fn a_response_to_nothing_is_ignored() {
        let mut reader = Reader::default();
        let mut challenges = fixed;
        let response = phone().respond(&fixed()).as_bytes().to_vec();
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
        reader.ask(Ask::Enrol(Passphrase::new("another")), &mut challenges);
        reader.report(FromBridge::BleSubscribed, &mut challenges);
        let response = phone().respond(&fixed()).as_bytes().to_vec();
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

        let found = FromBridge::NfcCardFound(CardId::new(vec![1, 2, 3, 4]));
        let mut outgoing = reader.report(found, &mut challenges);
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
        let found = FromBridge::NfcCardFound(CardId::new(vec![1]));
        reader.report(found, &mut challenges);
        let not_found = apdu::Status::NOT_FOUND.after(&[]);
        let outgoing = reader.report(FromBridge::NfcAnswer(not_found), &mut challenges);
        assert_eq!(outgoing, NOTHING);
        assert_eq!(reader.nfc, Nfc::Done);
        assert_eq!(reader.granted + reader.refused, 0);
    }

    /// A reader whose bridge can range, with a phone that is ready.
    fn ranging() -> Reader {
        let mut reader = Reader {
            automatic: false,
            ..Reader::new(true)
        };
        let mut challenges = fixed;
        reader.report(FromBridge::BleConnected, &mut challenges);
        reader.report(FromBridge::BleSubscribed, &mut challenges);
        reader
    }

    #[test]
    fn coming_within_reach_challenges_once_until_the_phone_steps_back() {
        let mut reader = ranging();
        let mut challenges = fixed;
        reader.ask(Ask::ToggleApproach, &mut challenges);

        assert_eq!(reader.report(ranged(300), &mut challenges), NOTHING);
        assert_eq!(reader.ranging, Some(Phone::FIRST));
        assert_eq!(
            reader.report(ranged(90), &mut challenges),
            [ToBridge::BleChallenge(fixed())]
        );
        let response = phone().respond(&fixed()).as_bytes().to_vec();
        reader.report(FromBridge::BleResponse(response), &mut challenges);
        assert_eq!(reader.granted, 1);

        // Still at the door: no second challenge.
        assert_eq!(reader.report(ranged(60), &mut challenges), NOTHING);
        // Away and back: another.
        reader.report(ranged(200), &mut challenges);
        assert_eq!(
            reader.report(ranged(80), &mut challenges),
            [ToBridge::BleChallenge(fixed())]
        );
        assert_eq!(reader.distance, Some(Distance::from_centimetres(80)));
    }

    #[test]
    fn without_approach_a_distance_is_only_shown() {
        let mut reader = ranging();
        let mut challenges = fixed;
        let told = reader.heard(
            Heard {
                phone: Phone::FIRST,
                report: ranged(10),
            },
            &mut challenges,
        );
        assert_eq!(told, NOBODY_TOLD);
        assert_eq!(reader.distance, Some(Distance::from_centimetres(10)));
    }

    #[test]
    fn a_phone_leaving_or_the_radio_stopping_ends_ranging() {
        for goodbye in [FromBridge::BleDisconnected, FromBridge::RangingEnded] {
            let mut reader = ranging();
            let mut challenges = fixed;
            reader.report(ranged(50), &mut challenges);
            reader.report(goodbye, &mut challenges);
            assert_eq!(reader.ranging, None);
            assert_eq!(reader.distance, None);
        }
    }

    #[test]
    fn a_bridge_that_stays_gone_is_reported_once() {
        let mut reader = Reader::default();
        let gone = Some("unplugged".to_owned());
        for _ in 0..5 {
            reader.bridge_fault(gone.clone());
        }
        assert_eq!(reader.log().collect::<Vec<_>>(), ["bridge: unplugged"]);

        reader.bridge_fault(None);
        reader.bridge_fault(gone);
        assert_eq!(reader.log().len(), 2, "it came back and went again");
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
