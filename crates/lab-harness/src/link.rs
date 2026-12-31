//! The harness's ways of reaching a radio bridge.
//!
//! [`Simulated`] needs no hardware. [`Device`] is the bridge app on the
//! device, over USB and the device's own remote-control protocol.

use std::{
    collections::{BTreeMap, VecDeque},
    io::ErrorKind,
    mem,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use flipper_rpc::proto::{
    CommandStatus, Main,
    app::{AppExitRequest, AppState, DataExchangeRequest, StartRequest},
    main::Content,
};
use lab_protocol::{
    Credential, SignalStrength, apdu,
    bridge::{CardId, FromBridge, ToBridge, VERSION},
    ranging::Distance,
};
use prost::Message;
use serialport::SerialPort;

use crate::reader::{Heard, Phone, Tell};

pub trait Bridge {
    /// What to call it on screen.
    fn name(&self) -> String;

    /// Whether it has an ultra-wideband radio, and so reports distances.
    fn ranges(&self) -> bool {
        false
    }

    /// # Errors
    ///
    /// When the bridge can no longer be reached, with the reason.
    fn send(&mut self, tell: &Tell) -> Result<(), String>;

    /// The reports since the last call, without waiting for more.
    ///
    /// # Errors
    ///
    /// When the bridge can no longer be reached, with the reason.
    fn poll(&mut self) -> Result<Vec<Heard>, String>;

    /// What the device has printed since the last call, reports aside.
    fn said(&mut self) -> Vec<String> {
        Vec::new()
    }
}

/// Two phones inside this program: one is enrolled,
/// and the other presents a forged key.
///
/// The first also plays an NFC card, and for as long as it is
/// connected it walks up to the reader and away again.
pub struct Simulated {
    phones: BTreeMap<Phone, Credential>,
    reports: VecDeque<Heard>,
    /// To the first phone, while it is connected.
    distance: Option<Distance>,
    closing: bool,
    /// Polls since the last step.
    idle: u8,
}

// The walk: where it turns around, how long a step is,
// and how many idle polls pass between steps.
const FAR: Distance = Distance::from_centimetres(400);
const NEAR: Distance = Distance::from_centimetres(20);
const STEP: Distance = Distance::from_centimetres(10);
const STEP_EVERY: u8 = 3;

const WALKER: Phone = Phone::FIRST;
const FORGER: Phone = WALKER.next();

impl Default for Simulated {
    fn default() -> Self {
        let enrolled = Credential::default();
        Self {
            phones: BTreeMap::from([(FORGER, enrolled.forged()), (WALKER, enrolled)]),
            reports: VecDeque::new(),
            distance: None,
            closing: true,
            idle: 0,
        }
    }
}

impl Simulated {
    fn say(&mut self, phone: Phone, report: FromBridge) {
        self.reports.push_back(Heard { phone, report });
    }

    /// Returns what the radios measure, once a step is taken.
    fn walk(&mut self) -> Vec<Heard> {
        let Some(distance) = self.distance else {
            return Vec::new();
        };
        self.idle += 1;
        if self.idle < STEP_EVERY {
            return Vec::new();
        }
        self.idle = 0;
        let next = if self.closing {
            distance.saturating_sub(STEP).max(NEAR)
        } else {
            distance.saturating_add(STEP).min(FAR)
        };
        if next == NEAR {
            self.closing = false;
        } else if next == FAR {
            self.closing = true;
        }
        self.distance = Some(next);
        let signal = signal_over(next);
        let measured = [
            FromBridge::Ranged(next),
            FromBridge::SignalAtReader(signal),
            FromBridge::SignalAtPhone(signal),
        ];
        let phone = WALKER;
        measured.map(|report| Heard { phone, report }).into()
    }
}

/// In open space, where twice as far is a quarter of the power.
fn signal_over(distance: Distance) -> SignalStrength {
    const AT_A_METRE: f32 = -50.0;
    let metres = f32::from(distance.centimetres()) / 100.0;
    #[allow(
        clippy::cast_possible_truncation,
        reason = "whole, and within the walk between -36 and -62"
    )]
    let dbm = (AT_A_METRE - 20.0 * metres.log10()).round() as i8;
    SignalStrength::from_dbm(dbm)
}

