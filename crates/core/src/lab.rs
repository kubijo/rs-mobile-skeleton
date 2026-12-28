//! The phone's side of the wireless lab, as a state machine.
//!
//! The shell owns the radios and sensors and reports what they see;
//! this decides what to do about it.
//!
//! Over Bluetooth the phone scans and connects, and readers advertise.
//! Over NFC the phone plays a contactless card.
//!
//! There are two things the shell does without being asked,
//! each about once a second: it reads each connected reader's
//! signal strength, for [`LabEvent::RssiRead`], and while it scans
//! with the lab's screen open it says how long it has been running,
//! for [`LabEvent::ClockTicked`].
//!
//! Ultra-wideband ranging is agreed over a Bluetooth connection,
//! step by step from [`LabEvent::RangingAvailable`] on.
//! A shell that reports [`Radio::Unsupported`] is asked for none of it.

mod types;

use std::time::Duration;

use lab_protocol::{
    Challenge, Credential, Passphrase, ReaderTag, SignalStrength, Verdict,
    apdu::{self, Understood},
    hex,
    ranging::{
        Accessory, CHANNEL, Channel, Distance, FromAccessory, FromPhone, KEY, PREAMBLE,
        PhoneConfig, Preamble, SessionId, SessionKey, ShortAddress,
    },
};
pub use types::{Acceleration, ReaderId, RotationRate};
use types::{Average, Decibels};

/// How many readers the phone stays connected to in [`Trigger::Held`].
const MAX_HELD: usize = 8;
/// How often a connection is tried before giving up.
/// A radio can miss a single request from a reader in plain reach.
const TRIES: u8 = 3;
/// How long each try may take. A reader in reach has taken up to 2.7 s,
/// while Android would wait for 30 s and iOS for ever.
const CONNECT_WITHIN: Duration = Duration::from_secs(10);
/// How long a reader that is only seen may go unheard before it is taken off the list.
/// Once a scan has run for five minutes, Android may listen for only 0.2 s in every 1.9 s.
const QUIET: Duration = Duration::from_secs(10);
/// The most silence that one tick can add.
///
/// Ticks come about once a second, so after a longer gap
/// nobody can say that the phone was listening.
const QUIET_PER_TICK: Duration = Duration::from_secs(2);
/// How strongly a reader in a hand's reach is heard, on average.
const NEAR: SignalStrength = SignalStrength::from_dbm(-50);
/// How far the quick average must lead or trail the slow one.
const TREND: Decibels = Decibels(3);
/// Above either of these the phone is moving.
const MOVING_ACCELERATION: Acceleration = Acceleration::from_g(0.15);
const MOVING_ROTATION: RotationRate = RotationRate::from_radians_per_second(0.5);
const LOG_LINES: usize = 100;

/// Whether a radio can be used right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Enum)]
pub enum Radio {
    /// Not reported yet.
    #[default]
    Unknown,
    /// The device has none, or this app may never use it.
    Unsupported,
    /// The person has not allowed it.
    Unauthorized,
    Off,
    On,
}

/// What makes the phone connect to a reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Enum)]
pub enum Trigger {
    /// A tap in the app. The phone leaves once it has its verdict.
    #[default]
    Manual,
    /// Being in range. The phone stays connected,
    /// so that a touch on the reader is enough.
    Held,
    /// Being close, like a card.
    /// The phone leaves once it has its verdict.
    Near,
}

/// Which way a reader's signal is heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Trend {
    Approaching,
    Steady,
    Leaving,
}

/// Where the phone stands with one reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Link {
    /// Heard advertising.
    Seen,
    Connecting,
    /// Waiting for a challenge.
    Connected,
    /// Waiting for the verdict.
    Answered,
}

/// Which try at connecting this is, counted from one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct Attempt {
    pub number: u8,
    pub limit: u8,
}

/// What kind of ultra-wideband ranging the platform does.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum Ranger {
    /// By the `FiRa` consortium's specifications, as Android does.
    ///
    /// `address` is the one the phone will answer on.
    Fira {
        address: ShortAddress,
        session: SessionId,
    },
    /// By Apple's own protocol, which takes a reader
    /// whose firmware implements it.
    Apple,
}

/// Where ranging with one reader stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Enum)]
pub enum Ranging {
    /// Not asked for, or one side has no such radio.
    #[default]
    Off,
    /// Waiting for the platform's or the reader's side of the session.
    Asked,
    /// Agreed, but no distance yet.
    Starting,
    Measuring,
    /// The reader's answer was unusable, or the platform gave up.
    Refused,
}

/// A `FiRa` session for the platform to join as the answering side:
/// two-way ranging with one peer, a static scrambled timestamp
/// sequence, and the platform's frequent update rate.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FiraSession {
    pub id: SessionId,
    pub channel: Channel,
    pub preamble: Preamble,
    /// The reader's address.
    pub peer: ShortAddress,
    pub key: SessionKey,
}

/// What the person does, then what each radio and sensor reports.
// When only some variants have docs,
// rustfmt gives every field of every variant a line of its own.
#[rustfmt::skip]
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum LabEvent {
    ScanSwitched { on: bool },
    TriggerChosen { trigger: Trigger },
    AuthenticateTapped { reader: ReaderId },
    DisconnectTapped { reader: ReaderId },
    /// The credential is derived from the passphrase.
    PassphraseEntered { passphrase: Passphrase },
    /// To a credential that a reader should refuse, or back.
    ForgedSwitched { on: bool },
    /// Whether [`Trigger::Near`] also needs the phone to be moving.
    MotionGateSwitched { on: bool },
    /// NFC card emulation.
    CardSwitched { on: bool },
    LogCleared,
    /// How long the app has been running, from a clock that never
    /// goes back.
    ClockTicked { now: Duration },

    BluetoothChanged { radio: Radio },
    /// The platform gave up scanning. Connections go on.
    ScanFailed { reason: String },
    /// One advertisement, with its scan response once there is one.
    ///
    /// `manufacturer` is its manufacturer-specific data as advertised:
    /// the company's identifier, least significant byte first, then its data.
    /// A reader that puts a [`ReaderTag`] there is known by it across addresses.
    ReaderSeen {
        reader: ReaderId,
        name: Option<String>,
        manufacturer: Option<Vec<u8>>,
        rssi: SignalStrength,
    },
    /// Connected, and notifying on challenges and verdicts.
    ReaderConnected { reader: ReaderId },
    ConnectFailed { reader: ReaderId, reason: String },
    ReaderDropped { reader: ReaderId },
    /// How strongly a connected reader is heard.
    RssiRead { reader: ReaderId, rssi: SignalStrength },
    ChallengeReceived { reader: ReaderId, bytes: Vec<u8> },
    VerdictReceived { reader: ReaderId, bytes: Vec<u8> },

    UwbChanged { radio: Radio },
    /// A connected reader has the ranging service, and notifies on it.
    RangingAvailable { reader: ReaderId },
    /// Answers [`LabEffect::PrepareRanging`].
    RangingPrepared { reader: ReaderId, ranger: Ranger },
    /// A notification on the ranging service.
    RangingReceived { reader: ReaderId, bytes: Vec<u8> },
    /// Answers [`LabEffect::StartAppleRanging`]
    /// with what the reader's firmware needs to join.
    RangingConfigured { reader: ReaderId, bytes: Vec<u8> },
    Ranged { reader: ReaderId, distance: Distance },
    /// Ended, or never started. The reason is for the log.
    RangingEnded { reader: ReaderId, reason: String },

    NfcChanged { radio: Radio },
    /// A command frame from an NFC reader.
    CommandReceived { bytes: Vec<u8> },
    /// The NFC reader's field is gone.
    FieldLost,

    Moved { acceleration: Acceleration, rotation: RotationRate },
}

