//! A board with Bluetooth and an ultra-wideband radio as the bridge:
//! the sketch in `firmware/stella/lab_bridge`, over its USB serial port.
//!
//! The board's ranging library logs to the same port, so it carries
//! lines of text. One that starts with [`MARK`] is a bridge frame
//! in hexadecimal; any other is the board talking, for the log.
//!
//! The board has no NFC reader. [`Pair`] puts a second bridge
//! beside it for that.

use std::{
    io::{BufRead, BufReader, ErrorKind},
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
    time::Duration,
};

use lab_protocol::{
    bridge::{FromBridge, ToBridge},
    hex,
};
use serialport::SerialPort;

use crate::{
    link::Bridge,
    reader::{Heard, Phone, Tell},
};

pub const MARK: char = '@';

const BAUD: u32 = 115_200;
/// How long a read waits for the board.
const TURN: Duration = Duration::from_millis(20);

/// One line from the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Frame(Vec<u8>),
    Said(String),
}

/// A frame as a line for the board, its end included.
#[must_use]
pub fn written(frame: &[u8]) -> String {
    format!("{MARK}{}\n", hex(frame))
}

/// Reads a line from the board. An empty one is nothing.
#[must_use]
pub fn read(line: &str) -> Option<Line> {
    let line = line.trim_end_matches(['\r', '\n']);
    if line.is_empty() {
        return None;
    }
    let frame = line.strip_prefix(MARK).and_then(unhex);
    Some(frame.map_or_else(|| Line::Said(line.to_owned()), Line::Frame))
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

pub struct Stella {
    port: String,
    instructions: Sender<String>,
    lines: Receiver<Result<Line, String>>,
    said: Vec<String>,
    /// Why the port stopped working, once it has.
    gone: Option<String>,
}

impl Stella {
    /// # Errors
    ///
    /// When the port cannot be opened.
    pub fn open(port: &str) -> Result<Self, String> {
        let mut serial = serialport::new(port, BAUD)
            .timeout(TURN)
            .open()
            .map_err(|error| format!("{port}: {error}"))?;
        // The board sends nothing until this end says it is listening.
        serial
            .write_data_terminal_ready(true)
            .map_err(|error| format!("{port}: {error}"))?;
        Self::over(port, serial)
    }

    /// Runs over a port that is already open, and calls it `port`.
    ///
    /// # Errors
    ///
    /// When it cannot be shared between reading and writing.
    pub fn over(port: &str, serial: Box<dyn SerialPort>) -> Result<Self, String> {
        let reading = serial
            .try_clone()
            .map_err(|error| format!("{port}: {error}"))?;

        let (instructions, outgoing) = mpsc::channel();
        let (incoming, lines) = mpsc::channel();
        let failures = incoming.clone();
        thread::spawn(move || listen(reading, &incoming));
        thread::spawn(move || tell(serial, &outgoing, &failures));
        Ok(Self {
            port: port.to_owned(),
            instructions,
            lines,
            said: Vec::new(),
            gone: None,
        })
    }
}

fn listen(serial: Box<dyn SerialPort>, incoming: &Sender<Result<Line, String>>) {
    let mut serial = BufReader::new(serial);
    let mut bytes = Vec::new();
    loop {
        // A line may take several reads. What has come stays in `bytes`.
        match serial.read_until(b'\n', &mut bytes) {
            Ok(0) => {}
            Ok(_) if bytes.ends_with(b"\n") => {
                // Nothing promises that the library logs valid UTF-8.
                let line = read(&String::from_utf8_lossy(&bytes));
                bytes.clear();
                if let Some(line) = line
                    && incoming.send(Ok(line)).is_err()
                {
                    return;
                }
            }
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::TimedOut => {}
            Err(error) => {
                let _ = incoming.send(Err(error.to_string()));
                return;
            }
        }
    }
}

fn tell(
    mut serial: Box<dyn SerialPort>,
    outgoing: &Receiver<String>,
    failures: &Sender<Result<Line, String>>,
) {
    for line in outgoing {
        let sent = serial
            .write_all(line.as_bytes())
            .and_then(|()| serial.flush());
        if let Err(error) = sent {
            let _ = failures.send(Err(error.to_string()));
            return;
        }
    }
}

impl Bridge for Stella {
    fn name(&self) -> String {
        format!("board on {}, no NFC", self.port)
    }

    fn ranges(&self) -> bool {
        true
    }

    fn send(&mut self, tell: &Tell) -> Result<(), String> {
        if matches!(
            tell.instruction,
            ToBridge::NfcPoll(_) | ToBridge::NfcExchange(_)
        ) {
            return Err("this board has no NFC reader; --cards adds the device for it".to_owned());
        }
        // The board holds one phone, so `tell.phone` goes unsaid.
        self.instructions
            .send(written(&tell.instruction.encode()))
            .map_err(|_| "the board is gone".to_owned())
    }

    fn poll(&mut self) -> Result<Vec<Heard>, String> {
        if let Some(reason) = &self.gone {
            return Err(reason.clone());
        }
        let mut out = Vec::new();
        loop {
            match self.lines.try_recv() {
                Ok(Ok(Line::Frame(bytes))) => {
                    // A newer sketch may send frames unknown here.
                    if let Ok(report) = FromBridge::decode(&bytes) {
                        out.push(Heard {
                            phone: Phone::FIRST,
                            report,
                        });
                    }
                }
                Ok(Ok(Line::Said(line))) => self.said.push(line),
                Err(TryRecvError::Empty) => return Ok(out),
                // What it reported before it went still counts,
                // so the failure is for the calls after this one.
                Ok(Err(reason)) => {
                    self.gone = Some(reason);
                    return Ok(out);
                }
                Err(TryRecvError::Disconnected) => {
                    self.gone = Some("the board is gone".to_owned());
                    return Ok(out);
                }
            }
        }
    }

    fn said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }
}