impl Bridge for Simulated {
    fn name(&self) -> String {
        "two simulated phones, no radio".to_owned()
    }

    fn ranges(&self) -> bool {
        true
    }

    fn send(&mut self, tell: &Tell) -> Result<(), String> {
        let phone = tell.phone;
        match &tell.instruction {
            ToBridge::Hello => self.say(Phone::FIRST, FromBridge::Hello(VERSION)),
            ToBridge::BleAdvertise(true) => {
                for phone in [WALKER, FORGER] {
                    self.say(phone, FromBridge::BleConnected);
                    self.say(phone, FromBridge::BleSubscribed);
                }
                self.distance = Some(FAR);
                self.closing = true;
            }
            ToBridge::BleChallenge(challenge) => {
                if let Some(credential) = self.phones.get(&phone) {
                    let response = credential.respond(challenge).as_bytes().to_vec();
                    self.say(phone, FromBridge::BleResponse(response));
                }
            }
            ToBridge::BleDisconnect => {
                if phone == WALKER && self.distance.take().is_some() {
                    self.say(phone, FromBridge::RangingEnded);
                }
                self.say(phone, FromBridge::BleDisconnected);
            }
            ToBridge::NfcPoll(true) => {
                let card = CardId::new(vec![0x04, 0x5A, 0x17, 0xC2]);
                self.say(WALKER, FromBridge::NfcCardFound(card));
            }
            ToBridge::NfcExchange(command) => {
                let (answer, _) = apdu::answer(&self.phones[&WALKER], command);
                self.say(WALKER, FromBridge::NfcAnswer(answer));
            }
            ToBridge::BleVerdict(_) | ToBridge::BleAdvertise(false) | ToBridge::NfcPoll(false) => {}
        }
        Ok(())
    }

    fn poll(&mut self) -> Result<Vec<Heard>, String> {
        // One at a time, so that the screen shows each step of an exchange.
        Ok(match self.reports.pop_front() {
            Some(report) => vec![report],
            None => self.walk(),
        })
    }
}

/// Where `just lab::install-flipper` puts the bridge app.
pub const DEFAULT_APP: &str = "/ext/apps/Tools/lab_bridge.fap";

const BAUD: u32 = 115_200;
const HANDSHAKE: Duration = Duration::from_secs(3);
/// The device loads the app from its memory card first.
const START: Duration = Duration::from_secs(15);
/// How long a read waits before there is a look for something to send.
const TURN: Duration = Duration::from_millis(20);
/// How long the app gets to put its radios away when the harness quits.
const FAREWELL: Duration = Duration::from_secs(2);
const MANUFACTURER: &str = "Flipper Devices Inc.";

/// The bridge app on the device, over USB.
pub struct Device {
    port: String,
    instructions: Sender<Vec<u8>>,
    reports: Receiver<Result<Vec<u8>, String>>,
    /// Why nothing more comes from the port.
    gone: Option<String>,
    /// Joined on drop, so that the app is closed before the harness exits.
    pump: Option<thread::JoinHandle<()>>,
}

impl Drop for Device {
    /// Asks the app to close, rather than closing the port under it:
    /// the device ends the session then, while the app may still be using it.
    fn drop(&mut self) {
        // With nothing more to send, the pump says goodbye.
        let (nobody, _) = mpsc::channel();
        drop(mem::replace(&mut self.instructions, nobody));
        if let Some(pump) = self.pump.take() {
            let _ = pump.join();
        }
    }
}

impl Device {
    /// Starts the bridge app on the device at `port`,
    /// or on the only one plugged in.
    ///
    /// # Errors
    ///
    /// When there is no device to open, or it does not start the app.
    pub fn open(port: Option<String>, app: &str) -> Result<Self, String> {
        let port = match port {
            Some(port) => port,
            None => find()?,
        };
        let serial = serialport::new(&port, BAUD)
            .timeout(TURN)
            .open()
            .map_err(|error| format!("{port}: {error}"))?;
        Self::over(port, serial, app)
    }