/// What the lab asks the shell to do.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum LabEffect {
    /// Report every advertisement of the lab's service.
    StartScan,
    StopScan,
    /// Answered by [`LabEvent::ReaderConnected`]
    /// or [`LabEvent::ConnectFailed`].
    Connect {
        reader: ReaderId,
        /// Covers making the connection,
        /// not what is set up over it afterwards.
        within: Duration,
    },
    /// Answered by [`LabEvent::ReaderDropped`].
    /// Stopping an attempt to connect needs no answer.
    Disconnect {
        reader: ReaderId,
    },
    WriteResponse {
        reader: ReaderId,
        bytes: Vec<u8>,
    },
    /// Tell the reader how strongly the phone hears it,
    /// if it has the characteristic for that.
    WriteSignal {
        reader: ReaderId,
        bytes: Vec<u8>,
    },
    /// Say how the phone ranges, with [`LabEvent::RangingPrepared`].
    PrepareRanging {
        reader: ReaderId,
    },
    WriteRanging {
        reader: ReaderId,
        bytes: Vec<u8>,
    },
    /// Report each distance with [`LabEvent::Ranged`].
    StartFiraRanging {
        reader: ReaderId,
        session: FiraSession,
    },
    /// Start from the reader's configuration data.
    ///
    /// Report what the reader needs with
    /// [`LabEvent::RangingConfigured`], then each distance
    /// with [`LabEvent::Ranged`].
    StartAppleRanging {
        reader: ReaderId,
        accessory: Vec<u8>,
    },
    StopRanging {
        reader: ReaderId,
    },
    /// Report [`LabEvent::Moved`] a few times a second.
    StartMotion,
    StopMotion,
    /// Answer NFC readers as a card.
    StartCard,
    StopCard,
    /// Answer the NFC command just received.
    AnswerCommand {
        bytes: Vec<u8>,
    },
}

/// One reader, as the screen shows it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ReaderView {
    pub reader: ReaderId,
    pub name: String,
    /// The last heard.
    pub rssi: SignalStrength,
    /// Its quick average.
    pub smoothed: SignalStrength,
    pub trend: Trend,
    pub link: Link,
    /// While [`Link::Connecting`].
    pub attempt: Option<Attempt>,
    /// The latest attempt's, in words, once it is given.
    pub verdict: Option<String>,
    /// Why the latest attempt could not connect.
    pub failure: Option<String>,
    pub ranging: Ranging,
    /// While [`Ranging::Measuring`].
    pub distance: Option<Distance>,
}

/// Everything the lab's screen shows.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LabView {
    pub bluetooth: Radio,
    pub scanning: bool,
    pub trigger: Trigger,
    pub readers: Vec<ReaderView>,
    pub uwb: Radio,
    pub nfc: Radio,
    pub card_on: bool,
    /// Answered since the card was switched on.
    pub card_commands: u32,
    /// Its identifier, in hexadecimal.
    pub credential: String,
    pub forged: bool,
    pub motion_gate: bool,
    pub moving: bool,
    pub acceleration: Acceleration,
    pub rotation: RotationRate,
    pub granted: u32,
    pub refused: u32,
    /// Oldest first.
    pub log: Vec<String>,
}

/// What to show after an event, and what to do about it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LabStep {
    pub view: LabView,
    pub effects: Vec<LabEffect>,
}

#[derive(Debug, Clone)]
struct Reader {
    id: ReaderId,
    name: String,
    /// Once it has been heard in a scan response.
    tag: Option<ReaderTag>,
    rssi: SignalStrength,
    /// Follows a hand.
    quick: Average,
    /// Follows a walk.
    slow: Average,
    link: Link,
    /// Counts only while connecting.
    tries: u8,
    verdict: Option<Verdict>,
    failure: Option<String>,
    ranging: Ranging,
    /// Kept for when the reader answers.
    ranger: Option<Ranger>,
    distance: Option<Distance>,
    /// How long the phone has listened for it in vain.
    /// Stays at zero while linked, as it need not advertise then.
    quiet: Duration,
}

impl Reader {
    fn new(
        id: ReaderId,
        name: Option<String>,
        tag: Option<ReaderTag>,
        rssi: SignalStrength,
    ) -> Self {
        Self {
            name: name.unwrap_or_else(|| "(unnamed)".to_owned()),
            tag,
            id,
            rssi,
            quiet: Duration::ZERO,
            quick: Average::of(rssi),
            slow: Average::of(rssi),
            link: Link::Seen,
            tries: 0,
            verdict: None,
            failure: None,
            ranging: Ranging::Off,
            ranger: None,
            distance: None,
        }
    }

    /// Whether the platform is doing something it can be told to stop.
    fn ranges(&self) -> bool {
        matches!(
            self.ranging,
            Ranging::Asked | Ranging::Starting | Ranging::Measuring
        )
    }

    fn hear(&mut self, rssi: SignalStrength) {
        self.rssi = rssi;
        self.quick.follow(rssi, 2);
        self.slow.follow(rssi, 8);
    }

    fn smoothed(&self) -> SignalStrength {
        self.quick.strength()
    }

    fn trend(&self) -> Trend {
        let lead = self.quick.lead_over(self.slow);
        if lead >= TREND {
            Trend::Approaching
        } else if lead <= -TREND {
            Trend::Leaving
        } else {
            Trend::Steady
        }
    }

    fn linked(&self) -> bool {
        self.link != Link::Seen
    }

    /// Its name, and its tag once known, which tells readers of one name apart.
    fn label(&self) -> String {
        match self.tag {
            Some(tag) => format!("{} {tag}", self.name),
            None => self.name.clone(),
        }
    }
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone)]
pub struct LabMachine {
    bluetooth: Radio,
    scanning: bool,
    trigger: Trigger,
    readers: Vec<Reader>,
    uwb: Radio,
    nfc: Radio,
    card_on: bool,
    card_commands: u32,
    credential: Credential,
    forged: bool,
    motion_gate: bool,
    moving: bool,
    acceleration: Acceleration,
    rotation: RotationRate,
    granted: u32,
    refused: u32,
    log: Vec<String>,
    /// When [`LabEvent::ClockTicked`] last came during this scan.
    ticked: Option<Duration>,
}

impl Default for LabMachine {
    fn default() -> Self {
        Self {
            bluetooth: Radio::Unknown,
            scanning: false,
            trigger: Trigger::Manual,
            readers: Vec::new(),
            uwb: Radio::Unknown,
            nfc: Radio::Unknown,
            card_on: false,
            card_commands: 0,
            credential: Credential::default(),
            forged: false,
            motion_gate: false,
            moving: false,
            acceleration: Acceleration::default(),
            rotation: RotationRate::default(),
            granted: 0,
            refused: 0,
            log: Vec::new(),
            ticked: None,
        }
    }
}

impl LabMachine {
    #[must_use]
    pub fn view(&self) -> LabView {
        LabView {
            bluetooth: self.bluetooth,
            scanning: self.scanning,
            trigger: self.trigger,
            readers: self
                .readers
                .iter()
                .map(|reader| ReaderView {
                    reader: reader.id.clone(),
                    name: reader.label(),
                    rssi: reader.rssi,
                    smoothed: reader.smoothed(),
                    trend: reader.trend(),
                    link: reader.link,
                    attempt: (reader.link == Link::Connecting).then_some(Attempt {
                        number: reader.tries,
                        limit: TRIES,
                    }),
                    verdict: reader.verdict.map(|verdict| verdict.describe().to_owned()),
                    failure: reader.failure.clone(),
                    ranging: reader.ranging,
                    distance: reader.distance,
                })
                .collect(),
            uwb: self.uwb,
            nfc: self.nfc,
            card_on: self.card_on,
            card_commands: self.card_commands,
            credential: self.credential.id.to_string(),
            forged: self.forged,
            motion_gate: self.motion_gate,
            moving: self.moving,
            acceleration: self.acceleration,
            rotation: self.rotation,
            granted: self.granted,
            refused: self.refused,
            log: self.log.clone(),
        }
    }

    pub fn handle(&mut self, event: LabEvent) -> LabStep {
        let effects = self.apply(event);
        LabStep {
            view: self.view(),
            effects,
        }
    }

    fn say(&mut self, line: impl Into<String>) {
        self.log.push(line.into());
        if self.log.len() > LOG_LINES {
            let excess = self.log.len() - LOG_LINES;
            self.log.drain(..excess);
        }
    }