struct Half {
    bridge: Box<dyn Bridge>,
    fault: Option<String>,
}

/// Two bridges as one: `radio` for Bluetooth and ranging, `cards` for NFC.
///
/// Either goes on without the other,
/// so polling returns a fault once and not on every call.
pub struct Pair {
    radio: Half,
    cards: Half,
    /// Reports that came in the same turn as a fault.
    waiting: Vec<Heard>,
}

impl Pair {
    #[must_use]
    pub fn new(radio: Box<dyn Bridge>, cards: Box<dyn Bridge>) -> Self {
        let half = |bridge| Half {
            bridge,
            fault: None,
        };
        Self {
            radio: half(radio),
            cards: half(cards),
            waiting: Vec::new(),
        }
    }
}

impl Bridge for Pair {
    fn name(&self) -> String {
        let radio = self.radio.bridge.name();
        format!(
            "{}; NFC: {}",
            radio.trim_end_matches(", no NFC"),
            self.cards.bridge.name()
        )
    }

    fn ranges(&self) -> bool {
        self.radio.bridge.ranges()
    }

    fn send(&mut self, tell: &Tell) -> Result<(), String> {
        let Self { radio, cards, .. } = self;
        match tell.instruction {
            ToBridge::NfcPoll(_) | ToBridge::NfcExchange(_) => cards.bridge.send(tell),
            ToBridge::Hello => {
                let greeted = radio.bridge.send(tell);
                cards.bridge.send(tell).and(greeted)
            }
            _ => radio.bridge.send(tell),
        }
    }

    fn poll(&mut self) -> Result<Vec<Heard>, String> {
        for half in [&mut self.radio, &mut self.cards] {
            match half.bridge.poll() {
                Ok(reports) => {
                    half.fault = None;
                    self.waiting.extend(reports);
                }
                Err(reason) if half.fault.as_ref() == Some(&reason) => {}
                Err(reason) => {
                    half.fault = Some(reason.clone());
                    return Err(reason);
                }
            }
        }
        Ok(std::mem::take(&mut self.waiting))
    }

