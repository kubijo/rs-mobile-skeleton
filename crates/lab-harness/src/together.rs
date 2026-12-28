//! The app's lab and this program's reader, run against each other,
//! so that the two cannot pass their own tests and still disagree.
//!
//! The board in between is a model, written from its ranging library's
//! source. That the model is right is not something this can show.

use std::collections::VecDeque;

use lab_protocol::{
    Challenge, Passphrase, SignalStrength,
    bridge::{CardId, FromBridge, ToBridge},
    ranging::{self, Channel, Distance, Preamble, SessionId, ShortAddress},
};
use skeleton_core::{
    FiraSession, LabEffect, LabEvent, LabMachine, Radio, Ranger, Ranging, ReaderId, Trigger,
};

use crate::reader::{Ask, Heard, Phone, Reader, Tell};

const BOARD_ADDRESS: ShortAddress = ShortAddress::new([0x4C, 0x42]);
const PHONE_ADDRESS: ShortAddress = ShortAddress::new([0x12, 0x34]);
const SESSION: SessionId = SessionId::new(0x0A0B_0C0D);
/// What the board's library and iOS write for each other to read.
const ACCESSORY_DATA: [u8; 37] = [0x5A; 37];
const SHAREABLE_DATA: [u8; 30] = [0xA5; 30];

fn reader_id() -> ReaderId {
    ReaderId::new("AA:BB")
}

fn challenge() -> Challenge {
    Challenge::new([7; Challenge::LEN])
}

fn centimetres(centimetres: u16) -> Distance {
    Distance::from_centimetres(centimetres)
}

/// What the board's library reads out of an Android phone's session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BoardSession {
    id: SessionId,
    preamble: Preamble,
    channel: Channel,
    phone: ShortAddress,
}

/// The board's ranging library, as far as a phone can tell.
#[derive(Default)]
struct Board {
    session: Option<BoardSession>,
    /// What an iPhone sent.
    shareable: Option<Vec<u8>>,
    apple: bool,
    started: bool,
}

impl Board {
    /// Takes what the phone wrote and returns the notifications.
    fn written(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        match bytes {
            [0xA5] => {
                self.apple = false;
                // Sixteen bytes of versions and capabilities, then the address.
                let mut out = vec![0x01];
                out.extend_from_slice(&[0; 16]);
                out.extend_from_slice(BOARD_ADDRESS.as_bytes());
                vec![out]
            }
            [0x0A] => {
                self.apple = true;
                let mut out = vec![0x01];
                out.extend_from_slice(&ACCESSORY_DATA);
                vec![out]
            }
            [0x0B, data @ ..] if self.apple => {
                self.shareable = Some(data.to_vec());
                self.started = true;
                vec![vec![0x02]]
            }
            // The two ones are the profile and the role.
            [
                0x0B,
                _,
                _,
                _,
                _,
                a,
                b,
                c,
                d,
                preamble,
                channel,
                1,
                1,
                first,
                second,
            ] => {
                self.session = Some(BoardSession {
                    id: SessionId::new(u32::from_be_bytes([*a, *b, *c, *d])),
                    preamble: Preamble::new(*preamble),
                    channel: Channel::new(*channel),
                    phone: ShortAddress::new([*first, *second]),
                });
                self.started = true;
                vec![vec![0x02]]
            }
            [0x0C] => {
                self.started = false;
                vec![vec![0x03]]
            }
            other => panic!("the board cannot read {other:02x?}"),
        }
    }
}

/// A phone, a reader, and what carries their exchanges.
struct Bench {
    phone: LabMachine,
    reader: Reader,
    board: Option<Board>,
    ranger: Ranger,
    // What the phone's radio was started with, by its kind.
    fira: Option<FiraSession>,
    apple: Option<Vec<u8>>,
    connected: bool,
    card_on: bool,
    to_phone: VecDeque<LabEvent>,
    to_reader: VecDeque<FromBridge>,
}

impl Bench {
    fn new(board: bool) -> Self {
        let mut bench = Self {
            phone: LabMachine::default(),
            reader: Reader::new(board),
            board: board.then(Board::default),
            ranger: Ranger::Fira {
                address: PHONE_ADDRESS,
                session: SESSION,
            },
            fira: None,
            apple: None,
            connected: false,
            card_on: false,
            to_phone: VecDeque::new(),
            to_reader: VecDeque::new(),
        };
        for radio in [
            LabEvent::BluetoothChanged { radio: Radio::On },
            LabEvent::NfcChanged { radio: Radio::On },
            LabEvent::UwbChanged {
                radio: if board { Radio::On } else { Radio::Unsupported },
            },
        ] {
            bench.phone(radio);
        }
        bench
    }

