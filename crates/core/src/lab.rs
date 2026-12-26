//! The wireless lab: the phone's side of the lab protocol, as a state machine.
//!
//! The shell owns the radios and the sensors and reports what they see; this decides what to do
//! about it. Over Bluetooth the phone is the one that scans and connects, and a reader is the one
//! that advertises. Over NFC the phone plays a contactless card.
//!
//! Contract with the shell beyond the effects themselves: while a reader is connected, the shell
//! reads its signal strength about once a second and reports it with [`LabEvent::RssiRead`];
//! and [`LabEvent::ReaderConnected`] means connected, services found, and notifications enabled
//! on the challenge and verdict characteristics.
//!
//! Ultra-wideband ranging rides on a Bluetooth connection. A shell that finds the ranging
//! characteristic on a connected reader enables its notifications too and reports
//! [`LabEvent::RangingAvailable`]. From there the lab asks for what it needs one step at a time,
//! and a shell with no such radio never has to answer: it reports [`Radio::Unsupported`] once
//! and is asked for nothing.

use lab_protocol::{
    Credential, DEFAULT_PASSPHRASE, Verdict,
    apdu::{self, Understood},
    hex,
    ranging::{ADDRESS_LEN, FromPhone, FromReader, Phone},
};

/// How many readers the phone stays connected to at once in [`Trigger::Held`].
pub const MAX_HELD: usize = 8;
/// The smoothed signal strength, in dBm, from which a reader counts as within a hand's reach.
pub const NEAR_RSSI: i16 = -50;
/// How far the quick average must lead or trail the slow one, in dB, to call it a trend.
pub const TREND_DB: i16 = 3;
/// Acceleration without gravity, in g, above which the phone counts as moving.
pub const MOVING_ACCELERATION: f32 = 0.15;
/// Rotation, in radians per second, above which the phone counts as moving.
pub const MOVING_ROTATION: f32 = 0.5;
/// How many lines the log keeps.
pub const LOG_LINES: usize = 100;

/// Whether a radio can be used right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Enum)]
pub enum Radio {
    /// Nothing has been reported yet.
    #[default]
    Unknown,
    /// The device has no such radio, or the platform does not let this app use it.
    Unsupported,
    /// The person has not allowed it.
    Unauthorized,
    /// Switched off.
    Off,
    /// Ready.
    On,
}

/// What makes the phone connect to a reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Enum)]
pub enum Trigger {
    /// A tap in the app, on one reader. The phone leaves once it has its verdict.
    #[default]
    Manual,
    /// Being in range. The phone connects to every reader it sees and stays, so that a reader
    /// can challenge it the moment someone touches the reader.
    Held,
    /// Being close, like a card. The phone connects once a reader's signal is strong, and
    /// leaves once it has its verdict.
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
    /// Asked the shell to connect.
    Connecting,
    /// Connected and waiting for a challenge.
    Connected,
    /// Answered a challenge and waiting for the verdict.
    Answered,
}

/// What kind of ultra-wideband ranging the platform does.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum Ranger {
    /// Any radio that follows the `FiRa` consortium's specifications, as Android phones do. The
    /// address is the two bytes this phone will answer on in the next session.
    Fira { address: Vec<u8> },
    /// Apple's own protocol, which only a reader whose firmware implements it can join.
    Apple,
}

/// Where ranging with one reader stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Enum)]
pub enum Ranging {
    /// Not asked for: the reader or the phone has no such radio, or nothing has happened yet.
    #[default]
    Off,
    /// The phone has said what it can do, and waits for the reader's side of the session.
    Asked,
    /// The session is agreed and the platform has been told to range; no distance yet.
    Starting,
    /// Distances are arriving.
    Measuring,
    /// The reader said no, or the platform gave up.
    Refused,
}