    fn reader(&mut self, id: &ReaderId) -> Option<&mut Reader> {
        self.readers.iter_mut().find(|reader| reader.id == *id)
    }

    fn presented(&self) -> Credential {
        if self.forged {
            self.credential.forged()
        } else {
            self.credential.clone()
        }
    }

    fn count(&mut self, verdict: Verdict) {
        if verdict.granted() {
            self.granted += 1;
        } else {
            self.refused += 1;
        }
    }

    /// Whether the trigger says to connect to a reader only seen so far.
    fn wants(&self, reader: &Reader) -> bool {
        match self.trigger {
            Trigger::Manual => false,
            Trigger::Held => self.readers.iter().filter(|other| other.linked()).count() < MAX_HELD,
            Trigger::Near => reader.smoothed() >= NEAR && (!self.motion_gate || self.moving),
        }
    }

    fn connect(&mut self, id: &ReaderId, why: &str) -> Vec<LabEffect> {
        let Some(reader) = self.reader(id) else {
            return Vec::new();
        };
        reader.link = Link::Connecting;
        reader.quiet = Duration::ZERO;
        reader.tries = 1;
        reader.verdict = None;
        reader.failure = None;
        let name = reader.label();
        self.say(format!("{name}: connecting ({why})"));
        vec![LabEffect::Connect {
            reader: id.clone(),
            within: CONNECT_WITHIN,
        }]
    }

