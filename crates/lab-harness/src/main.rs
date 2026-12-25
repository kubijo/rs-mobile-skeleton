//! The wireless lab's reader: a terminal program that plays the other side of the phone's
//! exchanges, through a radio bridge.

mod link;
mod reader;
mod ui;

use std::{io, process::ExitCode, time::Duration};

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use lab_protocol::{CHALLENGE_LEN, bridge::ToBridge};
use link::{Bridge, DEFAULT_APP, Device, Simulated};
use reader::{Ask, Reader};

const USAGE: &str = "\
usage: lab-harness [--simulate] [--port PATH] [--app PATH] [--passphrase WORDS]

  --simulate          no hardware: a phone inside this program answers
  --port PATH         the bridge's serial port, when more than one device is plugged in
  --app PATH          where the bridge app is installed on the device
  --passphrase WORDS  the passphrase the enrolled credential is derived from";

/// How long the screen waits for a key before looking at the bridge again.
const TICK: Duration = Duration::from_millis(50);

struct Options {
    simulate: bool,
    port: Option<String>,
    app: String,
    passphrase: Option<String>,
}

fn options() -> Result<Options, String> {
    let mut options = Options {
        simulate: false,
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
            "--port" => options.port = Some(value()?),
            "--app" => options.app = value()?,
            "--passphrase" => options.passphrase = Some(value()?),
            _ => return Err(format!("unknown argument {argument}")),
        }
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
        _ => None,
    }
}

fn run(bridge: &mut dyn Bridge, reader: &mut Reader) -> io::Result<()> {
    let mut terminal = ratatui::init();
    let mut typing: Option<String> = None;
    let mut pending: Vec<ToBridge> = reader.ask(Ask::Hello, &mut challenge);
    let name = bridge.name();

    let outcome = loop {
        for instruction in pending.drain(..) {
            if let Err(reason) = bridge.send(&instruction) {
                reader.say(format!("bridge: {reason}"));
            }
        }
        match bridge.poll() {
            Ok(reports) => {
                for report in reports {
                    pending.extend(reader.report(report, &mut challenge));
                }
            }
            Err(reason) => reader.say(format!("bridge: {reason}")),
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
                    pending.extend(reader.ask(Ask::Enrol(passphrase), &mut challenge));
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
                    pending.extend(reader.ask(ask, &mut challenge));
                }
            }
        }
    };
    ratatui::restore();
    outcome
}

fn main() -> ExitCode {
    let options = match options() {
        Ok(options) => options,
        Err(reason) => {
            eprintln!("{reason}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    let mut bridge: Box<dyn Bridge> = if options.simulate {
        Box::new(Simulated::default())
    } else {
        match Device::open(options.port, &options.app) {
            Ok(device) => Box::new(device),
            Err(reason) => {
                eprintln!("{reason}\n\nTo try the screen without hardware: lab-harness --simulate");
                return ExitCode::FAILURE;
            }
        }
    };

    let mut reader = Reader::default();
    if let Some(passphrase) = options.passphrase {
        reader.ask(Ask::Enrol(passphrase), &mut challenge);
    }

    match run(bridge.as_mut(), &mut reader) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
