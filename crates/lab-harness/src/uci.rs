//! An ultra-wideband board on a serial port, told what to do over the `FiRa` consortium's command
//! interface.
//!
//! Boards that ship with firmware for this interface take the same packets, whoever made them:
//! a four-byte header, then a payload. The harness opens one session at a time, as the side that
//! controls the session and starts each round, and reads the distance out of every report.
//!
//! The session's parameters are the ones Android's two-way ranging profile for one peer uses,
//! and their encoding follows a published example of a development board ranging with an
//! Android phone. None of this has been run against a board.

use std::{
    io::ErrorKind,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use lab_protocol::ranging::{ADDRESS_LEN, INTERVAL_MS, SLOT_RSTU, SLOTS_PER_ROUND, Session};
use serialport::SerialPort;

use crate::ranger::{RangeOrder, RangeReport, Ranger};

const BAUD: u32 = 115_200;
/// How long a read waits before the pump looks for orders instead.
const TURN: Duration = Duration::from_millis(20);
/// How long the board has to answer a command.
const ANSWER: Duration = Duration::from_secs(2);

/// The kinds of packet, in the top three bits of the first byte.
const COMMAND: u8 = 1;
const RESPONSE: u8 = 2;
const NOTIFICATION: u8 = 3;

/// The groups of commands, and the commands used from each.
const CORE: u8 = 0x00;
const CORE_RESET: u8 = 0x00;
const SESSION: u8 = 0x01;
const SESSION_INIT: u8 = 0x00;
const SESSION_DEINIT: u8 = 0x01;
const SESSION_SET_CONFIG: u8 = 0x03;
const RANGE: u8 = 0x02;
const RANGE_START: u8 = 0x00;
const RANGE_STOP: u8 = 0x01;

const STATUS_OK: u8 = 0x00;

/// One packet, without its header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub kind: u8,
    pub group: u8,
    pub opcode: u8,
    pub payload: Vec<u8>,
}

/// A command, ready to write.
///
/// # Panics
///
/// When the payload is longer than a packet carries, which no command here comes near.
#[must_use]
pub fn command(group: u8, opcode: u8, payload: &[u8]) -> Vec<u8> {
    let length = u8::try_from(payload.len()).expect("a command's payload fits one packet");
    let mut out = vec![(COMMAND << 5) | group, opcode, 0, length];
    out.extend_from_slice(payload);
    out
}

/// Takes one whole packet off the front of `buffer`, if one has fully arrived.
pub fn take(buffer: &mut Vec<u8>) -> Option<Packet> {
    let [first, opcode, low, high, ..] = buffer.as_slice() else {
        return None;
    };
    let kind = first >> 5;
    // Data packets have a two-byte length; everything this program asks for has one.
    let length = if kind == 0 {
        usize::from(*low) | usize::from(*high) << 8
    } else {
        usize::from(*high)
    };
    if buffer.len() < 4 + length {
        return None;
    }
    let packet = Packet {
        kind,
        group: first & 0x0F,
        opcode: opcode & 0x3F,
        payload: buffer[4..4 + length].to_vec(),
    };
    buffer.drain(..4 + length);
    Some(packet)
}

/// The payload that configures `session` on the board, for ranging with `peer`.
///
/// Addresses and key material go out in the order the phone holds them: the phone and the
/// board then agree, which is the only thing that matters about their byte order.
#[must_use]
pub fn configuration(handle: u32, session: &Session, peer: [u8; ADDRESS_LEN]) -> Vec<u8> {
    let slot = SLOT_RSTU.to_le_bytes();
    let interval = INTERVAL_MS.to_le_bytes();
    let (vendor, vector) = session.key.split_at(2);
    let parameters: [(u8, &[u8]); 20] = [
        // The reader controls the session,
        (0x00, &[1]),
        // and starts each round.
        (0x11, &[1]),
        // Two-way ranging, twice over, with the result sent back in a later message.
        (0x01, &[2]),
        // A static scrambled timestamp sequence.
        (0x02, &[0]),
        // One phone.
        (0x03, &[0]),
        (0x04, &[session.channel]),
        (0x05, &[1]),
        (0x06, &session.reader),
        (0x07, &peer),
        (0x08, &slot),
        (0x09, &interval),
        // A frame that carries the sequence and no payload.
        (0x12, &[3]),
        (0x14, &[session.preamble]),
        (0x15, &[2]),
        (0x1B, &[SLOTS_PER_ROUND]),
        // Rounds are scheduled by time.
        (0x22, &[1]),
        (0x27, vendor),
        (0x28, vector),
        // Channel hopping, as Android's profile has it.
        (0x2C, &[1]),
        // Report the time of flight.
        (0x2E, &[1]),
    ];
    let mut out = handle.to_le_bytes().to_vec();
    out.push(u8::try_from(parameters.len()).unwrap_or(u8::MAX));
    for (tag, value) in parameters {
        out.push(tag);
        out.push(u8::try_from(value.len()).unwrap_or(u8::MAX));
        out.extend_from_slice(value);
    }
    out
}