    fn over(port: String, mut serial: Box<dyn SerialPort>, app: &str) -> Result<Self, String> {
        // The device greets with a prompt,
        // and one command turns the line into a remote session.
        await_text(serial.as_mut(), b">: ")?;
        write(serial.as_mut(), b"start_rpc_session\r")?;
        await_text(serial.as_mut(), b"\n")?;

        let start = Content::AppStartRequest(StartRequest {
            name: app.to_owned(),
            // The device's own word to an app that it is driven remotely.
            args: "RPC".to_owned(),
        });
        write(serial.as_mut(), &frame(1, start))?;
        let mut buffer = Vec::new();
        await_app(serial.as_mut(), &mut buffer)?;

        let (instructions, outgoing) = mpsc::channel();
        let (incoming, reports) = mpsc::channel();
        let pump = thread::spawn(move || pump(serial, buffer, &outgoing, &incoming));
        Ok(Self {
            port,
            instructions,
            reports,
            gone: None,
            pump: Some(pump),
        })
    }
}

impl Bridge for Device {
    fn name(&self) -> String {
        format!("device on {}", self.port)
    }

    fn send(&mut self, tell: &Tell) -> Result<(), String> {
        if let Some(reason) = &self.gone {
            return Err(reason.clone());
        }
        // The device holds one phone, so `tell.phone` goes unsaid.
        self.instructions
            .send(tell.instruction.encode())
            .map_err(|_| "the device is gone".to_owned())
    }

    fn poll(&mut self) -> Result<Vec<Heard>, String> {
        if let Some(reason) = &self.gone {
            return Err(reason.clone());
        }
        let mut out = Vec::new();
        loop {
            match self.reports.try_recv() {
                Ok(Ok(bytes)) => {
                    // A newer bridge may send frames unknown here.
                    if let Ok(report) = FromBridge::decode(&bytes) {
                        out.push(Heard {
                            phone: Phone::FIRST,
                            report,
                        });
                    }
                }
                Err(TryRecvError::Empty) => return Ok(out),
                // What it reported before it went still counts,
                // so the failure is for the calls after this one.
                Ok(Err(reason)) => {
                    self.gone = Some(reason);
                    return Ok(out);
                }
                Err(TryRecvError::Disconnected) => {
                    self.gone = Some("the device is gone".to_owned());
                    return Ok(out);
                }
            }
        }
    }
}