    fn phone(&mut self, event: LabEvent) {
        self.to_phone.push_back(event);
        self.settle();
    }

    fn ask(&mut self, ask: Ask) {
        let tells = self.reader.asked(ask, &mut challenge);
        self.told(tells);
        self.settle();
    }

    fn bridge(&mut self, report: FromBridge) {
        self.to_reader.push_back(report);
        self.settle();
    }

    /// Carries on until both sides are quiet.
    fn settle(&mut self) {
        for _ in 0..200 {
            if let Some(event) = self.to_phone.pop_front() {
                for effect in self.phone.handle(event).effects {
                    self.performed(effect);
                }
            } else if let Some(report) = self.to_reader.pop_front() {
                let phone = Phone::FIRST;
                let tells = self.reader.heard(Heard { phone, report }, &mut challenge);
                self.told(tells);
            } else {
                return;
            }
        }
        panic!("the two sides never went quiet");
    }

    fn event(reader_event: impl FnOnce(ReaderId) -> LabEvent) -> LabEvent {
        reader_event(reader_id())
    }

    /// Does as the bridge would.
    fn told(&mut self, tells: Vec<Tell>) {
        for tell in tells {
            match tell.instruction {
                ToBridge::BleAdvertise(true) => self.to_phone.push_back(LabEvent::ReaderSeen {
                    reader: reader_id(),
                    name: Some("Door".to_owned()),
                    manufacturer: None,
                    rssi: SignalStrength::from_dbm(-70),
                }),
                ToBridge::BleChallenge(challenge) => {
                    assert!(self.connected, "a challenge with no phone connected");
                    self.to_phone
                        .push_back(Self::event(|reader| LabEvent::ChallengeReceived {
                            reader,
                            bytes: challenge.as_bytes().to_vec(),
                        }));
                }
                ToBridge::BleVerdict(verdict) => {
                    self.to_phone
                        .push_back(Self::event(|reader| LabEvent::VerdictReceived {
                            reader,
                            bytes: vec![verdict.to_byte()],
                        }));
                }
                ToBridge::BleDisconnect => self.part(),
                ToBridge::NfcPoll(true) if self.card_on => {
                    let card = CardId::new(vec![0x08, 1, 2, 3]);
                    self.to_reader.push_back(FromBridge::NfcCardFound(card));
                }
                ToBridge::Hello | ToBridge::BleAdvertise(false) | ToBridge::NfcPoll(_) => {}
                ToBridge::NfcExchange(bytes) => {
                    self.to_phone.push_back(LabEvent::CommandReceived { bytes });
                }
            }
        }
    }

    fn part(&mut self) {
        if !self.connected {
            return;
        }
        self.connected = false;
        if let Some(board) = &mut self.board {
            *board = Board::default();
        }
        self.to_phone
            .push_back(Self::event(|reader| LabEvent::ReaderDropped { reader }));
        self.to_reader.push_back(FromBridge::BleDisconnected);
    }

    /// Does as the phone's shell would.
    fn performed(&mut self, effect: LabEffect) {
        match effect {
            LabEffect::Connect { .. } => {
                self.connected = true;
                self.to_reader.push_back(FromBridge::BleConnected);
                self.to_reader.push_back(FromBridge::BleSubscribed);
                self.to_phone
                    .push_back(Self::event(|reader| LabEvent::ReaderConnected { reader }));
                if self.board.is_some() {
                    self.to_phone
                        .push_back(Self::event(|reader| LabEvent::RangingAvailable { reader }));
                }
            }
            LabEffect::Disconnect { .. } => self.part(),
            LabEffect::WriteResponse { bytes, .. } => {
                self.to_reader.push_back(FromBridge::BleResponse(bytes));
            }
            LabEffect::WriteSignal { bytes, .. } => {
                let [byte] = bytes[..] else {
                    panic!("{} bytes where the reader takes one", bytes.len());
                };
                let strength = SignalStrength::from_byte(byte).expect("the phone had a reading");
                self.to_reader
                    .push_back(FromBridge::SignalAtPhone(strength));
            }
            LabEffect::PrepareRanging { .. } => {
                let ranger = self.ranger.clone();
                self.to_phone
                    .push_back(Self::event(|reader| LabEvent::RangingPrepared {
                        reader,
                        ranger,
                    }));
            }
            LabEffect::WriteRanging { bytes, .. } => {
                // Twenty is the default. Only iOS asks for more.
                assert!(
                    self.ranger == Ranger::Apple || bytes.len() <= 20,
                    "{} bytes do not fit a write",
                    bytes.len()
                );
                let board = self
                    .board
                    .as_mut()
                    .expect("a write to a board that is not there");
                for bytes in board.written(&bytes) {
                    self.to_phone
                        .push_back(Self::event(|reader| LabEvent::RangingReceived {
                            reader,
                            bytes,
                        }));
                }
            }
            LabEffect::StartFiraRanging { session, .. } => self.fira = Some(session),
            LabEffect::StartAppleRanging { accessory, .. } => self.apple = Some(accessory),
            LabEffect::StopRanging { .. } => {
                self.fira = None;
                self.apple = None;
            }
            LabEffect::StartCard => self.card_on = true,
            LabEffect::StopCard => self.card_on = false,
            LabEffect::AnswerCommand { bytes } => {
                self.to_reader.push_back(FromBridge::NfcAnswer(bytes));
            }
            LabEffect::StartScan
            | LabEffect::StopScan
            | LabEffect::StartMotion
            | LabEffect::StopMotion => {}
        }
    }