/// What a ranging report says about its first measurement: a distance in centimetres, or the
/// status the round failed with. `None` when the report holds no measurement.
#[must_use]
pub fn measurement(payload: &[u8]) -> Option<Result<u16, u8>> {
    // Four bytes of sequence, four of session, a reserved byte, four of interval, the kind of
    // measurement, a reserved byte, the address size, eight reserved bytes, then how many
    // measurements follow.
    const ADDRESS_SIZE: usize = 15;
    const COUNT: usize = 24;
    let count = *payload.get(COUNT)?;
    let short = *payload.get(ADDRESS_SIZE)? == 0;
    if count == 0 || !short {
        return None;
    }
    // Each measurement: the peer's address, a status, a line-of-sight flag, the distance.
    let rest = payload.get(COUNT + 1 + ADDRESS_LEN..)?;
    let [status, _line_of_sight, low, high, ..] = rest else {
        return None;
    };
    Some(if *status == STATUS_OK {
        Ok(u16::from_le_bytes([*low, *high]))
    } else {
        Err(*status)
    })
}

/// The board, on its port.
pub struct Board {
    port: String,
    orders: Sender<RangeOrder>,
    reports: Receiver<Result<RangeReport, String>>,
}

impl Board {
    /// Opens the board at `port` and resets it.
    ///
    /// # Errors
    ///
    /// When the port cannot be opened or the board does not answer the reset.
    pub fn open(port: &str) -> Result<Self, String> {
        let serial = serialport::new(port, BAUD)
            .timeout(TURN)
            .open()
            .map_err(|error| format!("{port}: {error}"))?;
        let mut line = Line {
            serial,
            buffer: Vec::new(),
        };
        line.ask(CORE, CORE_RESET, &[0], &mut |_| {})
            .map_err(|reason| {
                format!("{port}: {reason}. Is it running command-interface firmware?")
            })?;

        let (orders, incoming) = mpsc::channel();
        let (outgoing, reports) = mpsc::channel();
        thread::spawn(move || pump(line, &incoming, &outgoing));
        Ok(Self {
            port: port.to_owned(),
            orders,
            reports,
        })
    }
}

impl Ranger for Board {
    fn name(&self) -> String {
        format!("board on {}", self.port)
    }

    fn send(&mut self, order: &RangeOrder) -> Result<(), String> {
        self.orders
            .send(order.clone())
            .map_err(|_| "the board is gone".to_owned())
    }

    fn poll(&mut self) -> Result<Vec<RangeReport>, String> {
        let mut out = Vec::new();
        loop {
            match self.reports.try_recv() {
                Ok(Ok(report)) => out.push(report),
                Ok(Err(reason)) => return Err(reason),
                Err(TryRecvError::Empty) => return Ok(out),
                Err(TryRecvError::Disconnected) => return Err("the board is gone".to_owned()),
            }
        }
    }
}

/// The port and what has been read from it but not yet made into packets.
struct Line {
    serial: Box<dyn SerialPort>,
    buffer: Vec<u8>,
}