    fn said(&mut self) -> Vec<String> {
        let mut out = self.radio.bridge.said();
        out.extend(self.cards.bridge.said());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::Simulated;
    use lab_protocol::{Challenge, bridge::VERSION, ranging::Distance};

    const RANGED: FromBridge = FromBridge::Ranged(Distance::from_centimetres(142));

    #[test]
    fn a_frame_survives_the_line() {
        let challenge = Challenge::new([0xA7; Challenge::LEN]);
        let frame = ToBridge::BleChallenge(challenge).encode();
        let line = written(&frame);
        assert!(line.starts_with("@11a7a7"));
        assert!(line.ends_with('\n'));
        assert_eq!(read(&line), Some(Line::Frame(frame)));
    }

    #[test]
    fn a_distance_is_read_off_the_line() {
        // 142 cm, low byte first.
        let Some(Line::Frame(frame)) = read("@948e00\r\n") else {
            panic!("expected a frame");
        };
        assert_eq!(FromBridge::decode(&frame), Ok(RANGED));
    }

    #[test]
    fn anything_else_is_the_board_talking() {
        for line in ["UWB init ok", "@", "@9", "@zz", "@94 8e", "@é1"] {
            assert_eq!(read(line), Some(Line::Said(line.to_owned())), "{line}");
        }
        assert_eq!(read("\r\n"), None);
    }

    /// A stand-in for the board, which answers as the sketch does
    /// and logs in between as the ranging library does.
    #[cfg(unix)]
    fn board(mut port: serialport::TTYPort, leave: &Receiver<()>) {
        use std::io::Write;

        let say = |port: &mut serialport::TTYPort, text: &str| {
            port.write_all(text.as_bytes()).unwrap();
            port.flush().unwrap();
        };
        let mut reading = BufReader::new(port.try_clone_native().unwrap());
        let mut line = String::new();
        loop {
            line.clear();
            match reading.read_line(&mut line) {
                Ok(0) => return,
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::TimedOut => continue,
                Err(_) => return,
            }
            match line.trim_end() {
                "@01" => say(&mut port, "\n@0101\n"),
                "@1001" => {
                    say(&mut port, "UWB stack ready\r\n\n@90\n\n@91\n");
                }
                challenge if challenge.starts_with("@11") => {
                    // In two pieces, further apart than one read waits.
                    say(&mut port, "\n@92aabb");
                    thread::sleep(TURN * 3);
                    say(&mut port, "ccdd\n");
                    // A log line cut off by a frame.
                    say(&mut port, "half a li\n@948e00\n");
                }
                "@13" => {
                    say(&mut port, "\n@93\n");
                    // Unplugged when the test says so, not before.
                    let _ = leave.recv();
                    return;
                }
                other => say(&mut port, &format!("what is {other}\n")),
            }
        }
    }

    /// Polls for `count` reports, for a few seconds at most.
    #[cfg(unix)]
    fn reports(bridge: &mut Stella, count: usize) -> Vec<FromBridge> {
        let mut out = Vec::new();
        for _ in 0..300 {
            out.extend(bridge.poll().unwrap().into_iter().map(|heard| heard.report));
            if out.len() >= count {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        out
    }

    #[cfg(unix)]
    #[test]
    fn the_bridge_talks_to_a_board_over_a_serial_port() {
        // Only the second end behaves like a serial port.
        let (mut theirs, ours) = serialport::TTYPort::pair().unwrap();
        let mut ours: Box<dyn SerialPort> = Box::new(ours);
        ours.set_timeout(TURN).unwrap();
        theirs.set_timeout(Duration::from_millis(100)).unwrap();
        let (leave, leaving) = mpsc::channel();
        let board = thread::spawn(move || board(theirs, &leaving));

        let mut bridge = Stella::over("a pseudo-terminal", ours).unwrap();
        let tell = |bridge: &mut Stella, instruction| {
            bridge
                .send(&Tell {
                    phone: Phone::FIRST,
                    instruction,
                })
                .unwrap();
        };

        tell(&mut bridge, ToBridge::Hello);
        assert_eq!(reports(&mut bridge, 1), [FromBridge::Hello(VERSION)]);

        tell(&mut bridge, ToBridge::BleAdvertise(true));
        assert_eq!(
            reports(&mut bridge, 2),
            [FromBridge::BleConnected, FromBridge::BleSubscribed]
        );
        assert_eq!(bridge.said(), ["UWB stack ready"]);

        tell(
            &mut bridge,
            ToBridge::BleChallenge(Challenge::new([3; Challenge::LEN])),
        );
        assert_eq!(
            reports(&mut bridge, 2),
            [
                FromBridge::BleResponse(vec![0xAA, 0xBB, 0xCC, 0xDD]),
                RANGED
            ]
        );
        assert_eq!(bridge.said(), ["half a li"]);

        assert!(
            bridge
                .send(&Tell {
                    phone: Phone::FIRST,
                    instruction: ToBridge::NfcPoll(true)
                })
                .is_err()
        );

        tell(&mut bridge, ToBridge::BleDisconnect);
        assert_eq!(reports(&mut bridge, 1), [FromBridge::BleDisconnected]);

        // As if unplugged.
        leave.send(()).unwrap();
        board.join().unwrap();
        let gone = (0..300).any(|_| {
            thread::sleep(Duration::from_millis(10));
            bridge.poll().is_err()
        });
        assert!(gone, "the bridge never noticed the board leaving");
    }

    /// A bridge that only records what it is sent.
    #[derive(Default)]
    struct Recorder(Vec<ToBridge>);

    impl Bridge for Recorder {
        fn name(&self) -> String {
            "recorder".to_owned()
        }

        fn send(&mut self, tell: &Tell) -> Result<(), String> {
            self.0.push(tell.instruction.clone());
            Ok(())
        }

        fn poll(&mut self) -> Result<Vec<Heard>, String> {
            Ok(self
                .0
                .drain(..)
                .filter(|instruction| matches!(instruction, ToBridge::NfcPoll(true)))
                .map(|_| Heard {
                    phone: Phone::FIRST,
                    report: FromBridge::NfcCardLost,
                })
                .collect())
        }
    }

    #[test]
    fn a_pair_sends_cards_one_way_and_the_rest_the_other() {
        let mut pair = Pair::new(
            Box::new(Simulated::default()),
            Box::new(Recorder::default()),
        );
        assert!(pair.ranges());
        for instruction in [ToBridge::NfcPoll(true), ToBridge::BleAdvertise(true)] {
            pair.send(&Tell {
                phone: Phone::FIRST,
                instruction,
            })
            .unwrap();
        }
        let heard: Vec<FromBridge> = pair
            .poll()
            .unwrap()
            .into_iter()
            .map(|heard| heard.report)
            .collect();
        // The card is the recorder's, not the simulated phone's.
        assert_eq!(heard, [FromBridge::BleConnected, FromBridge::NfcCardLost]);
    }

    struct Unplugged;

    impl Bridge for Unplugged {
        fn name(&self) -> String {
            "unplugged".to_owned()
        }

        fn send(&mut self, _: &Tell) -> Result<(), String> {
            Err("the device is gone".to_owned())
        }

        fn poll(&mut self) -> Result<Vec<Heard>, String> {
            Err("the device is gone".to_owned())
        }
    }

    #[test]
    fn a_pair_that_lost_one_half_goes_on_with_the_other() {
        let asked = |instruction| Tell {
            phone: Phone::FIRST,
            instruction,
        };

        let mut pair = Pair::new(Box::new(Simulated::default()), Box::new(Unplugged));
        pair.send(&asked(ToBridge::BleAdvertise(true))).unwrap();
        assert_eq!(pair.poll().unwrap_err(), "the device is gone");
        let heard = pair.poll().unwrap();
        assert!(
            heard
                .iter()
                .any(|heard| heard.report == FromBridge::BleConnected),
            "what came with the fault is not lost"
        );
        assert!(pair.poll().is_ok(), "the fault is not repeated");

        let mut pair = Pair::new(Box::new(Unplugged), Box::new(Recorder::default()));
        pair.send(&asked(ToBridge::NfcPoll(true))).unwrap();
        assert_eq!(pair.poll().unwrap_err(), "the device is gone");
        assert_eq!(pair.poll().unwrap().len(), 1);
    }
}