    /// Whether the two radios would find each other.
    fn radios_agree(&self) -> bool {
        let (Some(phone), Some(board)) = (
            &self.fira,
            self.board.as_ref().and_then(|board| board.session),
        ) else {
            return false;
        };
        phone.id == board.id
            && phone.channel == board.channel
            && phone.preamble == board.preamble
            && phone.peer == BOARD_ADDRESS
            && board.phone == PHONE_ADDRESS
            && phone.key == ranging::KEY
    }

    fn measure(&mut self, distance: Distance) {
        self.to_phone
            .push_back(Self::event(|reader| LabEvent::Ranged { reader, distance }));
        self.bridge(FromBridge::Ranged(distance));
    }

    /// A phone that is scanning, and stays with any reader it finds.
    fn held(board: bool) -> Self {
        let mut bench = Self::new(board);
        bench.phone(LabEvent::TriggerChosen {
            trigger: Trigger::Held,
        });
        bench.phone(LabEvent::ScanSwitched { on: true });
        bench
    }
}

#[test]
fn a_held_phone_is_challenged_on_connecting_and_let_in() {
    let mut bench = Bench::held(false);
    bench.ask(Ask::ToggleAdvertising);

    assert_eq!((bench.reader.granted, bench.reader.refused), (1, 0));
    let view = bench.phone.view();
    assert_eq!(view.granted, 1);
    assert_eq!(view.readers[0].verdict.as_deref(), Some("granted"));
    // Held means it stays for the next touch.
    assert!(bench.connected);

    bench.ask(Ask::Challenge);
    assert_eq!(bench.reader.granted, 2);
    assert_eq!(bench.phone.view().granted, 2);
}

#[test]
fn a_held_phone_says_how_strongly_it_hears_the_reader() {
    let mut bench = Bench::held(true);
    bench.ask(Ask::ToggleAdvertising);
    bench.phone(LabEvent::RssiRead {
        reader: reader_id(),
        rssi: SignalStrength::from_dbm(-61),
    });
    bench.bridge(FromBridge::SignalAtReader(SignalStrength::from_dbm(-58)));

    let link = &bench.reader.phones[&Phone::FIRST];
    assert_eq!(link.signal_at_phone, Some(SignalStrength::from_dbm(-61)));
    assert_eq!(link.signal_at_reader, Some(SignalStrength::from_dbm(-58)));
}

#[test]
fn a_tap_gets_one_round_and_the_phone_leaves() {
    let mut bench = Bench::new(false);
    bench.phone(LabEvent::ScanSwitched { on: true });
    bench.ask(Ask::ToggleAdvertising);
    assert!(!bench.connected);

    bench.phone(LabEvent::AuthenticateTapped {
        reader: reader_id(),
    });
    assert_eq!(bench.reader.granted, 1);
    assert_eq!(bench.phone.view().granted, 1);
    assert!(!bench.connected);
}

#[test]
fn another_passphrase_or_a_forged_key_is_refused_on_both_sides() {
    let mut other = Bench::held(false);
    other.phone(LabEvent::PassphraseEntered {
        passphrase: Passphrase::new("not the one enrolled"),
    });
    other.ask(Ask::ToggleAdvertising);
    assert_eq!((other.reader.granted, other.reader.refused), (0, 1));
    assert_eq!(
        (other.phone.view().granted, other.phone.view().refused),
        (0, 1)
    );

    let mut forged = Bench::held(false);
    forged.phone(LabEvent::ForgedSwitched { on: true });
    forged.ask(Ask::ToggleAdvertising);
    assert_eq!((forged.reader.granted, forged.reader.refused), (0, 1));
    assert_eq!(forged.phone.view().refused, 1);

    // Enrolling the same passphrase on the reader lets the first phone in.
    other.ask(Ask::Enrol(Passphrase::new("not the one enrolled")));
    other.ask(Ask::Challenge);
    assert_eq!(other.reader.granted, 1);
}