    #[allow(clippy::too_many_lines)]
    fn apply(&mut self, event: LabEvent) -> Vec<LabEffect> {
        match event {
            LabEvent::ScanSwitched { on: true } => {
                if self.bluetooth != Radio::On {
                    self.say(format!("cannot scan: Bluetooth is {:?}", self.bluetooth));
                    return Vec::new();
                }
                if self.scanning {
                    return Vec::new();
                }
                self.scanning = true;
                self.ticked = None;
                self.say("scanning");
                vec![LabEffect::StartScan, LabEffect::StartMotion]
            }
            LabEvent::ScanSwitched { on: false } => {
                if !self.scanning {
                    return Vec::new();
                }
                self.scanning = false;
                self.readers.retain(Reader::linked);
                self.say("scan stopped");
                vec![LabEffect::StopScan, LabEffect::StopMotion]
            }
            LabEvent::ScanFailed { reason } => {
                if !self.scanning {
                    return Vec::new();
                }
                self.scanning = false;
                self.readers.retain(Reader::linked);
                self.say(format!("scan failed: {reason}"));
                vec![LabEffect::StopScan, LabEffect::StopMotion]
            }
            LabEvent::TriggerChosen { trigger } => {
                self.trigger = trigger;
                self.say(format!("trigger: {trigger:?}"));
                Vec::new()
            }
            LabEvent::AuthenticateTapped { reader } => {
                match self.reader(&reader).map(|reader| reader.link) {
                    Some(Link::Seen) => self.connect(&reader, "tapped"),
                    Some(_) => {
                        self.say("already connected: the reader sends the challenge");
                        Vec::new()
                    }
                    None => Vec::new(),
                }
            }
            LabEvent::DisconnectTapped { reader } => {
                let Some(known) = self.reader(&reader).filter(|known| known.linked()) else {
                    return Vec::new();
                };
                if known.link == Link::Connecting {
                    known.link = Link::Seen;
                    let name = known.label();
                    self.say(format!("{name}: stopped connecting"));
                    if !self.scanning {
                        self.readers.retain(Reader::linked);
                    }
                }
                vec![LabEffect::Disconnect { reader }]
            }
            LabEvent::PassphraseEntered { passphrase } => {
                self.credential = Credential::from_passphrase(&passphrase);
                self.say(format!("credential {}", self.credential.id));
                Vec::new()
            }
            LabEvent::ForgedSwitched { on } => {
                self.forged = on;
                self.say(if on {
                    "presenting a forged key"
                } else {
                    "presenting the real key"
                });
                Vec::new()
            }
            LabEvent::MotionGateSwitched { on } => {
                self.motion_gate = on;
                Vec::new()
            }
            LabEvent::CardSwitched { on: true } => {
                if self.nfc != Radio::On {
                    self.say(format!("cannot emulate a card: NFC is {:?}", self.nfc));
                    return Vec::new();
                }
                if self.card_on {
                    return Vec::new();
                }
                self.card_on = true;
                self.card_commands = 0;
                self.say("card on");
                vec![LabEffect::StartCard]
            }
            LabEvent::CardSwitched { on: false } => {
                if !self.card_on {
                    return Vec::new();
                }
                self.card_on = false;
                self.say("card off");
                vec![LabEffect::StopCard]
            }
            LabEvent::LogCleared => {
                self.log.clear();
                Vec::new()
            }
            LabEvent::ClockTicked { now } => {
                let before = self.ticked.replace(now).unwrap_or(now);
                let listened = now.saturating_sub(before).min(QUIET_PER_TICK);
                for known in self.readers.iter_mut().filter(|known| !known.linked()) {
                    known.quiet += listened;
                }
                let (gone, kept) = self
                    .readers
                    .drain(..)
                    .partition::<Vec<_>, _>(|known| known.quiet >= QUIET);
                self.readers = kept;
                for known in gone {
                    self.say(format!("{}: no longer heard", known.label()));
                }
                Vec::new()
            }

            LabEvent::BluetoothChanged { radio } => {
                // Shells report whenever they look, not only when something changed.
                if radio == self.bluetooth {
                    return Vec::new();
                }
                self.bluetooth = radio;
                self.say(format!("Bluetooth is {radio:?}"));
                if radio == Radio::On {
                    return Vec::new();
                }
                // Every connection went with the radio,
                // and without one a reader stops answering.
                let mut effects: Vec<_> = self
                    .readers
                    .drain(..)
                    .filter(Reader::ranges)
                    .map(|known| LabEffect::StopRanging { reader: known.id })
                    .collect();
                if self.scanning {
                    self.scanning = false;
                    effects.push(LabEffect::StopMotion);
                }
                effects
            }
            LabEvent::ReaderSeen {
                reader,
                name,
                manufacturer,
                rssi,
            } => {
                if !self.scanning {
                    return Vec::new();
                }
                let tag = manufacturer
                    .as_deref()
                    .and_then(ReaderTag::from_manufacturer_data);
                // The same reader at a new address. Its scan response may come
                // after the address was already listed on its own.
                let elsewhere = tag.and_then(|tag| {
                    self.readers
                        .iter()
                        .position(|known| known.id != reader && known.tag == Some(tag))
                });
                if let Some(old) = elsewhere {
                    // A connection to the old address is left to end on its own.
                    if self.readers[old].linked() {
                        return Vec::new();
                    }
                    let label = self.readers[old].label();
                    if self.readers.iter().any(|known| known.id == reader) {
                        self.readers.remove(old);
                    } else {
                        self.readers[old].id = reader.clone();
                    }
                    self.say(format!("{label}: heard at a new address"));
                }
                if let Some(known) = self.reader(&reader) {
                    known.hear(rssi);
                    known.quiet = Duration::ZERO;
                    if let Some(name) = name {
                        known.name = name;
                    }
                    if tag.is_some() {
                        known.tag = tag;
                    }
                } else {
                    self.readers
                        .push(Reader::new(reader.clone(), name, tag, rssi));
                }
                let seen = self
                    .readers
                    .iter()
                    .find(|known| known.id == reader)
                    .filter(|known| !known.linked())
                    .is_some_and(|known| self.wants(known));
                if seen {
                    let why = match self.trigger {
                        Trigger::Near => "near",
                        _ => "in range",
                    };
                    self.connect(&reader, why)
                } else {
                    Vec::new()
                }
            }
            LabEvent::ReaderConnected { reader } => {
                if let Some(known) = self.reader(&reader) {
                    known.link = Link::Connected;
                    let name = known.label();
                    self.say(format!("{name}: connected, waiting for a challenge"));
                }
                Vec::new()
            }
            LabEvent::ConnectFailed { reader, reason } => {
                // An attempt that was stopped may still report how it ended.
                let Some(known) = self
                    .reader(&reader)
                    .filter(|known| known.link == Link::Connecting)
                else {
                    return Vec::new();
                };
                let name = known.label();
                if known.tries < TRIES {
                    known.tries += 1;
                    let number = known.tries;
                    self.say(format!(
                        "{name}: could not connect: {reason}; try {number} of {TRIES}"
                    ));
                    return vec![LabEffect::Connect {
                        reader,
                        within: CONNECT_WITHIN,
                    }];
                }
                known.link = Link::Seen;
                known.failure = Some(reason.clone());
                self.say(format!("{name}: could not connect: {reason}"));
                if !self.scanning {
                    self.readers.retain(Reader::linked);
                }
                Vec::new()
            }
            LabEvent::ReaderDropped { reader } => {
                let mut effects = Vec::new();
                if let Some(known) = self.reader(&reader) {
                    known.link = Link::Seen;
                    // Without this connection the reader stops answering.
                    if known.ranges() {
                        effects.push(LabEffect::StopRanging {
                            reader: reader.clone(),
                        });
                    }
                    known.ranging = Ranging::Off;
                    known.ranger = None;
                    known.distance = None;
                    let name = known.label();
                    self.say(format!("{name}: disconnected"));
                }
                if !self.scanning {
                    self.readers.retain(Reader::linked);
                }
                effects
            }
            LabEvent::RssiRead { reader, rssi } => {
                let Some(known) = self.reader(&reader) else {
                    return Vec::new();
                };
                known.hear(rssi);
                if !known.linked() {
                    return Vec::new();
                }
                vec![LabEffect::WriteSignal {
                    reader,
                    bytes: vec![rssi.to_byte()],
                }]
            }
            LabEvent::ChallengeReceived { reader, bytes } => {
                let credential = self.presented();
                let Some(known) = self.reader(&reader) else {
                    return Vec::new();
                };
                let name = known.label();
                let challenge = match Challenge::try_from(bytes.as_slice()) {
                    Ok(challenge) => challenge,
                    Err(wrong) => {
                        self.say(format!("{name}: not a challenge, ignored: {wrong}"));
                        return Vec::new();
                    }
                };
                known.link = Link::Answered;
                known.verdict = None;
                self.say(format!("{name}: challenge {challenge} answered"));
                vec![LabEffect::WriteResponse {
                    reader,
                    bytes: credential.respond(&challenge).as_bytes().to_vec(),
                }]
            }
            LabEvent::VerdictReceived { reader, bytes } => {
                let verdict = match bytes.as_slice() {
                    [byte] => Verdict::from_byte(*byte),
                    _ => Verdict::Malformed,
                };
                let leave = self.trigger != Trigger::Held;
                let Some(known) = self.reader(&reader) else {
                    return Vec::new();
                };
                known.verdict = Some(verdict);
                known.link = Link::Connected;
                let name = known.label();
                self.count(verdict);
                self.say(format!("{name}: {}", verdict.describe()));
                if leave {
                    vec![LabEffect::Disconnect { reader }]
                } else {
                    Vec::new()
                }
            }

            LabEvent::UwbChanged { radio } => {
                if radio == self.uwb {
                    return Vec::new();
                }
                self.uwb = radio;
                self.say(format!("ultra-wideband is {radio:?}"));
                if radio != Radio::On {
                    // The platform has already stopped.
                    for known in &mut self.readers {
                        known.ranging = Ranging::Off;
                        known.distance = None;
                    }
                }
                Vec::new()
            }
            LabEvent::RangingAvailable { reader } => {
                if self.uwb != Radio::On {
                    return Vec::new();
                }
                let Some(known) = self.reader(&reader) else {
                    return Vec::new();
                };
                if !known.linked() || known.ranges() {
                    return Vec::new();
                }
                known.ranging = Ranging::Asked;
                vec![LabEffect::PrepareRanging { reader }]
            }
            LabEvent::RangingPrepared { reader, ranger } => {
                let Some(known) = self.reader(&reader) else {
                    return Vec::new();
                };
                if known.ranging != Ranging::Asked {
                    return Vec::new();
                }
                let name = known.label();
                let hello = match &ranger {
                    Ranger::Apple => FromPhone::InitializeApple,
                    Ranger::Fira { .. } => FromPhone::InitializeAndroid,
                };
                known.ranger = Some(ranger);
                self.say(format!("{name}: asked to range"));
                vec![LabEffect::WriteRanging {
                    reader,
                    bytes: hello.encode(),
                }]
            }
            LabEvent::RangingReceived { reader, bytes } => {
                let Some(known) = self.reader(&reader) else {
                    return Vec::new();
                };
                let name = known.label();
                let ranges = known.ranges();
                match (
                    FromAccessory::decode(&bytes),
                    known.ranging,
                    known.ranger.clone(),
                ) {
                    (
                        Ok(FromAccessory::Initialized(accessory)),
                        Ranging::Asked,
                        Some(Ranger::Apple),
                    ) => {
                        known.ranging = Ranging::Starting;
                        self.say(format!("{name}: accessory data, {} bytes", accessory.len()));
                        vec![LabEffect::StartAppleRanging { reader, accessory }]
                    }
                    (
                        Ok(FromAccessory::Initialized(data)),
                        Ranging::Asked,
                        Some(Ranger::Fira { address, session }),
                    ) => {
                        let Ok(accessory) = Accessory::parse(&data) else {
                            known.ranging = Ranging::Refused;
                            self.say(format!(
                                "{name}: accessory data of {} bytes, unreadable",
                                data.len()
                            ));
                            return vec![LabEffect::StopRanging { reader }];
                        };
                        known.ranging = Ranging::Starting;
                        self.say(format!(
                            "{name}: ranging session {session} with {}",
                            accessory.address
                        ));
                        let config = PhoneConfig { session, address };
                        vec![
                            LabEffect::StartFiraRanging {
                                reader: reader.clone(),
                                session: FiraSession {
                                    id: session,
                                    channel: CHANNEL,
                                    preamble: PREAMBLE,
                                    peer: accessory.address,
                                    key: KEY,
                                },
                            },
                            LabEffect::WriteRanging {
                                reader,
                                bytes: FromPhone::ConfigureAndStart(config.encode()).encode(),
                            },
                        ]
                    }
                    (Ok(FromAccessory::Started), Ranging::Starting | Ranging::Measuring, _) => {
                        self.say(format!("{name}: the reader is ranging"));
                        Vec::new()
                    }
                    (Ok(FromAccessory::Stopped), _, _) if ranges => {
                        known.ranging = Ranging::Off;
                        known.distance = None;
                        self.say(format!("{name}: the reader stopped ranging"));
                        vec![LabEffect::StopRanging { reader }]
                    }
                    (Err(_), _, _) => {
                        self.say(format!(
                            "{name}: a ranging message of {} bytes, ignored",
                            bytes.len()
                        ));
                        Vec::new()
                    }
                    _ => Vec::new(),
                }
            }
            LabEvent::RangingConfigured { reader, bytes } => {
                if self
                    .reader(&reader)
                    .is_some_and(|known| known.ranging == Ranging::Starting)
                {
                    vec![LabEffect::WriteRanging {
                        reader,
                        bytes: FromPhone::ConfigureAndStart(bytes).encode(),
                    }]
                } else {
                    Vec::new()
                }
            }
            LabEvent::Ranged { reader, distance } => {
                let Some(known) = self.reader(&reader) else {
                    return Vec::new();
                };
                match known.ranging {
                    Ranging::Starting => {
                        known.ranging = Ranging::Measuring;
                        known.distance = Some(distance);
                        let name = known.name.clone();
                        self.say(format!("{name}: ranging, {distance}"));
                    }
                    Ranging::Measuring => known.distance = Some(distance),
                    _ => {}
                }
                Vec::new()
            }
            LabEvent::RangingEnded { reader, reason } => {
                let Some(known) = self.reader(&reader) else {
                    return Vec::new();
                };
                if !known.ranges() {
                    return Vec::new();
                }
                known.ranging = Ranging::Refused;
                known.distance = None;
                let name = known.name.clone();
                let linked = known.linked();
                self.say(format!("{name}: ranging ended: {reason}"));
                if linked {
                    vec![LabEffect::WriteRanging {
                        reader,
                        bytes: FromPhone::Stop.encode(),
                    }]
                } else {
                    Vec::new()
                }
            }

            LabEvent::NfcChanged { radio } => {
                if radio == self.nfc {
                    return Vec::new();
                }
                self.nfc = radio;
                self.say(format!("NFC is {radio:?}"));
                if radio != Radio::On && self.card_on {
                    self.card_on = false;
                    vec![LabEffect::StopCard]
                } else {
                    Vec::new()
                }
            }
            LabEvent::CommandReceived { bytes } => {
                if !self.card_on {
                    return Vec::new();
                }
                let (answer, understood) = apdu::answer(&self.presented(), &bytes);
                self.card_commands += 1;
                match understood {
                    Understood::Selected => self.say("card: selected"),
                    Understood::Answered => self.say("card: challenge answered"),
                    Understood::Verdict(verdict) => {
                        self.count(verdict);
                        self.say(format!("card: {}", verdict.describe()));
                    }
                    Understood::Refused => {
                        self.say(format!("card: refused command {}", hex(&bytes)));
                    }
                }
                vec![LabEffect::AnswerCommand { bytes: answer }]
            }
            LabEvent::FieldLost => {
                if self.card_on {
                    self.say("card: field lost");
                }
                Vec::new()
            }

            LabEvent::Moved {
                acceleration,
                rotation,
            } => {
                self.acceleration = acceleration;
                self.rotation = rotation;
                self.moving = acceleration > MOVING_ACCELERATION || rotation > MOVING_ROTATION;
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTHING: [LabEffect; 0] = [];
    const NOBODY: [ReaderView; 0] = [];
    const SILENCE: [String; 0] = [];

    fn reader() -> ReaderId {
        ReaderId::new("AA:BB")
    }

    fn scanning() -> LabMachine {
        let mut lab = LabMachine::default();
        lab.handle(LabEvent::BluetoothChanged { radio: Radio::On });
        let step = lab.handle(LabEvent::ScanSwitched { on: true });
        assert_eq!(step.effects, [LabEffect::StartScan, LabEffect::StartMotion]);
        lab
    }

    fn seen(lab: &mut LabMachine, dbm: i8) -> Vec<LabEffect> {
        lab.handle(LabEvent::ReaderSeen {
            reader: reader(),
            name: Some("Door".to_owned()),
            manufacturer: None,
            rssi: SignalStrength::from_dbm(dbm),
        })
        .effects
    }

    fn connect() -> Vec<LabEffect> {
        vec![LabEffect::Connect {
            reader: reader(),
            within: CONNECT_WITHIN,
        }]
    }

    fn connect_failed(lab: &mut LabMachine) -> LabStep {
        lab.handle(LabEvent::ConnectFailed {
            reader: reader(),
            reason: "status 147".to_owned(),
        })
    }

    #[test]
    fn scanning_needs_bluetooth() {
        let mut lab = LabMachine::default();
        let step = lab.handle(LabEvent::ScanSwitched { on: true });
        assert_eq!(step.effects, NOTHING);
        assert!(!step.view.scanning);
        assert!(
            step.view
                .log
                .last()
                .unwrap()
                .contains("Bluetooth is Unknown")
        );
    }

    #[test]
    fn a_manual_round_grants_and_leaves() {
        let mut lab = scanning();
        assert_eq!(seen(&mut lab, -70), NOTHING);

        let step = lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
        assert_eq!(step.effects, connect());
        assert_eq!(step.view.readers[0].link, Link::Connecting);

        lab.handle(LabEvent::ReaderConnected { reader: reader() });
        let challenge = Challenge::new([5; Challenge::LEN]);
        let step = lab.handle(LabEvent::ChallengeReceived {
            reader: reader(),
            bytes: challenge.as_bytes().to_vec(),
        });
        let [LabEffect::WriteResponse { bytes, .. }] = step.effects.as_slice() else {
            panic!("expected one response, got {:?}", step.effects);
        };
        let verdict = Credential::default().judge(&challenge, bytes);
        assert_eq!(verdict, Verdict::Granted);
        assert_eq!(step.view.readers[0].link, Link::Answered);

        let step = lab.handle(LabEvent::VerdictReceived {
            reader: reader(),
            bytes: vec![verdict.to_byte()],
        });
        assert_eq!(step.effects, [LabEffect::Disconnect { reader: reader() }]);
        assert_eq!(step.view.granted, 1);
        assert_eq!(step.view.readers[0].verdict.as_deref(), Some("granted"));
    }

    #[test]
    fn a_failed_attempt_does_not_leave_the_last_verdict_standing() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
        lab.handle(LabEvent::ReaderConnected { reader: reader() });
        lab.handle(LabEvent::VerdictReceived {
            reader: reader(),
            bytes: vec![Verdict::Granted.to_byte()],
        });
        let step = lab.handle(LabEvent::ReaderDropped { reader: reader() });
        assert_eq!(step.view.readers[0].verdict.as_deref(), Some("granted"));

        let step = lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
        assert_eq!(step.view.readers[0].verdict, None);
        for _ in 1..TRIES {
            connect_failed(&mut lab);
        }
        let step = connect_failed(&mut lab);
        assert_eq!(step.view.readers[0].verdict, None);
        assert_eq!(step.view.readers[0].failure.as_deref(), Some("status 147"));

        let step = lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
        assert_eq!(step.view.readers[0].failure, None);
    }

    #[test]
    fn a_failed_connection_is_tried_again_before_giving_up() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        let attempt = |number| {
            Some(Attempt {
                number,
                limit: TRIES,
            })
        };
        let step = lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
        assert_eq!(step.view.readers[0].attempt, attempt(1));

        for number in 2..=TRIES {
            let step = connect_failed(&mut lab);
            assert_eq!(step.effects, connect());
            assert_eq!(step.view.readers[0].link, Link::Connecting);
            assert_eq!(step.view.readers[0].attempt, attempt(number));
            assert_eq!(step.view.readers[0].failure, None);
        }

        let step = connect_failed(&mut lab);
        assert_eq!(step.effects, NOTHING);
        assert_eq!(step.view.readers[0].link, Link::Seen);
        assert_eq!(step.view.readers[0].attempt, None);
        assert_eq!(step.view.readers[0].failure.as_deref(), Some("status 147"));
    }

    #[test]
    fn each_tap_gets_all_its_tries() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        for _ in 0..2 {
            lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
            for _ in 1..TRIES {
                assert_eq!(connect_failed(&mut lab).effects, connect());
            }
            assert_eq!(connect_failed(&mut lab).effects, NOTHING);
        }
    }

