//! The harness's ways of reaching a radio bridge.
//!
//! [`Simulated`] is a phone that lives in this program, so that the reader and the screen can be
//! tried with no hardware at all. [`Device`] is the real thing: the bridge app on the device,
//! reached over USB through the device's own remote-control protocol.

use std::{
    collections::VecDeque,
    io::ErrorKind,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use flipper_rpc::proto::{
    Main,
    app::{DataExchangeRequest, StartRequest},
    main::Content,
};
use lab_protocol::{
    Credential, DEFAULT_PASSPHRASE, apdu,
    bridge::{FromBridge, ToBridge, VERSION},
    ranging::{FromPhone, Phone as RangingPhone},
};
use prost::Message;
use serialport::SerialPort;

use crate::reader::{Heard, Phone, Tell};

/// Something that carries instructions to a bridge and reports back.
pub trait Bridge {
    /// What to call it on screen.
    fn name(&self) -> String;

    /// Sends an instruction.
    ///
    /// # Errors
    ///
    /// When the bridge can no longer be reached; the text says why.
    fn send(&mut self, tell: &Tell) -> Result<(), String>;

    /// Whatever the bridge has reported since the last call, without waiting.
    ///
    /// # Errors
    ///
    /// When the bridge can no longer be reached; the text says why.
    fn poll(&mut self) -> Result<Vec<Heard>, String>;
}

/// Two phones inside this program, answering the way the app's core would: the first enrolled,
/// the second presenting a forged key. Only the first also plays an NFC card.
pub struct Simulated {
    phones: [Credential; 2],
    reports: VecDeque<Heard>,
}

impl Default for Simulated {
    fn default() -> Self {
        let enrolled = Credential::from_passphrase(DEFAULT_PASSPHRASE);
        Self {
            phones: [enrolled.clone(), enrolled.forged()],
            reports: VecDeque::new(),
        }
    }
}

impl Simulated {
    fn say(&mut self, phone: Phone, report: FromBridge) {
        self.reports.push_back(Heard { phone, report });
    }
}

impl Bridge for Simulated {
    fn name(&self) -> String {
        "two simulated phones, no radio".to_owned()
    }

    fn send(&mut self, tell: &Tell) -> Result<(), String> {
        let phone = tell.phone;
        match &tell.instruction {
            ToBridge::Hello => self.say(0, FromBridge::Hello(VERSION)),
            ToBridge::BleAdvertise(true) => {
                for phone in [0, 1] {
                    self.say(phone, FromBridge::BleConnected);
                    self.say(phone, FromBridge::BleSubscribed);
                }
                // The first phone also has an ultra-wideband radio, and says so.
                let hello = FromPhone::Hello(RangingPhone::Fira {
                    address: [0x51, 0x4D],
                });
                self.say(0, FromBridge::BleRanging(hello.encode()));
            }
            ToBridge::BleChallenge(challenge) => {
                let response = self
                    .phones
                    .get(usize::from(phone))
                    .and_then(|credential| credential.respond(challenge));
                if let Some(response) = response {
                    self.say(phone, FromBridge::BleResponse(response.to_vec()));
                }
            }
            ToBridge::BleDisconnect => self.say(phone, FromBridge::BleDisconnected),
            ToBridge::NfcPoll(true) => {
                self.say(0, FromBridge::NfcCardFound(vec![0x04, 0x5A, 0x17, 0xC2]));
            }
            ToBridge::NfcExchange(command) => {
                let (answer, _) = apdu::answer(&self.phones[0], command);
                self.say(0, FromBridge::NfcAnswer(answer));
            }
            // The simulated phones stay connected after a verdict, have nothing to switch off,
            // and take whatever session they are offered.
            ToBridge::BleVerdict(_)
            | ToBridge::BleAdvertise(false)
            | ToBridge::BleRanging(_)
            | ToBridge::NfcPoll(false) => {}
        }
        Ok(())
    }

    fn poll(&mut self) -> Result<Vec<Heard>, String> {
        // One at a time, so that the screen shows each step of an exchange.
        Ok(self.reports.pop_front().into_iter().collect())
    }
}

/// Where the bridge app is installed on the device unless the command line says otherwise.
pub const DEFAULT_APP: &str = "/ext/apps/Tools/lab_bridge.fap";

const BAUD: u32 = 115_200;
const HANDSHAKE: Duration = Duration::from_secs(3);
/// How long a read waits before the pump looks for instructions to send instead.
const TURN: Duration = Duration::from_millis(20);
const MANUFACTURER: &str = "Flipper Devices Inc.";

/// The bridge app on the device, over USB.
pub struct Device {
    port: String,
    instructions: Sender<Vec<u8>>,
    reports: Receiver<Result<Vec<u8>, String>>,
}

impl Device {
    /// Opens the device at `port`, or the only one plugged in, and starts the bridge app on it.
    ///
    /// # Errors
    ///
    /// When no device is found, it cannot be opened, or it does not start a remote session.
    pub fn open(port: Option<String>, app: &str) -> Result<Self, String> {
        let port = match port {
            Some(port) => port,
            None => find()?,
        };
        let mut serial = serialport::new(&port, BAUD)
            .timeout(TURN)
            .open()
            .map_err(|error| format!("{port}: {error}"))?;

        // The device greets with a prompt; one command turns the line into a remote session.
        await_text(serial.as_mut(), b">: ")?;
        write(serial.as_mut(), b"start_rpc_session\r")?;
        await_text(serial.as_mut(), b"\n")?;

        let start = Content::AppStartRequest(StartRequest {
            name: app.to_owned(),
            // This word is how the device tells an app it is being driven remotely.
            args: "RPC".to_owned(),
        });
        write(serial.as_mut(), &frame(1, start))?;

        let (instructions, outgoing) = mpsc::channel();
        let (incoming, reports) = mpsc::channel();
        thread::spawn(move || pump(serial, &outgoing, &incoming));
        Ok(Self {
            port,
            instructions,
            reports,
        })
    }
}

impl Bridge for Device {
    fn name(&self) -> String {
        format!("device on {}", self.port)
    }

    fn send(&mut self, tell: &Tell) -> Result<(), String> {
        // The device holds one phone, so which phone goes unsaid.
        self.instructions
            .send(tell.instruction.encode())
            .map_err(|_| "the device is gone".to_owned())
    }

    fn poll(&mut self) -> Result<Vec<Heard>, String> {
        let mut out = Vec::new();
        loop {
            match self.reports.try_recv() {
                Ok(Ok(bytes)) => {
                    // A frame this program does not know is the bridge being newer; skip it.
                    if let Ok(report) = FromBridge::decode(&bytes) {
                        out.push(Heard { phone: 0, report });
                    }
                }
                Ok(Err(reason)) => return Err(reason),
                Err(TryRecvError::Empty) => return Ok(out),
                Err(TryRecvError::Disconnected) => return Err("the device is gone".to_owned()),
            }
        }
    }
}

fn find() -> Result<String, String> {
    let ports = serialport::available_ports().map_err(|error| error.to_string())?;
    let mut devices = ports.into_iter().filter_map(|port| match port.port_type {
        serialport::SerialPortType::UsbPort(usb)
            if usb.manufacturer.as_deref() == Some(MANUFACTURER) =>
        {
            Some(port.port_name)
        }
        _ => None,
    });
    match (devices.next(), devices.next()) {
        (Some(only), None) => Ok(only),
        (None, _) => {
            by_name().ok_or_else(|| "no device is found; name its port with --port".to_owned())
        }
        (Some(_), Some(_)) => {
            Err("more than one device is plugged in; pick one with --port".to_owned())
        }
    }
}

/// Linux names each serial device after its maker under this directory. The port listing above
/// is built without the system library that would tell it the maker, so this is where to look.
fn by_name() -> Option<String> {
    std::fs::read_dir("/dev/serial/by-id")
        .ok()?
        .filter_map(Result::ok)
        .find(|entry| entry.file_name().to_string_lossy().contains("Flipper"))
        .map(|entry| entry.path().to_string_lossy().into_owned())
}

fn write(serial: &mut dyn SerialPort, bytes: &[u8]) -> Result<(), String> {
    serial
        .write_all(bytes)
        .and_then(|()| serial.flush())
        .map_err(|error| error.to_string())
}

fn await_text(serial: &mut dyn SerialPort, text: &[u8]) -> Result<(), String> {
    let deadline = Instant::now() + HANDSHAKE;
    let mut seen = Vec::new();
    let mut byte = [0];
    while Instant::now() < deadline {
        match serial.read(&mut byte) {
            Ok(1) => {
                seen.push(byte[0]);
                if seen.ends_with(text) {
                    return Ok(());
                }
            }
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::TimedOut => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("the device did not answer; is another program holding its port?".to_owned())
}

/// One remote-control message, length first, as the device reads them.
fn frame(id: u32, content: Content) -> Vec<u8> {
    Main {
        command_id: id,
        command_status: 0,
        has_next: false,
        content: Some(content),
    }
    .encode_length_delimited_to_vec()
}

/// Takes one whole message off the front of `buffer`, if one has fully arrived.
fn take(buffer: &mut Vec<u8>) -> Option<Result<Main, String>> {
    let length = match prost::decode_length_delimiter(buffer.as_slice()) {
        Ok(length) => length,
        // A length is at most ten bytes; fewer than that may just be the rest still coming.
        Err(_) if buffer.len() < 10 => return None,
        Err(error) => return Some(Err(error.to_string())),
    };
    let header = prost::length_delimiter_len(length);
    let whole = header + length;
    if buffer.len() < whole {
        return None;
    }
    let message = Main::decode(&buffer[header..whole]).map_err(|error| error.to_string());
    buffer.drain(..whole);
    Some(message)
}

/// Owns the port: sends what the harness queues, and passes on what the bridge app says.
fn pump(
    mut serial: Box<dyn SerialPort>,
    outgoing: &Receiver<Vec<u8>>,
    incoming: &Sender<Result<Vec<u8>, String>>,
) {
    let mut buffer = Vec::new();
    let mut chunk = [0; 256];
    // The app start took the first identifier.
    let mut id = 1;
    loop {
        loop {
            match outgoing.try_recv() {
                Ok(data) => {
                    id += 1;
                    let content = Content::AppDataExchangeRequest(DataExchangeRequest { data });
                    if let Err(reason) = write(serial.as_mut(), &frame(id, content)) {
                        let _ = incoming.send(Err(reason));
                        return;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        match serial.read(&mut chunk) {
            Ok(count) => buffer.extend_from_slice(&chunk[..count]),
            Err(error) if error.kind() == ErrorKind::TimedOut => {}
            Err(error) => {
                let _ = incoming.send(Err(error.to_string()));
                return;
            }
        }
        while let Some(message) = take(&mut buffer) {
            let report = match message {
                Ok(Main {
                    content: Some(Content::AppDataExchangeRequest(exchange)),
                    ..
                }) => Ok(exchange.data),
                // The device acknowledges each request; only a refusal is worth passing on.
                Ok(Main {
                    command_status: 0, ..
                }) => continue,
                Ok(Main { command_status, .. }) => Err(format!(
                    "the device refused a request with status {command_status}; is the bridge app installed?"
                )),
                Err(reason) => Err(reason),
            };
            let failed = report.is_err();
            if incoming.send(report).is_err() || failed {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::{Ask, Reader};
    use lab_protocol::Verdict;

    fn exchange(data: &[u8]) -> Vec<u8> {
        frame(
            7,
            Content::AppDataExchangeRequest(DataExchangeRequest {
                data: data.to_vec(),
            }),
        )
    }

    #[test]
    fn messages_are_taken_whole_and_one_at_a_time() {
        let mut buffer = exchange(&[1, 2, 3]);
        buffer.extend(exchange(&[4]));
        let second_starts = exchange(&[1, 2, 3]).len();

        // Cut inside the first message: nothing yet.
        let mut partial = buffer[..second_starts - 1].to_vec();
        assert!(take(&mut partial).is_none());

        let first = take(&mut buffer).unwrap().unwrap();
        let Some(Content::AppDataExchangeRequest(first)) = first.content else {
            panic!("expected an exchange");
        };
        assert_eq!(first.data, [1, 2, 3]);
        let second = take(&mut buffer).unwrap().unwrap();
        let Some(Content::AppDataExchangeRequest(second)) = second.content else {
            panic!("expected an exchange");
        };
        assert_eq!(second.data, [4]);
        assert!(take(&mut buffer).is_none());
    }

    #[test]
    fn the_reader_and_the_simulated_phone_complete_both_exchanges() {
        let mut reader = Reader::default();
        let mut bridge = Simulated::default();
        let mut challenges = || [2; lab_protocol::CHALLENGE_LEN];

        let mut pending = reader.asked(Ask::ToggleAdvertising, &mut challenges);
        pending.extend(reader.asked(Ask::TogglePolling, &mut challenges));
        for _ in 0..30 {
            for tell in pending.drain(..) {
                bridge.send(&tell).unwrap();
            }
            for heard in bridge.poll().unwrap() {
                pending.extend(reader.heard(heard, &mut challenges));
            }
        }
        // The enrolled phone over both radios, and the forged one over Bluetooth.
        assert_eq!(reader.phones[&0].last, Some(Verdict::Granted));
        assert_eq!(reader.phones[&1].last, Some(Verdict::BadProof));
        assert_eq!(reader.last_nfc, Some(Verdict::Granted));
        assert_eq!((reader.granted, reader.refused), (2, 1));
    }
}