/// A `FiRa` session for the platform to join as the answering side: two-way ranging with one
/// peer, a static scrambled timestamp sequence, and the platform's frequent update rate.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FiraSession {
    pub id: u32,
    pub channel: u8,
    pub preamble: u8,
    /// The reader's two-byte address.
    pub peer: Vec<u8>,
    /// Eight bytes: a vendor identifier, then an initialisation vector.
    pub key: Vec<u8>,
}

/// Everything that can happen to the lab.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum LabEvent {
    /// The person switched scanning.
    ScanSwitched { on: bool },
    /// The person chose what makes the phone connect.
    TriggerChosen { trigger: Trigger },
    /// The person tapped a reader to authenticate with it.
    AuthenticateTapped { reader: String },
    /// The person asked to leave a reader.
    DisconnectTapped { reader: String },
    /// The person entered the passphrase the credential is derived from.
    PassphraseEntered { passphrase: String },
    /// The person switched to, or back from, a credential a reader should refuse.
    ForgedSwitched { on: bool },
    /// The person switched whether [`Trigger::Near`] also needs the phone to be moving.
    MotionGateSwitched { on: bool },
    /// The person switched card emulation.
    CardSwitched { on: bool },
    /// The person cleared the log.
    LogCleared,

    /// Bluetooth became available or stopped being so.
    BluetoothChanged { radio: Radio },
    /// A reader's advertisement was heard.
    ReaderSeen {
        reader: String,
        name: Option<String>,
        rssi: i16,
    },
    /// A reader is connected and ready to challenge.
    ReaderConnected { reader: String },
    /// Connecting to a reader failed.
    ConnectFailed { reader: String, reason: String },
    /// A reader's connection ended.
    ReaderDropped { reader: String },
    /// The signal strength of a connected reader.
    RssiRead { reader: String, rssi: i16 },
    /// A reader sent a challenge.
    ChallengeReceived { reader: String, bytes: Vec<u8> },
    /// A reader sent its verdict.
    VerdictReceived { reader: String, bytes: Vec<u8> },

    /// Ultra-wideband ranging became available or stopped being so.
    UwbChanged { radio: Radio },
    /// A connected reader has the ranging characteristic, and its notifications are enabled.
    RangingAvailable { reader: String },
    /// The platform's answer to [`LabEffect::PrepareRanging`].
    RangingPrepared { reader: String, ranger: Ranger },
    /// A reader sent a ranging message.
    RangingReceived { reader: String, bytes: Vec<u8> },
    /// The platform's answer to [`LabEffect::StartAppleRanging`]: what the reader's firmware
    /// needs to join the session.
    RangingConfigured { reader: String, bytes: Vec<u8> },
    /// A distance to a reader, in centimetres.
    Ranged { reader: String, centimetres: u32 },
    /// Ranging with a reader ended, or never started; the reason is for the log.
    RangingEnded { reader: String, reason: String },

    /// NFC card emulation became available or stopped being so.
    NfcChanged { radio: Radio },
    /// An NFC reader sent a command frame.
    CommandReceived { bytes: Vec<u8> },
    /// The NFC reader's field is gone.
    FieldLost,

    /// A reading from the motion sensors: acceleration without gravity in g, rotation in rad/s.
    Moved { acceleration: f32, rotation: f32 },
}

/// Everything the lab asks the shell to do.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum LabEffect {
    /// Scan for the lab's Bluetooth service, reporting every advertisement heard.
    StartScan,
    StopScan,
    /// Connect, find the service, and enable its notifications.
    Connect {
        reader: String,
    },
    Disconnect {
        reader: String,
    },
    /// Write to the response characteristic.
    WriteResponse {
        reader: String,
        bytes: Vec<u8>,
    },
    /// Get ready to range with a reader and say how: [`LabEvent::RangingPrepared`].
    PrepareRanging {
        reader: String,
    },
    /// Write to the ranging characteristic.
    WriteRanging {
        reader: String,
        bytes: Vec<u8>,
    },
    /// Join a session and report distances with [`LabEvent::Ranged`].
    StartFiraRanging {
        reader: String,
        session: FiraSession,
    },
    /// Start a session from an accessory's configuration data, report what the accessory needs
    /// with [`LabEvent::RangingConfigured`], then distances with [`LabEvent::Ranged`].
    StartAppleRanging {
        reader: String,
        accessory: Vec<u8>,
    },
    StopRanging {
        reader: String,
    },
    /// Start reporting motion, a few times a second.
    StartMotion,
    StopMotion,
    /// Start answering NFC readers as a card.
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
    pub reader: String,
    pub name: String,
    /// The last signal strength heard, in dBm.
    pub rssi: i16,
    /// The quick average of it.
    pub smoothed: i16,
    pub trend: Trend,
    pub link: Link,
    /// The last verdict this reader gave, in words.
    pub verdict: Option<String>,
    pub ranging: Ranging,
    /// The last distance measured, in centimetres, while [`Ranging::Measuring`].
    pub distance: Option<u32>,
}