    #[test]
    fn disconnecting_stops_the_tries() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
        connect_failed(&mut lab);
        let step = lab.handle(LabEvent::DisconnectTapped { reader: reader() });
        assert_eq!(step.effects, [LabEffect::Disconnect { reader: reader() }]);
        assert_eq!(
            step.view.readers[0].link,
            Link::Seen,
            "a platform may never confirm it"
        );

        let step = connect_failed(&mut lab);
        assert_eq!(step.effects, NOTHING);
        assert_eq!(step.view.readers[0].failure, None);
        let step = lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
        assert_eq!(step.effects, connect());
    }

    #[test]
    fn a_connected_reader_stays_until_it_has_dropped() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
        lab.handle(LabEvent::ReaderConnected { reader: reader() });
        let step = lab.handle(LabEvent::DisconnectTapped { reader: reader() });
        assert_eq!(step.effects, [LabEffect::Disconnect { reader: reader() }]);
        assert_eq!(step.view.readers[0].link, Link::Connected);
        let step = lab.handle(LabEvent::ReaderDropped { reader: reader() });
        assert_eq!(step.view.readers[0].link, Link::Seen);
    }

    #[test]
    fn a_connection_that_was_made_is_not_tried_again() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
        lab.handle(LabEvent::ReaderConnected { reader: reader() });
        let step = lab.handle(LabEvent::ReaderDropped { reader: reader() });
        assert_eq!(step.effects, NOTHING);
        assert_eq!(connect_failed(&mut lab).effects, NOTHING);
    }

    #[test]
    fn a_new_challenge_puts_the_last_verdict_away() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        lab.handle(LabEvent::ReaderConnected { reader: reader() });
        lab.handle(LabEvent::VerdictReceived {
            reader: reader(),
            bytes: vec![Verdict::Granted.to_byte()],
        });
        let step = lab.handle(LabEvent::ChallengeReceived {
            reader: reader(),
            bytes: vec![5; Challenge::LEN],
        });
        assert_eq!(step.view.readers[0].verdict, None);
    }

    #[test]
    fn a_forged_key_answers_but_would_be_refused() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        lab.handle(LabEvent::ForgedSwitched { on: true });
        lab.handle(LabEvent::ReaderConnected { reader: reader() });
        let challenge = Challenge::new([5; Challenge::LEN]);
        let step = lab.handle(LabEvent::ChallengeReceived {
            reader: reader(),
            bytes: challenge.as_bytes().to_vec(),
        });
        let [LabEffect::WriteResponse { bytes, .. }] = step.effects.as_slice() else {
            panic!("expected one response");
        };
        let verdict = Credential::default().judge(&challenge, bytes);
        assert_eq!(verdict, Verdict::BadProof);

        let step = lab.handle(LabEvent::VerdictReceived {
            reader: reader(),
            bytes: vec![verdict.to_byte()],
        });
        assert_eq!(step.view.refused, 1);
    }

    #[test]
    fn held_connects_on_sight_and_stays_after_the_verdict() {
        let mut lab = scanning();
        lab.handle(LabEvent::TriggerChosen {
            trigger: Trigger::Held,
        });
        assert_eq!(seen(&mut lab, -80), connect());
        // Heard again while connecting: no second connection.
        assert_eq!(seen(&mut lab, -80), NOTHING);

        lab.handle(LabEvent::ReaderConnected { reader: reader() });
        let step = lab.handle(LabEvent::VerdictReceived {
            reader: reader(),
            bytes: vec![Verdict::Granted.to_byte()],
        });
        assert_eq!(step.effects, NOTHING);
        assert_eq!(step.view.readers[0].link, Link::Connected);
    }

    #[test]
    fn held_stops_at_its_limit() {
        let mut lab = scanning();
        lab.handle(LabEvent::TriggerChosen {
            trigger: Trigger::Held,
        });
        let connected = (0..=MAX_HELD)
            .filter(|index| {
                !lab.handle(LabEvent::ReaderSeen {
                    reader: ReaderId::new(format!("reader-{index}")),
                    name: None,
                    manufacturer: None,
                    rssi: SignalStrength::from_dbm(-60),
                })
                .effects
                .is_empty()
            })
            .count();
        assert_eq!(connected, MAX_HELD);
    }

    #[test]
    fn near_waits_for_a_strong_signal() {
        let mut lab = scanning();
        lab.handle(LabEvent::TriggerChosen {
            trigger: Trigger::Near,
        });
        assert_eq!(seen(&mut lab, -75), NOTHING);
        // One strong reading is averaged down; a run of them is not.
        assert_eq!(seen(&mut lab, -45), NOTHING);
        assert_eq!(seen(&mut lab, -40), connect());
    }

    #[test]
    fn near_can_also_need_motion() {
        let mut lab = scanning();
        lab.handle(LabEvent::TriggerChosen {
            trigger: Trigger::Near,
        });
        lab.handle(LabEvent::MotionGateSwitched { on: true });
        assert_eq!(seen(&mut lab, -40), NOTHING);
        let step = lab.handle(LabEvent::Moved {
            acceleration: Acceleration::from_g(0.4),
            rotation: RotationRate::default(),
        });
        assert!(step.view.moving);
        assert_eq!(seen(&mut lab, -40), connect());
    }

    #[test]
    fn the_trend_follows_the_signal() {
        let mut lab = scanning();
        seen(&mut lab, -80);
        for _ in 0..3 {
            seen(&mut lab, -55);
        }
        assert_eq!(lab.view().readers[0].trend, Trend::Approaching);
        for _ in 0..30 {
            seen(&mut lab, -55);
        }
        assert_eq!(lab.view().readers[0].trend, Trend::Steady);
        for _ in 0..3 {
            seen(&mut lab, -85);
        }
        assert_eq!(lab.view().readers[0].trend, Trend::Leaving);
    }

    #[test]
    fn a_connected_reader_is_told_how_strongly_it_is_heard() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        let read = || LabEvent::RssiRead {
            reader: reader(),
            rssi: SignalStrength::from_dbm(-58),
        };
        // A reading may still come in after the connection is gone.
        assert_eq!(lab.handle(read()).effects, NOTHING);

        lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
        lab.handle(LabEvent::ReaderConnected { reader: reader() });
        let step = lab.handle(read());
        assert_eq!(step.view.readers[0].rssi, SignalStrength::from_dbm(-58));
        assert_eq!(
            step.effects,
            [LabEffect::WriteSignal {
                reader: reader(),
                bytes: vec![0xC6],
            }]
        );
    }

    #[test]
    fn stopping_the_scan_keeps_what_is_connected() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        lab.handle(LabEvent::ReaderSeen {
            reader: ReaderId::new("other"),
            name: None,
            manufacturer: None,
            rssi: SignalStrength::from_dbm(-70),
        });
        lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
        let step = lab.handle(LabEvent::ScanSwitched { on: false });
        assert_eq!(step.effects, [LabEffect::StopScan, LabEffect::StopMotion]);
        assert_eq!(step.view.readers.len(), 1);

        let step = lab.handle(LabEvent::ReaderDropped { reader: reader() });
        assert_eq!(step.view.readers, NOBODY);
    }

    #[test]
    fn losing_bluetooth_ends_the_scan() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        let step = lab.handle(LabEvent::BluetoothChanged { radio: Radio::Off });
        assert_eq!(step.effects, [LabEffect::StopMotion]);
        assert!(!step.view.scanning);
        assert_eq!(step.view.readers, NOBODY);
    }

    #[test]
    fn losing_bluetooth_ends_connections_after_the_scan_too() {
        for radio in [
            Radio::Off,
            Radio::Unauthorized,
            Radio::Unknown,
            Radio::Unsupported,
        ] {
            let mut lab = measuring();
            lab.handle(LabEvent::ScanSwitched { on: false });
            let step = lab.handle(LabEvent::BluetoothChanged { radio });
            assert_eq!(step.effects, [LabEffect::StopRanging { reader: reader() }]);
            assert_eq!(step.view.readers, NOBODY);
        }
    }

    #[test]
    fn a_failed_scan_keeps_what_is_connected() {
        let failed = LabEvent::ScanFailed {
            reason: "code 6".to_owned(),
        };
        let mut lab = scanning();
        seen(&mut lab, -70);
        lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
        lab.handle(LabEvent::ReaderSeen {
            reader: ReaderId::new("other"),
            name: None,
            manufacturer: None,
            rssi: SignalStrength::from_dbm(-70),
        });
        let step = lab.handle(failed.clone());
        assert_eq!(step.effects, [LabEffect::StopScan, LabEffect::StopMotion]);
        assert!(!step.view.scanning);
        assert_eq!(step.view.bluetooth, Radio::On);
        assert_eq!(step.view.readers.len(), 1);

        assert_eq!(lab.handle(failed).effects, NOTHING, "already stopped");
    }

    #[test]
    fn a_reader_that_cannot_be_reached_after_the_scan_leaves_the_list() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
        lab.handle(LabEvent::ScanSwitched { on: false });
        for _ in 1..TRIES {
            assert_eq!(connect_failed(&mut lab).view.readers.len(), 1);
        }
        assert_eq!(connect_failed(&mut lab).view.readers, NOBODY);
    }

    fn tick(lab: &mut LabMachine, seconds: u64) -> LabStep {
        lab.handle(LabEvent::ClockTicked {
            now: Duration::from_secs(seconds),
        })
    }

    /// Ticks once a second for that long, as a shell does.
    fn listen(lab: &mut LabMachine, time: Duration) -> LabStep {
        let from = lab.ticked.expect("ticked before").as_secs();
        for second in 1..time.as_secs() {
            tick(lab, from + second);
        }
        tick(lab, from + time.as_secs())
    }

    const SECOND: Duration = Duration::from_secs(1);
    const JUST_UNDER_QUIET: Duration = Duration::from_secs(QUIET.as_secs() - 1);

    /// An advertisement from the reader tagged 1A2B,
    /// with its scan response or without.
    fn advertised(lab: &mut LabMachine, id: &str, response: bool) -> LabStep {
        let tag = ReaderTag::from_bits(0x1A2B);
        let company = ReaderTag::COMPANY.to_le_bytes();
        lab.handle(LabEvent::ReaderSeen {
            reader: ReaderId::new(id),
            name: Some("Lab".to_owned()),
            manufacturer: response.then(|| [company, tag.payload()].concat()),
            rssi: SignalStrength::from_dbm(-70),
        })
    }

    fn tagged(lab: &mut LabMachine, id: &str) -> LabStep {
        advertised(lab, id, true)
    }

    #[test]
    fn a_reader_no_longer_heard_leaves_the_list() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        tick(&mut lab, 0);
        assert_eq!(listen(&mut lab, JUST_UNDER_QUIET).view.readers.len(), 1);
        let step = listen(&mut lab, SECOND);
        assert_eq!(step.view.readers, NOBODY);
        assert_eq!(step.view.log.last().unwrap(), "Door: no longer heard");
    }

    #[test]
    fn time_without_ticks_is_not_silence() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        tick(&mut lab, 60);
        assert_eq!(lab.readers[0].quiet, Duration::ZERO, "first tick");
        tick(&mut lab, 600);
        assert_eq!(lab.readers[0].quiet, QUIET_PER_TICK, "after a pause");
    }

    #[test]
    fn a_new_scan_does_not_count_the_time_before_it() {
        let mut lab = scanning();
        tick(&mut lab, 1);
        lab.handle(LabEvent::ScanSwitched { on: false });
        lab.handle(LabEvent::ScanSwitched { on: true });
        seen(&mut lab, -70);
        tick(&mut lab, 60);
        assert_eq!(lab.readers[0].quiet, Duration::ZERO);
    }

    #[test]
    fn a_reader_heard_again_stays() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        tick(&mut lab, 0);
        listen(&mut lab, JUST_UNDER_QUIET);
        seen(&mut lab, -70);
        assert_eq!(listen(&mut lab, JUST_UNDER_QUIET).view.readers.len(), 1);
    }

    #[test]
    fn a_connected_reader_stays_while_silent_and_a_while_after() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
        lab.handle(LabEvent::ReaderConnected { reader: reader() });
        tick(&mut lab, 0);
        assert_eq!(listen(&mut lab, 2 * QUIET).view.readers.len(), 1);
        lab.handle(LabEvent::ReaderDropped { reader: reader() });
        assert_eq!(listen(&mut lab, JUST_UNDER_QUIET).view.readers.len(), 1);
        assert_eq!(listen(&mut lab, SECOND).view.readers, NOBODY);
    }

    /// Whichever way it ends, and with no tick in between.
    #[test]
    fn a_reader_stays_a_while_after_a_connection_that_was_not_made() {
        let stopped = |lab: &mut LabMachine| {
            lab.handle(LabEvent::DisconnectTapped { reader: reader() });
        };
        let failed = |lab: &mut LabMachine| {
            for _ in 0..TRIES {
                connect_failed(lab);
            }
        };
        for end in [&stopped as &dyn Fn(&mut LabMachine), &failed] {
            let mut lab = scanning();
            seen(&mut lab, -70);
            tick(&mut lab, 0);
            listen(&mut lab, JUST_UNDER_QUIET);
            lab.handle(LabEvent::AuthenticateTapped { reader: reader() });
            end(&mut lab);
            assert_eq!(listen(&mut lab, JUST_UNDER_QUIET).view.readers.len(), 1);
            assert_eq!(listen(&mut lab, SECOND).view.readers, NOBODY);
        }
    }

    #[test]
    fn a_tagged_reader_at_a_new_address_is_the_same_reader() {
        let mut lab = scanning();
        tagged(&mut lab, "old");
        let step = tagged(&mut lab, "new");
        assert_eq!(step.view.readers.len(), 1);
        assert_eq!(step.view.readers[0].reader, ReaderId::new("new"));
        assert_eq!(step.view.readers[0].name, "Lab 1A2B");
        assert_eq!(
            step.view.log.last().unwrap(),
            "Lab 1A2B: heard at a new address"
        );
    }

    #[test]
    fn a_scan_response_that_comes_late_still_joins_the_two() {
        let mut lab = scanning();
        tagged(&mut lab, "old");
        let step = advertised(&mut lab, "new", false);
        assert_eq!(step.view.readers.len(), 2);
        let step = tagged(&mut lab, "new");
        assert_eq!(step.view.readers.len(), 1);
        assert_eq!(step.view.readers[0].reader, ReaderId::new("new"));
        assert_eq!(step.view.readers[0].name, "Lab 1A2B");
    }

    #[test]
    fn a_tag_stays_known_between_scan_responses() {
        let mut lab = scanning();
        tagged(&mut lab, "here");
        let step = advertised(&mut lab, "here", false);
        assert_eq!(step.view.readers[0].name, "Lab 1A2B");
    }

    #[test]
    fn untagged_readers_are_told_apart_by_address() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        let step = lab.handle(LabEvent::ReaderSeen {
            reader: ReaderId::new("other"),
            name: Some("Door".to_owned()),
            manufacturer: None,
            rssi: SignalStrength::from_dbm(-70),
        });
        assert_eq!(step.view.readers.len(), 2);
    }

    #[test]
    fn a_connection_keeps_a_tagged_reader_at_its_old_address() {
        let mut lab = scanning();
        tagged(&mut lab, "old");
        lab.handle(LabEvent::AuthenticateTapped {
            reader: ReaderId::new("old"),
        });
        let step = tagged(&mut lab, "new");
        assert_eq!(step.effects, NOTHING);
        assert_eq!(step.view.readers.len(), 1);
        assert_eq!(step.view.readers[0].reader, ReaderId::new("old"));
    }

    #[test]
    fn the_card_answers_a_whole_exchange() {
        let mut lab = LabMachine::default();
        let refused = lab.handle(LabEvent::CardSwitched { on: true });
        assert_eq!(refused.effects, NOTHING);
        lab.handle(LabEvent::NfcChanged { radio: Radio::On });
        let step = lab.handle(LabEvent::CardSwitched { on: true });
        assert_eq!(step.effects, [LabEffect::StartCard]);

        let reader = Credential::default();
        let nonce = Challenge::new([4; Challenge::LEN]);
        let answer = |lab: &mut LabMachine, command: Vec<u8>| {
            let step = lab.handle(LabEvent::CommandReceived { bytes: command });
            let [LabEffect::AnswerCommand { bytes }] = step.effects.as_slice() else {
                panic!("expected one answer");
            };
            bytes.clone()
        };

        assert!(apdu::accepted(&answer(&mut lab, apdu::select())).is_some());
        let answered = answer(&mut lab, apdu::challenge(&nonce));
        let verdict = reader.judge(&nonce, apdu::accepted(&answered).unwrap());
        assert_eq!(verdict, Verdict::Granted);
        answer(&mut lab, apdu::verdict(verdict));

        let view = lab.view();
        assert_eq!(view.card_commands, 3);
        assert_eq!(view.granted, 1);
    }

    #[test]
    fn the_card_is_silent_when_off() {
        let mut lab = LabMachine::default();
        lab.handle(LabEvent::NfcChanged { radio: Radio::On });
        let step = lab.handle(LabEvent::CommandReceived {
            bytes: apdu::select(),
        });
        assert_eq!(step.effects, NOTHING);
    }

    #[test]
    fn the_card_stops_with_nfc() {
        let mut lab = LabMachine::default();
        lab.handle(LabEvent::NfcChanged { radio: Radio::On });
        lab.handle(LabEvent::CardSwitched { on: true });
        let step = lab.handle(LabEvent::NfcChanged { radio: Radio::Off });
        assert_eq!(step.effects, [LabEffect::StopCard]);
        assert!(!step.view.card_on);
    }

    #[test]
    fn a_passphrase_changes_the_credential() {
        let mut lab = LabMachine::default();
        let before = lab.view().credential;
        let step = lab.handle(LabEvent::PassphraseEntered {
            passphrase: Passphrase::new("another"),
        });
        assert_ne!(step.view.credential, before);
    }

    #[test]
    fn the_log_is_bounded() {
        let mut lab = LabMachine::default();
        for _ in 0..(LOG_LINES + 20) {
            lab.handle(LabEvent::ForgedSwitched { on: true });
        }
        assert_eq!(lab.view().log.len(), LOG_LINES);
        assert_eq!(lab.handle(LabEvent::LogCleared).view.log, SILENCE);
    }

    /// A lab connected to the reader, with ultra-wideband on.
    fn connected() -> LabMachine {
        let mut lab = scanning();
        lab.handle(LabEvent::UwbChanged { radio: Radio::On });
        lab.handle(LabEvent::TriggerChosen {
            trigger: Trigger::Held,
        });
        assert_eq!(seen(&mut lab, -70), connect());
        lab.handle(LabEvent::ReaderConnected { reader: reader() });
        lab
    }

    const SESSION: SessionId = SessionId::new(0x0A0B_0C0D);
    const PHONE: ShortAddress = ShortAddress::new([0x12, 0x34]);
    const ACCESSORY: ShortAddress = ShortAddress::new([0xAA, 0xBB]);

    fn android() -> Ranger {
        Ranger::Fira {
            address: PHONE,
            session: SESSION,
        }
    }

    /// Sixteen bytes that the lab skips, then the address.
    fn accessory() -> Vec<u8> {
        [&[0; 16][..], ACCESSORY.as_bytes()].concat()
    }

    fn received(lab: &mut LabMachine, message: &FromAccessory) -> LabStep {
        lab.handle(LabEvent::RangingReceived {
            reader: reader(),
            bytes: message.encode(),
        })
    }

    /// Takes the lab as far as [`Ranging::Asked`].
    fn asked(lab: &mut LabMachine, ranger: Ranger) -> Vec<LabEffect> {
        let step = lab.handle(LabEvent::RangingAvailable { reader: reader() });
        assert_eq!(
            step.effects,
            [LabEffect::PrepareRanging { reader: reader() }]
        );
        lab.handle(LabEvent::RangingPrepared {
            reader: reader(),
            ranger,
        })
        .effects
    }

    #[test]
    fn an_android_phone_picks_the_session_and_tells_the_accessory() {
        let mut lab = connected();
        assert_eq!(
            asked(&mut lab, android()),
            [LabEffect::WriteRanging {
                reader: reader(),
                bytes: FromPhone::InitializeAndroid.encode(),
            }]
        );

        let step = received(&mut lab, &FromAccessory::Initialized(accessory()));
        let config = PhoneConfig {
            session: SESSION,
            address: PHONE,
        };
        assert_eq!(
            step.effects,
            [
                LabEffect::StartFiraRanging {
                    reader: reader(),
                    session: FiraSession {
                        id: SESSION,
                        channel: Channel::new(9),
                        preamble: Preamble::new(10),
                        peer: ACCESSORY,
                        key: KEY,
                    },
                },
                LabEffect::WriteRanging {
                    reader: reader(),
                    bytes: FromPhone::ConfigureAndStart(config.encode()).encode(),
                },
            ]
        );
        assert_eq!(step.view.readers[0].ranging, Ranging::Starting);

        assert_eq!(received(&mut lab, &FromAccessory::Started).effects, NOTHING);
        let distance = Distance::from_centimetres(142);
        let step = lab.handle(LabEvent::Ranged {
            reader: reader(),
            distance,
        });
        assert_eq!(step.view.readers[0].ranging, Ranging::Measuring);
        assert_eq!(step.view.readers[0].distance, Some(distance));
    }

    #[test]
    fn an_iphone_passes_both_blocks_of_bytes_along() {
        let mut lab = connected();
        assert_eq!(
            asked(&mut lab, Ranger::Apple),
            [LabEffect::WriteRanging {
                reader: reader(),
                bytes: FromPhone::InitializeApple.encode(),
            }]
        );

        let step = received(&mut lab, &FromAccessory::Initialized(vec![5; 37]));
        assert_eq!(
            step.effects,
            [LabEffect::StartAppleRanging {
                reader: reader(),
                accessory: vec![5; 37],
            }]
        );

        let step = lab.handle(LabEvent::RangingConfigured {
            reader: reader(),
            bytes: vec![6; 30],
        });
        assert_eq!(
            step.effects,
            [LabEffect::WriteRanging {
                reader: reader(),
                bytes: FromPhone::ConfigureAndStart(vec![6; 30]).encode(),
            }]
        );
    }

    #[test]
    fn without_the_radio_nothing_is_asked() {
        let mut lab = scanning();
        lab.handle(LabEvent::UwbChanged {
            radio: Radio::Unsupported,
        });
        lab.handle(LabEvent::TriggerChosen {
            trigger: Trigger::Held,
        });
        seen(&mut lab, -70);
        lab.handle(LabEvent::ReaderConnected { reader: reader() });
        let step = lab.handle(LabEvent::RangingAvailable { reader: reader() });
        assert_eq!(step.effects, NOTHING);
        assert_eq!(step.view.readers[0].ranging, Ranging::Off);
    }

    #[test]
    fn accessory_data_that_is_too_short_ends_it() {
        let mut lab = connected();
        asked(&mut lab, android());
        let step = received(&mut lab, &FromAccessory::Initialized(vec![1, 2, 3]));
        assert_eq!(step.effects, [LabEffect::StopRanging { reader: reader() }]);
        assert_eq!(step.view.readers[0].ranging, Ranging::Refused);
    }

    fn measuring() -> LabMachine {
        let mut lab = connected();
        asked(&mut lab, android());
        received(&mut lab, &FromAccessory::Initialized(accessory()));
        lab.handle(LabEvent::Ranged {
            reader: reader(),
            distance: Distance::from_centimetres(80),
        });
        lab
    }

    #[test]
    fn losing_the_connection_stops_ranging() {
        let mut lab = measuring();
        let step = lab.handle(LabEvent::ReaderDropped { reader: reader() });
        assert_eq!(step.effects, [LabEffect::StopRanging { reader: reader() }]);
        assert_eq!(step.view.readers[0].ranging, Ranging::Off);
        assert_eq!(step.view.readers[0].distance, None);
    }

    #[test]
    fn the_accessory_stopping_stops_the_platform() {
        let mut lab = measuring();
        let step = received(&mut lab, &FromAccessory::Stopped);
        assert_eq!(step.effects, [LabEffect::StopRanging { reader: reader() }]);
        assert_eq!(step.view.readers[0].ranging, Ranging::Off);
        assert_eq!(step.view.readers[0].distance, None);
    }

    #[test]
    fn the_platform_giving_up_tells_the_reader() {
        let mut lab = measuring();
        let step = lab.handle(LabEvent::RangingEnded {
            reader: reader(),
            reason: "the peer went quiet".to_owned(),
        });
        assert_eq!(
            step.effects,
            [LabEffect::WriteRanging {
                reader: reader(),
                bytes: FromPhone::Stop.encode(),
            }]
        );
        // A distance that arrives late changes nothing.
        let step = lab.handle(LabEvent::Ranged {
            reader: reader(),
            distance: Distance::from_centimetres(10),
        });
        assert_eq!(step.view.readers[0].distance, None);
    }
}