#[test]
fn the_phone_as_a_card_is_read_and_let_in() {
    let mut bench = Bench::new(false);
    bench.phone(LabEvent::CardSwitched { on: true });
    assert!(bench.card_on);

    bench.ask(Ask::TogglePolling);
    assert_eq!((bench.reader.granted, bench.reader.refused), (1, 0));
    assert!(bench.phone.view().card_commands >= 2);
}

#[test]
fn an_android_phone_and_the_board_agree_on_a_session() {
    let mut bench = Bench::held(true);
    // Only coming close gets this phone challenged.
    bench.ask(Ask::ToggleAutomatic);
    bench.ask(Ask::ToggleApproach);
    bench.ask(Ask::ToggleAdvertising);

    assert!(bench.board.as_ref().unwrap().started);
    assert!(bench.radios_agree(), "{:?}", bench.fira);
    assert_eq!(bench.phone.view().readers[0].ranging, Ranging::Starting);
    assert_eq!(bench.reader.granted, 0);

    bench.measure(centimetres(320));
    let view = bench.phone.view();
    assert_eq!(view.readers[0].ranging, Ranging::Measuring);
    assert_eq!(view.readers[0].distance, Some(centimetres(320)));
    assert_eq!(bench.reader.distance, Some(centimetres(320)));
    assert_eq!(bench.reader.granted, 0);

    // At the door: the reader challenges on its own measurement, and the phone answers.
    bench.measure(centimetres(80));
    assert_eq!(bench.reader.granted, 1);
    assert_eq!(bench.phone.view().granted, 1);
    bench.measure(centimetres(60));
    assert_eq!(bench.reader.granted, 1);
}

#[test]
fn an_iphone_and_the_board_pass_each_other_their_blocks() {
    let mut bench = Bench::held(true);
    bench.ranger = Ranger::Apple;
    bench.ask(Ask::ToggleAdvertising);

    // The board's block reached the phone's radio whole.
    assert_eq!(bench.apple.as_deref(), Some(&ACCESSORY_DATA[..]));
    assert!(!bench.board.as_ref().unwrap().started);

    // iOS produces its own, and the board gets that whole.
    bench.phone(LabEvent::RangingConfigured {
        reader: reader_id(),
        bytes: SHAREABLE_DATA.to_vec(),
    });
    let board = bench.board.as_ref().unwrap();
    assert!(board.started);
    assert_eq!(board.shareable.as_deref(), Some(&SHAREABLE_DATA[..]));

    bench.measure(centimetres(150));
    assert_eq!(
        bench.phone.view().readers[0].distance,
        Some(centimetres(150))
    );
}

#[test]
fn dropping_the_phone_stops_both_radios() {
    let mut bench = Bench::held(true);
    bench.ask(Ask::ToggleAdvertising);
    bench.measure(centimetres(200));
    assert!(bench.fira.is_some());

    bench.ask(Ask::Drop);
    assert!(bench.fira.is_none(), "the phone's radio is still ranging");
    assert_eq!(bench.reader.ranging, None);
    assert_eq!(bench.reader.distance, None);
    let view = bench.phone.view();
    assert_eq!(view.readers[0].ranging, Ranging::Off);
    assert_eq!(view.readers[0].distance, None);
}

#[test]
fn the_phones_radio_giving_up_stops_the_board() {
    let mut bench = Bench::held(true);
    bench.ask(Ask::ToggleAdvertising);
    bench.measure(centimetres(200));

    bench.phone(LabEvent::RangingEnded {
        reader: reader_id(),
        reason: "the peer went quiet".to_owned(),
    });
    assert!(!bench.board.as_ref().unwrap().started);
    assert_eq!(bench.phone.view().readers[0].distance, None);

    // The board says so to the harness, which stops showing a distance.
    bench.bridge(FromBridge::RangingEnded);
    assert_eq!(bench.reader.distance, None);
    assert!(bench.connected);
}

#[test]
fn a_reader_without_the_radio_is_never_asked_to_range() {
    let mut bench = Bench::held(false);
    bench.ask(Ask::ToggleAdvertising);
    assert_eq!(bench.phone.view().readers[0].ranging, Ranging::Off);
    assert!(bench.fira.is_none());
}