fn find() -> Result<String, String> {
    let ports = serialport::available_ports().map_err(|error| error.to_string())?;
    let mut devices = ports.into_iter().filter_map(|port| match port.port_type {
        serialport::SerialPortType::UsbPort(usb)
            if usb.manufacturer.as_deref() == Some(MANUFACTURER)
                && !waits_for_a_modem(&port.port_name) =>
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

/// macOS lists each device twice: as `/dev/cu.*`,
/// which a program opens, and as `/dev/tty.*`,
/// which waits for a modem to answer.
///
/// Linux names its ports `/dev/ttyACM0`
/// and the like, which this leaves alone.
fn waits_for_a_modem(port: &str) -> bool {
    port.starts_with("/dev/tty.")
}

/// On Linux `serialport` is built without `libudev` here,
/// so it lists ports without their makers.
/// This directory names each port after its maker.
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

/// Waits until the app says that it has started.
///
/// The device refuses whatever is for the app before that,
/// and one whose port was closed meanwhile went down with a `BusFault`.
fn await_app(serial: &mut dyn SerialPort, buffer: &mut Vec<u8>) -> Result<(), String> {
    let deadline = Instant::now() + START;
    while Instant::now() < deadline {
        receive(serial, buffer)?;
        while let Some(message) = take(buffer) {
            match message? {
                Main {
                    content: Some(Content::AppStateResponse(app)),
                    ..
                } if app.state() == AppState::AppStarted => return Ok(()),
                Main {
                    command_status: 0, ..
                } => {}
                Main { command_status, .. } => return Err(refusal(command_status)),
            }
        }
    }
    Err("the bridge app did not start".to_owned())
}

/// Adds what has come since the last call, and waits for a [`TURN`] if nothing has.
fn receive(serial: &mut dyn SerialPort, buffer: &mut Vec<u8>) -> Result<(), String> {
    let mut chunk = [0; 256];
    match serial.read(&mut chunk) {
        Ok(count) => buffer.extend_from_slice(&chunk[..count]),
        Err(error) if error.kind() == ErrorKind::TimedOut => {}
        Err(error) => return Err(error.to_string()),
    }
    Ok(())
}

/// One remote-control message, length first.
fn frame(id: u32, content: Content) -> Vec<u8> {
    Main {
        command_id: id,
        command_status: 0,
        has_next: false,
        content: Some(content),
    }
    .encode_length_delimited_to_vec()
}

/// Takes a message off the front of `buffer`, once it is there whole.
fn take(buffer: &mut Vec<u8>) -> Option<Result<Main, String>> {
    let length = match prost::decode_length_delimiter(buffer.as_slice()) {
        Ok(length) => length,
        // A length takes up to ten bytes, so the rest may still be coming.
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

/// What to say about a request that came back with `status`.
fn refusal(status: i32) -> String {
    match CommandStatus::try_from(status) {
        Ok(CommandStatus::ErrorAppSystemLocked) => {
            "another app is open on the device; close it there and start this again".to_owned()
        }
        // What it answers when there is no app of that name.
        Ok(CommandStatus::ErrorInvalidParameters) => {
            "the bridge app is not on the device; `just lab::install-flipper` puts it there"
                .to_owned()
        }
        Ok(known) => format!("the device refused a request with {}", known.as_str_name()),
        Err(_) => format!("the device refused a request with status {status}"),
    }
}

/// Asks the app to close, and waits until it says it has, or for a [`FAREWELL`].
fn farewell(serial: &mut dyn SerialPort, buffer: &mut Vec<u8>, id: u32) {
    let exit = Content::AppExitRequest(AppExitRequest {});
    // Not flushed: that waits for the other end to take it all,
    // which an end that is already gone never does.
    if serial.write_all(&frame(id, exit)).is_err() {
        return;
    }
    let deadline = Instant::now() + FAREWELL;
    while Instant::now() < deadline {
        if receive(serial, buffer).is_err() {
            return;
        }
        while let Some(message) = take(buffer) {
            if let Ok(Main {
                content: Some(Content::AppStateResponse(app)),
                ..
            }) = message
                && app.state() == AppState::AppClosed
            {
                return;
            }
        }
    }
}

/// Owns the port: sends what is queued, and passes on what comes back.
fn pump(
    mut serial: Box<dyn SerialPort>,
    mut buffer: Vec<u8>,
    outgoing: &Receiver<Vec<u8>>,
    incoming: &Sender<Result<Vec<u8>, String>>,
) {
    // Starting the app took the first.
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
                Err(TryRecvError::Disconnected) => {
                    farewell(serial.as_mut(), &mut buffer, id + 1);
                    return;
                }
            }
        }
        if let Err(reason) = receive(serial.as_mut(), &mut buffer) {
            let _ = incoming.send(Err(reason));
            return;
        }
        while let Some(message) = take(&mut buffer) {
            let report = match message {
                Ok(Main {
                    content: Some(Content::AppDataExchangeRequest(exchange)),
                    ..
                }) => Ok(exchange.data),
                // The device acknowledges each request.
                Ok(Main {
                    command_status: 0, ..
                }) => continue,
                Ok(Main { command_status, .. }) => Err(refusal(command_status)),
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
    #[cfg(unix)]
    use flipper_rpc::proto::app::AppStateResponse;
    use lab_protocol::{Challenge, Verdict};

    fn fixed() -> Challenge {
        Challenge::new([2; Challenge::LEN])
    }

    fn exchange(data: &[u8]) -> Vec<u8> {
        frame(
            7,
            Content::AppDataExchangeRequest(DataExchangeRequest {
                data: data.to_vec(),
            }),
        )
    }

    #[test]
    fn of_the_two_names_macos_gives_a_device_only_the_one_to_open_counts() {
        assert!(waits_for_a_modem("/dev/tty.usbmodemflip_Iiclina1"));
        assert!(!waits_for_a_modem("/dev/cu.usbmodemflip_Iiclina1"));
        assert!(!waits_for_a_modem("/dev/ttyACM0"));
    }

    #[test]
    fn messages_are_taken_whole_and_one_at_a_time() {
        let mut buffer = exchange(&[1, 2, 3]);
        buffer.extend(exchange(&[4]));
        let second_starts = exchange(&[1, 2, 3]).len();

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

    /// A device up to where it has been asked to start the app,
    /// and the harness's end of its port.
    #[cfg(unix)]
    fn asked_to_start(
        then: impl FnOnce(&mut serialport::TTYPort) + Send + 'static,
    ) -> (thread::JoinHandle<serialport::TTYPort>, Box<dyn SerialPort>) {
        // Only the second end behaves like a serial port.
        let (mut theirs, ours) = serialport::TTYPort::pair().unwrap();
        let mut ours: Box<dyn SerialPort> = Box::new(ours);
        ours.set_timeout(TURN).unwrap();
        theirs.set_timeout(TURN).unwrap();
        let device = thread::spawn(move || {
            put(&mut theirs, b">: ").unwrap();
            await_text(&mut theirs, b"start_rpc_session\r").unwrap();
            put(&mut theirs, b"\n").unwrap();
            let asked = next(&mut theirs);
            assert!(matches!(asked.content, Some(Content::AppStartRequest(_))));
            then(&mut theirs);
            // Closing it would throw away what is still on its way.
            theirs
        });
        (device, ours)
    }

    /// What the device sends. Not flushed: on a pseudo-terminal that
    /// waits for the other end to read, which may be writing itself.
    #[cfg(unix)]
    fn put(theirs: &mut serialport::TTYPort, bytes: &[u8]) -> std::io::Result<()> {
        std::io::Write::write_all(theirs, bytes)
    }

    #[cfg(unix)]
    fn next(serial: &mut dyn SerialPort) -> Main {
        let mut buffer = Vec::new();
        for _ in 0..100 {
            receive(serial, &mut buffer).unwrap();
            if let Some(message) = take(&mut buffer) {
                return message.unwrap();
            }
        }
        panic!("nothing came");
    }

    #[cfg(unix)]
    fn answer(status: CommandStatus) -> Vec<u8> {
        Main {
            command_id: 1,
            command_status: status.into(),
            has_next: false,
            content: None,
        }
        .encode_length_delimited_to_vec()
    }

    #[cfg(unix)]
    #[test]
    fn the_app_is_told_nothing_until_it_has_started() {
        let (device, ours) = asked_to_start(|theirs| {
            put(theirs, &answer(CommandStatus::Ok)).unwrap();
            let mut early = Vec::new();
            for _ in 0..10 {
                receive(theirs, &mut early).unwrap();
            }
            assert!(early.is_empty(), "the device would refuse this");

            let started = AppStateResponse {
                state: AppState::AppStarted.into(),
            };
            put(theirs, &frame(0, Content::AppStateResponse(started))).unwrap();
            let told = next(theirs);
            assert!(matches!(
                told.content,
                Some(Content::AppDataExchangeRequest(_))
            ));
            put(theirs, &exchange(&FromBridge::Hello(VERSION).encode())).unwrap();
        });

        let mut bridge = Device::over("a pseudo-terminal".to_owned(), ours, DEFAULT_APP).unwrap();
        bridge
            .send(&Tell {
                phone: Phone::FIRST,
                instruction: ToBridge::Hello,
            })
            .unwrap();
        let heard = (0..100).find_map(|_| {
            thread::sleep(TURN);
            bridge.poll().unwrap().pop()
        });
        assert_eq!(heard.unwrap().report, FromBridge::Hello(VERSION));
        device.join().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn quitting_asks_the_app_to_close_and_waits_until_it_has() {
        let (device, ours) = asked_to_start(|theirs| {
            let started = AppStateResponse {
                state: AppState::AppStarted.into(),
            };
            put(theirs, &frame(0, Content::AppStateResponse(started))).unwrap();
            let asked = next(theirs);
            assert!(
                matches!(asked.content, Some(Content::AppExitRequest(_))),
                "{asked:?}"
            );
            let closed = AppStateResponse {
                state: AppState::AppClosed.into(),
            };
            put(theirs, &frame(0, Content::AppStateResponse(closed))).unwrap();
        });

        let bridge = Device::over("a pseudo-terminal".to_owned(), ours, DEFAULT_APP).unwrap();
        let quitting = Instant::now();
        drop(bridge);
        assert!(quitting.elapsed() < FAREWELL, "it waited out the farewell");
        device.join().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn an_app_that_cannot_start_says_why() {
        let (device, ours) = asked_to_start(|theirs| {
            put(theirs, &answer(CommandStatus::ErrorAppSystemLocked)).unwrap();
        });
        let opened = Device::over("a pseudo-terminal".to_owned(), ours, DEFAULT_APP);
        let reason = opened.err().unwrap();
        assert!(reason.contains("another app is open"), "{reason}");
        device.join().unwrap();
    }

    #[test]
    fn a_device_that_refused_a_request_keeps_saying_why() {
        let (instructions, _outgoing) = mpsc::channel();
        let (incoming, reports) = mpsc::channel();
        let mut device = Device {
            port: "a port".to_owned(),
            instructions,
            reports,
            gone: None,
            pump: None,
        };
        incoming.send(Ok(FromBridge::Touched.encode())).unwrap();
        incoming.send(Err(refusal(17))).unwrap();
        drop(incoming);

        let heard = device.poll().unwrap();
        assert_eq!(heard.len(), 1, "what came before still counts");
        let reason = device.poll().unwrap_err();
        assert!(reason.contains("another app is open"), "{reason}");
        assert_eq!(device.poll().unwrap_err(), reason);
        let hello = Tell {
            phone: Phone::FIRST,
            instruction: ToBridge::Hello,
        };
        assert_eq!(device.send(&hello).unwrap_err(), reason);
    }

    #[test]
    fn the_reader_and_the_simulated_phone_complete_both_exchanges() {
        let mut reader = Reader::default();
        let mut bridge = Simulated::default();
        let mut challenges = fixed;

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
        assert_eq!(reader.phones[&WALKER].last, Some(Verdict::Granted));
        assert_eq!(reader.phones[&FORGER].last, Some(Verdict::BadProof));
        assert_eq!(reader.last_nfc, Some(Verdict::Granted));
        assert_eq!((reader.granted, reader.refused), (2, 1));
    }

    #[test]
    fn the_simulated_phone_walks_up_and_is_challenged_at_the_door() {
        let mut bridge = Simulated::default();
        let mut reader = Reader::new(bridge.ranges());
        let mut challenges = fixed;

        // Not on connecting, only on coming close.
        reader.asked(Ask::ToggleAutomatic, &mut challenges);
        reader.asked(Ask::ToggleApproach, &mut challenges);
        let mut pending = reader.asked(Ask::ToggleAdvertising, &mut challenges);
        let mut nearest = FAR;
        for _ in 0..200 {
            for tell in pending.drain(..) {
                bridge.send(&tell).unwrap();
            }
            for heard in bridge.poll().unwrap() {
                pending.extend(reader.heard(heard, &mut challenges));
            }
            nearest = nearest.min(reader.distance.unwrap_or(FAR));
        }
        assert_eq!(nearest, NEAR);
        // Once, as the test ends before the phone is back.
        assert_eq!((reader.granted, reader.refused), (1, 0));
    }
}
