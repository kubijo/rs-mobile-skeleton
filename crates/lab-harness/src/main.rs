//! The wireless lab's reader: a terminal program that plays the other side of the phone's
//! exchanges, through a radio bridge and, for ranging, an ultra-wideband radio of its own.

#[cfg(target_os = "linux")]
mod bluez;
mod link;
mod ranger;
mod reader;
mod uci;
mod ui;

use std::{io, process::ExitCode, time::Duration};

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use lab_protocol::CHALLENGE_LEN;
use link::{Bridge, DEFAULT_APP, Device, Simulated};
use ranger::Ranger;
use reader::{Ask, Reader, Tell};

/// This machine's own Bluetooth adapter, where there is a way to drive one.
#[cfg(target_os = "linux")]
fn adapter(ranging: bool) -> Result<Box<dyn Bridge>, String> {
    bluez::Bluez::open(ranging).map(|bridge| Box::new(bridge) as Box<dyn Bridge>)
}

#[cfg(not(target_os = "linux"))]
fn adapter(_ranging: bool) -> Result<Box<dyn Bridge>, String> {
    Err("--bluez drives BlueZ, which is Linux's Bluetooth stack; this is not Linux".to_owned())
}

const USAGE: &str = "\
usage: lab-harness [--simulate | --bluez] [--uwb PATH] [--port PATH] [--app PATH]
                   [--passphrase WORDS]

  --simulate          no hardware: two phones inside this program answer, and one of them
                      walks up to the reader and away again
  --bluez             this machine's own Bluetooth adapter as the bridge: several phones, no NFC
  --uwb PATH          the serial port of an ultra-wideband board running command-interface
                      firmware; ranging needs --bluez as well, to agree the session over
  --port PATH         the bridge's serial port, when more than one device is plugged in
  --app PATH          where the bridge app is installed on the device
  --passphrase WORDS  the passphrase the enrolled credential is derived from";

/// How long the screen waits for a key before looking at the bridge again.
const TICK: Duration = Duration::from_millis(50);

struct Options {
    simulate: bool,
    bluez: bool,
    uwb: Option<String>,
    port: Option<String>,
    app: String,
    passphrase: Option<String>,
}

fn options() -> Result<Options, String> {
    let mut options = Options {
        simulate: false,
        bluez: false,
        uwb: None,
        port: None,
        app: DEFAULT_APP.to_owned(),
        passphrase: None,
    };
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let mut value = || {
            arguments
                .next()
                .ok_or_else(|| format!("{argument} needs a value"))
        };
        match argument.as_str() {
            "--simulate" => options.simulate = true,
            "--bluez" => options.bluez = true,
            "--uwb" => options.uwb = Some(value()?),
            "--port" => options.port = Some(value()?),
            "--app" => options.app = value()?,
            "--passphrase" => options.passphrase = Some(value()?),
            _ => return Err(format!("unknown argument {argument}")),
        }
    }
    if options.uwb.is_some() && !options.bluez {
        // The device bridge does not serve the characteristic a session is agreed over.
        return Err("--uwb needs --bluez".to_owned());
    }
    Ok(options)
}

fn challenge() -> [u8; CHALLENGE_LEN] {
    let mut out = [0; CHALLENGE_LEN];
    // A machine with no source of randomness cannot run a challenge at all.
    getrandom::fill(&mut out).expect("the operating system provides randomness");
    out
}

/// What a key means when the passphrase line is closed.
fn ask_for(key: KeyCode) -> Option<Ask> {
    match key {
        KeyCode::Char('a') => Some(Ask::ToggleAdvertising),
        KeyCode::Char('c') => Some(Ask::Challenge),
        KeyCode::Char('d') => Some(Ask::Drop),
        KeyCode::Char('n') => Some(Ask::TogglePolling),
        KeyCode::Char('t') => Some(Ask::ToggleAutomatic),
        KeyCode::Char('u') => Some(Ask::ToggleApproach),
        _ => None,
    }
}