/// Everything the lab's screen shows. Its switches are switches, hence the booleans.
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
    /// How many NFC commands have been answered since the card was switched on.
    pub card_commands: u32,
    /// The credential's identifier, in hexadecimal.
    pub credential: String,
    pub forged: bool,
    pub motion_gate: bool,
    pub moving: bool,
    pub acceleration: f32,
    pub rotation: f32,
    pub granted: u32,
    pub refused: u32,
    /// What happened, oldest first.
    pub log: Vec<String>,
}

/// What handling one event produced.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LabStep {
    pub view: LabView,
    pub effects: Vec<LabEffect>,
}

#[derive(Debug, Clone)]
struct Reader {
    id: String,
    name: String,
    rssi: i16,
    /// Averages scaled by 16, so that integer arithmetic keeps the fractions.
    quick: i32,
    slow: i32,
    link: Link,
    verdict: Option<Verdict>,
    ranging: Ranging,
    distance: Option<u32>,
}

impl Reader {
    fn new(id: String, name: Option<String>, rssi: i16) -> Self {
        Self {
            name: name.unwrap_or_else(|| "(unnamed)".to_owned()),
            id,
            rssi,
            quick: i32::from(rssi) * 16,
            slow: i32::from(rssi) * 16,
            link: Link::Seen,
            verdict: None,
            ranging: Ranging::Off,
            distance: None,
        }
    }

    /// Whether the platform has been asked for anything that it should now be told to drop.
    fn ranges(&self) -> bool {
        matches!(
            self.ranging,
            Ranging::Asked | Ranging::Starting | Ranging::Measuring
        )
    }

    fn hear(&mut self, rssi: i16) {
        self.rssi = rssi;
        let scaled = i32::from(rssi) * 16;
        // A half and an eighth: the quick one follows a hand, the slow one a walk.
        self.quick += (scaled - self.quick) / 2;
        self.slow += (scaled - self.slow) / 8;
    }

    fn smoothed(&self) -> i16 {
        i16::try_from(self.quick / 16).unwrap_or(i16::MIN)
    }

    fn trend(&self) -> Trend {
        let lead = (self.quick - self.slow) / 16;
        if lead >= i32::from(TREND_DB) {
            Trend::Approaching
        } else if lead <= -i32::from(TREND_DB) {
            Trend::Leaving
        } else {
            Trend::Steady
        }
    }

    fn linked(&self) -> bool {
        self.link != Link::Seen
    }
}

/// The lab's state.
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
    acceleration: f32,
    rotation: f32,
    granted: u32,
    refused: u32,
    log: Vec<String>,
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
            credential: Credential::from_passphrase(DEFAULT_PASSPHRASE),
            forged: false,
            motion_gate: false,
            moving: false,
            acceleration: 0.0,
            rotation: 0.0,
            granted: 0,
            refused: 0,
            log: Vec::new(),
        }
    }
}