impl Line {
    /// Reads whatever arrives within one turn.
    fn fill(&mut self) -> Result<(), String> {
        let mut chunk = [0; 256];
        match self.serial.read(&mut chunk) {
            Ok(count) => {
                self.buffer.extend_from_slice(&chunk[..count]);
                Ok(())
            }
            Err(error) if error.kind() == ErrorKind::TimedOut => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Sends a command and waits for its response, handing any notification that arrives in
    /// between to `notified`. Returns the response's payload after its status byte.
    fn ask(
        &mut self,
        group: u8,
        opcode: u8,
        payload: &[u8],
        notified: &mut dyn FnMut(Packet),
    ) -> Result<Vec<u8>, String> {
        self.serial
            .write_all(&command(group, opcode, payload))
            .and_then(|()| self.serial.flush())
            .map_err(|error| error.to_string())?;
        let deadline = Instant::now() + ANSWER;
        while Instant::now() < deadline {
            while let Some(packet) = take(&mut self.buffer) {
                if packet.kind != RESPONSE {
                    notified(packet);
                    continue;
                }
                if (packet.group, packet.opcode) != (group, opcode) {
                    continue;
                }
                return match packet.payload.split_first() {
                    Some((&STATUS_OK, rest)) => Ok(rest.to_vec()),
                    Some((status, _)) => Err(format!(
                        "command {group:#04x}/{opcode:#04x} was refused with status {status:#04x}"
                    )),
                    None => Err(format!(
                        "command {group:#04x}/{opcode:#04x}: an empty response"
                    )),
                };
            }
            self.fill()?;
        }
        Err(format!("command {group:#04x}/{opcode:#04x}: no answer"))
    }
}

fn report(packet: &Packet) -> Option<RangeReport> {
    if (packet.kind, packet.group, packet.opcode) != (NOTIFICATION, RANGE, RANGE_START) {
        return None;
    }
    match measurement(&packet.payload)? {
        Ok(centimetres) => Some(RangeReport::Distance(centimetres)),
        Err(_) => Some(RangeReport::Missed),
    }
}

/// Opens, configures and starts a session. Returns the handle the board knows it by.
fn start(
    line: &mut Line,
    session: &Session,
    peer: [u8; ADDRESS_LEN],
    notified: &mut dyn FnMut(Packet),
) -> Result<u32, String> {
    let mut opening = session.id.to_le_bytes().to_vec();
    // A ranging session, as opposed to one that also carries data.
    opening.push(0);
    let opened = line.ask(SESSION, SESSION_INIT, &opening, notified)?;
    // Newer firmware answers with a handle of its own; older firmware goes by the identifier.
    let handle = <[u8; 4]>::try_from(opened.as_slice()).map_or(session.id, u32::from_le_bytes);
    line.ask(
        SESSION,
        SESSION_SET_CONFIG,
        &configuration(handle, session, peer),
        notified,
    )?;
    line.ask(RANGE, RANGE_START, &handle.to_le_bytes(), notified)?;
    Ok(handle)
}

/// Owns the port: carries out the reader's orders, and passes on what the board measures.
fn pump(
    mut line: Line,
    orders: &Receiver<RangeOrder>,
    reports: &Sender<Result<RangeReport, String>>,
) {
    let mut handle: Option<u32> = None;
    loop {
        let mut measured = Vec::new();
        let mut notified = |packet: Packet| measured.extend(report(&packet));
        match orders.try_recv() {
            Ok(RangeOrder::Start { session, peer }) => {
                if let Some(old) = handle.take() {
                    // Whatever was running is over either way.
                    let _ = line.ask(RANGE, RANGE_STOP, &old.to_le_bytes(), &mut notified);
                    let _ = line.ask(SESSION, SESSION_DEINIT, &old.to_le_bytes(), &mut notified);
                }
                match start(&mut line, &session, peer, &mut notified) {
                    Ok(started) => handle = Some(started),
                    Err(reason) => measured.push(RangeReport::Failed(reason)),
                }
            }
            Ok(RangeOrder::Stop) => {
                if let Some(old) = handle.take() {
                    let _ = line.ask(RANGE, RANGE_STOP, &old.to_le_bytes(), &mut notified);
                    let _ = line.ask(SESSION, SESSION_DEINIT, &old.to_le_bytes(), &mut notified);
                }
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => return,
        }
        if let Err(reason) = line.fill() {
            let _ = reports.send(Err(reason));
            return;
        }
        while let Some(packet) = take(&mut line.buffer) {
            measured.extend(report(&packet));
        }
        for one in measured {
            if reports.send(Ok(one)).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_protocol::ranging::{CHANNEL, PREAMBLE};

    fn session() -> Session {
        Session {
            id: 42,
            channel: CHANNEL,
            preamble: PREAMBLE,
            reader: [0x00, 0x01],
            key: [0x08, 0x07, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06],
        }
    }

    /// A ranging report with one measurement, as the board sends it.
    fn ranged(status: u8, centimetres: u16) -> Vec<u8> {
        let mut payload = vec![0; 24];
        // One measurement of the two-way kind, from a short address.
        payload[13] = 1;
        payload.push(1);
        payload.extend_from_slice(&[0x12, 0x34, status, 0]);
        payload.extend_from_slice(&centimetres.to_le_bytes());
        payload.extend_from_slice(&[0; 25]);
        payload
    }

    #[test]
    fn a_command_has_its_kind_group_and_length_in_the_header() {
        assert_eq!(
            command(SESSION, SESSION_INIT, &[42, 0, 0, 0, 0]),
            [0x21, 0x00, 0x00, 0x05, 42, 0, 0, 0, 0]
        );
        assert_eq!(command(RANGE, RANGE_STOP, &[]), [0x22, 0x01, 0x00, 0x00]);
    }

    #[test]
    fn packets_come_off_a_stream_one_at_a_time() {
        // A response, then a notification that has only half arrived.
        let mut buffer = vec![0x41, 0x00, 0x00, 0x01, 0x00, 0x62, 0x00, 0x00, 0x03, 0xAA];
        assert_eq!(
            take(&mut buffer),
            Some(Packet {
                kind: RESPONSE,
                group: SESSION,
                opcode: SESSION_INIT,
                payload: vec![0x00],
            })
        );
        assert_eq!(take(&mut buffer), None);
        buffer.extend_from_slice(&[0xBB, 0xCC]);
        assert_eq!(
            take(&mut buffer),
            Some(Packet {
                kind: NOTIFICATION,
                group: RANGE,
                opcode: RANGE_START,
                payload: vec![0xAA, 0xBB, 0xCC],
            })
        );
        assert_eq!(buffer, [0u8; 0]);
    }

    #[test]
    fn the_configuration_names_both_ends_and_the_key() {
        let payload = configuration(42, &session(), [0x12, 0x34]);
        assert_eq!(payload[..4], 42u32.to_le_bytes());
        assert_eq!(payload[4], 20);

        // Walk the list the way the board would, and collect it.
        let mut found = std::collections::BTreeMap::new();
        let mut rest = &payload[5..];
        while let [tag, length, tail @ ..] = rest {
            let (value, after) = tail.split_at(usize::from(*length));
            found.insert(*tag, value.to_vec());
            rest = after;
        }
        assert_eq!(found.len(), 20);
        assert_eq!(found[&0x06], [0x00, 0x01]);
        assert_eq!(found[&0x07], [0x12, 0x34]);
        assert_eq!(found[&0x04], [CHANNEL]);
        assert_eq!(found[&0x14], [PREAMBLE]);
        assert_eq!(found[&0x08], 2400u16.to_le_bytes());
        assert_eq!(found[&0x09], 120u32.to_le_bytes());
        assert_eq!(found[&0x27], [0x08, 0x07]);
        assert_eq!(found[&0x28], [0x01, 0x02, 0x03, 0x04, 0x05, 0x06]);
    }

    #[test]
    fn a_report_gives_its_distance_or_its_failure() {
        assert_eq!(measurement(&ranged(STATUS_OK, 137)), Some(Ok(137)));
        assert_eq!(measurement(&ranged(0x21, 0)), Some(Err(0x21)));
        // No measurement at all, and a report cut short.
        let mut none = ranged(STATUS_OK, 1);
        none[24] = 0;
        assert_eq!(measurement(&none), None);
        assert_eq!(measurement(&[0; 10]), None);
    }

    #[test]
    fn only_ranging_reports_become_distances() {
        let ranging = Packet {
            kind: NOTIFICATION,
            group: RANGE,
            opcode: RANGE_START,
            payload: ranged(STATUS_OK, 95),
        };
        assert_eq!(report(&ranging), Some(RangeReport::Distance(95)));
        let missed = Packet {
            payload: ranged(0x21, 0),
            ..ranging.clone()
        };
        assert_eq!(report(&missed), Some(RangeReport::Missed));
        let status = Packet {
            group: SESSION,
            opcode: 0x02,
            ..ranging
        };
        assert_eq!(report(&status), None);
    }
}