/// The radios the reader works through, and what to call them.
struct Radios {
    bridge: Box<dyn Bridge>,
    ranger: Option<Box<dyn Ranger>>,
}

impl Radios {
    fn name(&self) -> String {
        match &self.ranger {
            Some(ranger) => format!("{}; ranging: {}", self.bridge.name(), ranger.name()),
            None => self.bridge.name(),
        }
    }
}

fn run(radios: &mut Radios, reader: &mut Reader) -> io::Result<()> {
    let mut terminal = ratatui::init();
    let mut typing: Option<String> = None;
    let mut pending: Vec<Tell> = reader.asked(Ask::Hello, &mut challenge);
    let name = radios.name();

    let outcome = loop {
        for tell in pending.drain(..) {
            if let Err(reason) = radios.bridge.send(&tell) {
                reader.say(format!("bridge: {reason}"));
            }
        }
        match radios.bridge.poll() {
            Ok(reports) => {
                for report in reports {
                    pending.extend(reader.heard(report, &mut challenge));
                }
            }
            Err(reason) => reader.say(format!("bridge: {reason}")),
        }
        if let Some(ranger) = radios.ranger.as_mut() {
            for order in reader.orders() {
                if let Err(reason) = ranger.send(&order) {
                    reader.say(format!("ranging: {reason}"));
                }
            }
            match ranger.poll() {
                Ok(reports) => {
                    for report in reports {
                        pending.extend(reader.ranged(report, &mut challenge));
                    }
                }
                Err(reason) => reader.say(format!("ranging: {reason}")),
            }
        }

        if let Err(error) = terminal.draw(|frame| ui::draw(frame, reader, &name, typing.as_deref()))
        {
            break Err(error);
        }

        if !event::poll(TICK)? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        let interrupt =
            key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
        match (&mut typing, key.code) {
            _ if interrupt => break Ok(()),
            (Some(typed), KeyCode::Enter) => {
                let passphrase = std::mem::take(typed);
                typing = None;
                if !passphrase.is_empty() {
                    pending.extend(reader.asked(Ask::Enrol(passphrase), &mut challenge));
                }
            }
            (Some(_), KeyCode::Esc) => typing = None,
            (Some(typed), KeyCode::Backspace) => {
                typed.pop();
            }
            (Some(typed), KeyCode::Char(character)) => typed.push(character),
            (Some(_), _) => {}
            (None, KeyCode::Char('q')) => break Ok(()),
            (None, KeyCode::Char('p')) => typing = Some(String::new()),
            (None, code) => {
                if let Some(ask) = ask_for(code) {
                    pending.extend(reader.asked(ask, &mut challenge));
                }
            }
        }
    };
    ratatui::restore();
    outcome
}

fn open(options: &Options) -> Result<Radios, String> {
    let ranger: Option<Box<dyn Ranger>> = if options.simulate {
        Some(Box::new(ranger::Simulated::default()))
    } else if let Some(port) = &options.uwb {
        Some(Box::new(uci::Board::open(port)?))
    } else {
        None
    };
    let bridge: Box<dyn Bridge> = if options.simulate {
        Box::new(Simulated::default())
    } else if options.bluez {
        adapter(ranger.is_some())?
    } else {
        Box::new(Device::open(options.port.clone(), &options.app)?)
    };
    Ok(Radios { bridge, ranger })
}

fn main() -> ExitCode {
    let options = match options() {
        Ok(options) => options,
        Err(reason) => {
            eprintln!("{reason}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    let mut radios = match open(&options) {
        Ok(radios) => radios,
        Err(reason) => {
            eprintln!("{reason}\n\nTo try the screen without hardware: lab-harness --simulate");
            return ExitCode::FAILURE;
        }
    };

    let mut reader = Reader::new(radios.ranger.is_some());
    if let Some(passphrase) = options.passphrase {
        reader.asked(Ask::Enrol(passphrase), &mut challenge);
    }

    match run(&mut radios, &mut reader) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