impl LabMachine {
    /// What to show right now.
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
                    name: reader.name.clone(),
                    rssi: reader.rssi,
                    smoothed: reader.smoothed(),
                    trend: reader.trend(),
                    link: reader.link,
                    verdict: reader.verdict.map(|verdict| verdict.describe().to_owned()),
                    ranging: reader.ranging,
                    distance: reader.distance,
                })
                .collect(),
            uwb: self.uwb,
            nfc: self.nfc,
            card_on: self.card_on,
            card_commands: self.card_commands,
            credential: hex(&self.credential.id),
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

    /// Applies `event`.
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

    fn reader(&mut self, id: &str) -> Option<&mut Reader> {
        self.readers.iter_mut().find(|reader| reader.id == id)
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

    /// Whether the trigger says to connect to a reader that is only seen so far.
    fn wants(&self, reader: &Reader) -> bool {
        match self.trigger {
            Trigger::Manual => false,
            Trigger::Held => self.readers.iter().filter(|other| other.linked()).count() < MAX_HELD,
            Trigger::Near => reader.smoothed() >= NEAR_RSSI && (!self.motion_gate || self.moving),
        }
    }

    fn connect(&mut self, id: &str, why: &str) -> Vec<LabEffect> {
        let Some(reader) = self.reader(id) else {
            return Vec::new();
        };
        reader.link = Link::Connecting;
        let name = reader.name.clone();
        self.say(format!("{name}: connecting ({why})"));
        vec![LabEffect::Connect {
            reader: id.to_owned(),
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
                self.say("scanning");
                vec![LabEffect::StartScan, LabEffect::StartMotion]
            }
            LabEvent::ScanSwitched { on: false } => {
                if !self.scanning {
                    return Vec::new();
                }
                self.scanning = false;
                // What is connected stays; what was only heard is forgotten.
                self.readers.retain(Reader::linked);
                self.say("scan stopped");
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
                if self.reader(&reader).is_some_and(|reader| reader.linked()) {
                    vec![LabEffect::Disconnect { reader }]
                } else {
                    Vec::new()
                }
            }
            LabEvent::PassphraseEntered { passphrase } => {
                self.credential = Credential::from_passphrase(&passphrase);
                self.say(format!("credential {}", hex(&self.credential.id)));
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

            LabEvent::BluetoothChanged { radio } => {
                // Shells report whenever they look, not only when something changed.
                if radio == self.bluetooth {
                    return Vec::new();
                }
                self.bluetooth = radio;
                self.say(format!("Bluetooth is {radio:?}"));
                if radio == Radio::On || !self.scanning {
                    return Vec::new();
                }
                // The radio went away under a scan: nothing is connected any more.
                self.scanning = false;
                self.readers.clear();
                vec![LabEffect::StopMotion]
            }
            LabEvent::ReaderSeen { reader, name, rssi } => {
                if !self.scanning {
                    return Vec::new();
                }
                if let Some(known) = self.reader(&reader) {
                    known.hear(rssi);
                    if let Some(name) = name {
                        known.name = name;
                    }
                } else {
                    self.readers.push(Reader::new(reader.clone(), name, rssi));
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
                    let name = known.name.clone();
                    self.say(format!("{name}: connected, waiting for a challenge"));
                }
                Vec::new()
            }
            LabEvent::ConnectFailed { reader, reason } => {
                if let Some(known) = self.reader(&reader) {
                    known.link = Link::Seen;
                    let name = known.name.clone();
                    self.say(format!("{name}: could not connect: {reason}"));
                }
                Vec::new()
            }
            LabEvent::ReaderDropped { reader } => {
                let mut effects = Vec::new();
                if let Some(known) = self.reader(&reader) {
                    known.link = Link::Seen;
                    // Ranging rode on this connection; without it the reader stops answering.
                    if known.ranges() {
                        effects.push(LabEffect::StopRanging {
                            reader: reader.clone(),
                        });
                    }
                    known.ranging = Ranging::Off;
                    known.distance = None;
                    let name = known.name.clone();
                    self.say(format!("{name}: disconnected"));
                }
                if !self.scanning {
                    self.readers.retain(Reader::linked);
                }
                effects
            }
            LabEvent::RssiRead { reader, rssi } => {
                if let Some(known) = self.reader(&reader) {
                    known.hear(rssi);
                }
                Vec::new()
            }
            LabEvent::ChallengeReceived { reader, bytes } => {
                let credential = self.presented();
                let Some(known) = self.reader(&reader) else {
                    return Vec::new();
                };
                let name = known.name.clone();
                let Some(response) = credential.respond(&bytes) else {
                    self.say(format!(
                        "{name}: a challenge of {} bytes, ignored",
                        bytes.len()
                    ));
                    return Vec::new();
                };
                known.link = Link::Answered;
                self.say(format!("{name}: challenge {} answered", hex(&bytes)));
                vec![LabEffect::WriteResponse {
                    reader,
                    bytes: response.to_vec(),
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
                let name = known.name.clone();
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
                    // The platform has already lost whatever it was doing.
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
                let name = known.name.clone();
                let phone = match ranger {
                    Ranger::Apple => Phone::Apple,
                    Ranger::Fira { address } => {
                        let Ok(address) = <[u8; ADDRESS_LEN]>::try_from(address.as_slice()) else {
                            known.ranging = Ranging::Refused;
                            self.say(format!(
                                "{name}: ranging needs a {ADDRESS_LEN}-byte address, got {}",
                                address.len()
                            ));
                            return vec![LabEffect::StopRanging { reader }];
                        };
                        Phone::Fira { address }
                    }
                };
                self.say(format!("{name}: asked to range"));
                vec![LabEffect::WriteRanging {
                    reader,
                    bytes: FromPhone::Hello(phone).encode(),
                }]
            }
            LabEvent::RangingReceived { reader, bytes } => {
                let Some(known) = self.reader(&reader) else {
                    return Vec::new();
                };
                if known.ranging != Ranging::Asked {
                    return Vec::new();
                }
                let name = known.name.clone();
                match FromReader::decode(&bytes) {
                    Ok(FromReader::Offer(session)) => {
                        known.ranging = Ranging::Starting;
                        self.say(format!(
                            "{name}: ranging session {:08x} on channel {}",
                            session.id, session.channel
                        ));
                        vec![LabEffect::StartFiraRanging {
                            reader,
                            session: FiraSession {
                                id: session.id,
                                channel: session.channel,
                                preamble: session.preamble,
                                peer: session.reader.to_vec(),
                                key: session.key.to_vec(),
                            },
                        }]
                    }
                    Ok(FromReader::Accessory(accessory)) => {
                        known.ranging = Ranging::Starting;
                        self.say(format!("{name}: accessory data, {} bytes", accessory.len()));
                        vec![LabEffect::StartAppleRanging { reader, accessory }]
                    }
                    Ok(FromReader::Refused(refusal)) => {
                        known.ranging = Ranging::Refused;
                        self.say(format!("{name}: no ranging: {}", refusal.describe()));
                        vec![LabEffect::StopRanging { reader }]
                    }
                    Err(_) => {
                        self.say(format!(
                            "{name}: a ranging message of {} bytes, ignored",
                            bytes.len()
                        ));
                        Vec::new()
                    }
                }
            }
            LabEvent::RangingConfigured { reader, bytes } => {
                if self
                    .reader(&reader)
                    .is_some_and(|known| known.ranging == Ranging::Starting)
                {
                    vec![LabEffect::WriteRanging {
                        reader,
                        bytes: FromPhone::Shareable(bytes).encode(),
                    }]
                } else {
                    Vec::new()
                }
            }
            LabEvent::Ranged {
                reader,
                centimetres,
            } => {
                let Some(known) = self.reader(&reader) else {
                    return Vec::new();
                };
                match known.ranging {
                    Ranging::Starting => {
                        known.ranging = Ranging::Measuring;
                        known.distance = Some(centimetres);
                        let name = known.name.clone();
                        self.say(format!("{name}: ranging, {centimetres} cm"));
                    }
                    Ranging::Measuring => known.distance = Some(centimetres),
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
                }
                Vec::new()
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
    use lab_protocol::CHALLENGE_LEN;

    const READER: &str = "AA:BB";
    const NOTHING: [LabEffect; 0] = [];
    const NOBODY: [ReaderView; 0] = [];
    const SILENCE: [String; 0] = [];

    fn scanning() -> LabMachine {
        let mut lab = LabMachine::default();
        lab.handle(LabEvent::BluetoothChanged { radio: Radio::On });
        let step = lab.handle(LabEvent::ScanSwitched { on: true });
        assert_eq!(step.effects, [LabEffect::StartScan, LabEffect::StartMotion]);
        lab
    }

    fn seen(lab: &mut LabMachine, rssi: i16) -> Vec<LabEffect> {
        lab.handle(LabEvent::ReaderSeen {
            reader: READER.to_owned(),
            name: Some("Door".to_owned()),
            rssi,
        })
        .effects
    }

    fn connect() -> Vec<LabEffect> {
        vec![LabEffect::Connect {
            reader: READER.to_owned(),
        }]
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

        let step = lab.handle(LabEvent::AuthenticateTapped {
            reader: READER.to_owned(),
        });
        assert_eq!(step.effects, connect());
        assert_eq!(step.view.readers[0].link, Link::Connecting);

        lab.handle(LabEvent::ReaderConnected {
            reader: READER.to_owned(),
        });
        let challenge = vec![5; CHALLENGE_LEN];
        let step = lab.handle(LabEvent::ChallengeReceived {
            reader: READER.to_owned(),
            bytes: challenge.clone(),
        });
        let [LabEffect::WriteResponse { bytes, .. }] = step.effects.as_slice() else {
            panic!("expected one response, got {:?}", step.effects);
        };
        let verdict = Credential::from_passphrase(DEFAULT_PASSPHRASE).judge(&challenge, bytes);
        assert_eq!(verdict, Verdict::Granted);
        assert_eq!(step.view.readers[0].link, Link::Answered);

        let step = lab.handle(LabEvent::VerdictReceived {
            reader: READER.to_owned(),
            bytes: vec![verdict.to_byte()],
        });
        assert_eq!(
            step.effects,
            [LabEffect::Disconnect {
                reader: READER.to_owned()
            }]
        );
        assert_eq!(step.view.granted, 1);
        assert_eq!(step.view.readers[0].verdict.as_deref(), Some("granted"));
    }

    #[test]
    fn a_forged_key_answers_but_would_be_refused() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        lab.handle(LabEvent::ForgedSwitched { on: true });
        lab.handle(LabEvent::ReaderConnected {
            reader: READER.to_owned(),
        });
        let challenge = vec![5; CHALLENGE_LEN];
        let step = lab.handle(LabEvent::ChallengeReceived {
            reader: READER.to_owned(),
            bytes: challenge.clone(),
        });
        let [LabEffect::WriteResponse { bytes, .. }] = step.effects.as_slice() else {
            panic!("expected one response");
        };
        let verdict = Credential::from_passphrase(DEFAULT_PASSPHRASE).judge(&challenge, bytes);
        assert_eq!(verdict, Verdict::BadProof);

        let step = lab.handle(LabEvent::VerdictReceived {
            reader: READER.to_owned(),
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

        lab.handle(LabEvent::ReaderConnected {
            reader: READER.to_owned(),
        });
        let step = lab.handle(LabEvent::VerdictReceived {
            reader: READER.to_owned(),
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
                    reader: format!("reader-{index}"),
                    name: None,
                    rssi: -60,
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
            acceleration: 0.4,
            rotation: 0.0,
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
    fn stopping_the_scan_keeps_what_is_connected() {
        let mut lab = scanning();
        seen(&mut lab, -70);
        lab.handle(LabEvent::ReaderSeen {
            reader: "other".to_owned(),
            name: None,
            rssi: -70,
        });
        lab.handle(LabEvent::AuthenticateTapped {
            reader: READER.to_owned(),
        });
        let step = lab.handle(LabEvent::ScanSwitched { on: false });
        assert_eq!(step.effects, [LabEffect::StopScan, LabEffect::StopMotion]);
        assert_eq!(step.view.readers.len(), 1);

        let step = lab.handle(LabEvent::ReaderDropped {
            reader: READER.to_owned(),
        });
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
    fn the_card_answers_a_whole_exchange() {
        let mut lab = LabMachine::default();
        let refused = lab.handle(LabEvent::CardSwitched { on: true });
        assert_eq!(refused.effects, NOTHING);
        lab.handle(LabEvent::NfcChanged { radio: Radio::On });
        let step = lab.handle(LabEvent::CardSwitched { on: true });
        assert_eq!(step.effects, [LabEffect::StartCard]);

        let reader = Credential::from_passphrase(DEFAULT_PASSPHRASE);
        let nonce = [4; CHALLENGE_LEN];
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
    fn a_passphrase_changes_the_credential() {
        let mut lab = LabMachine::default();
        let before = lab.view().credential;
        let step = lab.handle(LabEvent::PassphraseEntered {
            passphrase: "another".to_owned(),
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
        lab.handle(LabEvent::ReaderConnected {
            reader: READER.to_owned(),
        });
        lab
    }

    fn offer() -> lab_protocol::ranging::Session {
        lab_protocol::ranging::Session {
            id: 7,
            channel: lab_protocol::ranging::CHANNEL,
            preamble: lab_protocol::ranging::PREAMBLE,
            reader: [0xAA, 0xBB],
            key: [1, 2, 3, 4, 5, 6, 7, 8],
        }
    }

    /// Takes a lab as far as having asked the reader to range.
    fn asked(lab: &mut LabMachine, ranger: Ranger) -> Vec<LabEffect> {
        let step = lab.handle(LabEvent::RangingAvailable {
            reader: READER.to_owned(),
        });
        assert_eq!(
            step.effects,
            [LabEffect::PrepareRanging {
                reader: READER.to_owned()
            }]
        );
        lab.handle(LabEvent::RangingPrepared {
            reader: READER.to_owned(),
            ranger,
        })
        .effects
    }

    #[test]
    fn a_fira_phone_joins_the_session_it_is_offered() {
        let mut lab = connected();
        let hello = asked(
            &mut lab,
            Ranger::Fira {
                address: vec![0x12, 0x34],
            },
        );
        assert_eq!(
            hello,
            [LabEffect::WriteRanging {
                reader: READER.to_owned(),
                bytes: FromPhone::Hello(Phone::Fira {
                    address: [0x12, 0x34]
                })
                .encode(),
            }]
        );

        let step = lab.handle(LabEvent::RangingReceived {
            reader: READER.to_owned(),
            bytes: FromReader::Offer(offer()).encode(),
        });
        assert_eq!(
            step.effects,
            [LabEffect::StartFiraRanging {
                reader: READER.to_owned(),
                session: FiraSession {
                    id: 7,
                    channel: 9,
                    preamble: 9,
                    peer: vec![0xAA, 0xBB],
                    key: vec![1, 2, 3, 4, 5, 6, 7, 8],
                },
            }]
        );
        assert_eq!(step.view.readers[0].ranging, Ranging::Starting);
        assert_eq!(step.view.readers[0].distance, None);

        let step = lab.handle(LabEvent::Ranged {
            reader: READER.to_owned(),
            centimetres: 142,
        });
        assert_eq!(step.view.readers[0].ranging, Ranging::Measuring);
        assert_eq!(step.view.readers[0].distance, Some(142));
    }

    #[test]
    fn an_iphone_passes_both_blocks_of_bytes_along() {
        let mut lab = connected();
        let hello = asked(&mut lab, Ranger::Apple);
        assert_eq!(
            hello,
            [LabEffect::WriteRanging {
                reader: READER.to_owned(),
                bytes: FromPhone::Hello(Phone::Apple).encode(),
            }]
        );

        let step = lab.handle(LabEvent::RangingReceived {
            reader: READER.to_owned(),
            bytes: FromReader::Accessory(vec![5; 48]).encode(),
        });
        assert_eq!(
            step.effects,
            [LabEffect::StartAppleRanging {
                reader: READER.to_owned(),
                accessory: vec![5; 48],
            }]
        );

        let step = lab.handle(LabEvent::RangingConfigured {
            reader: READER.to_owned(),
            bytes: vec![6; 30],
        });
        assert_eq!(
            step.effects,
            [LabEffect::WriteRanging {
                reader: READER.to_owned(),
                bytes: FromPhone::Shareable(vec![6; 30]).encode(),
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
        lab.handle(LabEvent::ReaderConnected {
            reader: READER.to_owned(),
        });
        let step = lab.handle(LabEvent::RangingAvailable {
            reader: READER.to_owned(),
        });
        assert_eq!(step.effects, NOTHING);
        assert_eq!(step.view.readers[0].ranging, Ranging::Off);
    }

    #[test]
    fn a_refusal_is_shown_and_the_platform_let_go() {
        let mut lab = connected();
        asked(&mut lab, Ranger::Apple);
        let step = lab.handle(LabEvent::RangingReceived {
            reader: READER.to_owned(),
            bytes: FromReader::Refused(lab_protocol::ranging::Refusal::WrongKind).encode(),
        });
        assert_eq!(
            step.effects,
            [LabEffect::StopRanging {
                reader: READER.to_owned()
            }]
        );
        assert_eq!(step.view.readers[0].ranging, Ranging::Refused);
        assert!(step.view.log.last().unwrap().contains("this kind of phone"));
    }

    #[test]
    fn an_address_of_the_wrong_length_ends_it() {
        let mut lab = connected();
        let effects = asked(
            &mut lab,
            Ranger::Fira {
                address: vec![1, 2, 3, 4, 5, 6, 7, 8],
            },
        );
        assert_eq!(
            effects,
            [LabEffect::StopRanging {
                reader: READER.to_owned()
            }]
        );
        assert_eq!(lab.view().readers[0].ranging, Ranging::Refused);
    }

    #[test]
    fn losing_the_connection_stops_ranging() {
        let mut lab = connected();
        asked(
            &mut lab,
            Ranger::Fira {
                address: vec![1, 2],
            },
        );
        lab.handle(LabEvent::RangingReceived {
            reader: READER.to_owned(),
            bytes: FromReader::Offer(offer()).encode(),
        });
        lab.handle(LabEvent::Ranged {
            reader: READER.to_owned(),
            centimetres: 80,
        });
        let step = lab.handle(LabEvent::ReaderDropped {
            reader: READER.to_owned(),
        });
        assert_eq!(
            step.effects,
            [LabEffect::StopRanging {
                reader: READER.to_owned()
            }]
        );
        assert_eq!(step.view.readers[0].ranging, Ranging::Off);
        assert_eq!(step.view.readers[0].distance, None);
    }

    #[test]
    fn the_platform_giving_up_tells_the_reader() {
        let mut lab = connected();
        asked(
            &mut lab,
            Ranger::Fira {
                address: vec![1, 2],
            },
        );
        lab.handle(LabEvent::RangingReceived {
            reader: READER.to_owned(),
            bytes: FromReader::Offer(offer()).encode(),
        });
        let step = lab.handle(LabEvent::RangingEnded {
            reader: READER.to_owned(),
            reason: "the peer went quiet".to_owned(),
        });
        assert_eq!(
            step.effects,
            [LabEffect::WriteRanging {
                reader: READER.to_owned(),
                bytes: FromPhone::Stop.encode(),
            }]
        );
        // A distance that arrives late changes nothing.
        let step = lab.handle(LabEvent::Ranged {
            reader: READER.to_owned(),
            centimetres: 10,
        });
        assert_eq!(step.view.readers[0].distance, None);
    }
}
