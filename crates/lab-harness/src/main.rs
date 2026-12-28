//! The wireless lab's reader, which plays the other side
//! of the phone's exchanges through a radio bridge.

#[cfg(target_os = "linux")]
mod bluez;
mod journal;
mod link;
mod plain;
mod reader;
mod record;
mod stella;
#[cfg(test)]
mod together;
mod ui;

use std::{
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
    time::{Duration, Instant},
};

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use journal::Journal;
use lab_protocol::{Challenge, Passphrase};
use link::{Bridge, DEFAULT_APP, Device, Simulated};
use reader::{Ask, Reader, Tell, Tone};
use record::{Place, Recording};
use stella::{Pair, Stella};
use ui::{Entry, Typing};

#[cfg(target_os = "linux")]
fn adapter() -> Result<Box<dyn Bridge>, String> {
    bluez::Bluez::open().map(|bridge| Box::new(bridge) as Box<dyn Bridge>)
}

#[cfg(not(target_os = "linux"))]
fn adapter() -> Result<Box<dyn Bridge>, String> {
    Err("--bluez drives BlueZ, which is Linux's Bluetooth stack; this is not Linux".to_owned())
}

const USAGE: &str = "\
usage: lab-harness [--simulate | [--bluez | --stella PATH] [--cards]] [--plain] [--record PATH]
                   [--log PATH] [--port PATH] [--app PATH] [--passphrase WORDS]

  With none of the first three, the bridge is the device plugged into this machine, which does
  Bluetooth with one phone and NFC.

  --simulate          no hardware: two phones inside this program answer, and one of them
                      walks up to the reader and away again
  --bluez             this machine's own Bluetooth adapter as the bridge: several phones, no NFC
  --stella PATH       the serial port of the board with the ultra-wideband radio as the bridge:
                      Bluetooth with one phone, and the distance to it
  --cards             with --bluez or --stella: the device as well, for NFC
  --plain             no screen: commands are read from standard input, one a line, and what
                      happens is written to standard output; `help` lists the commands
  --record PATH       with --simulate or --stella: write each signal strength and distance
                      to a new file, as comma-separated values
  --log PATH          keep the whole log, with its times, in a new file
  --port PATH         the device's serial port, when more than one is plugged in
  --app PATH          where the bridge app is installed on the device
  --passphrase WORDS  the passphrase the enrolled credential is derived from";

/// How long to wait for a key or a command before the bridge's turn.
pub(crate) const TICK: Duration = Duration::from_millis(50);

#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a switch on the command line"
)]
struct Options {
    simulate: bool,
    bluez: bool,
    stella: Option<String>,
    cards: bool,
    plain: bool,
    record: Option<PathBuf>,
    log: Option<PathBuf>,
    port: Option<String>,
    app: String,
    passphrase: Option<Passphrase>,
}

fn options(arguments: impl IntoIterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        simulate: false,
        bluez: false,
        stella: None,
        cards: false,
        plain: false,
        record: None,
        log: None,
        port: None,
        app: DEFAULT_APP.to_owned(),
        passphrase: None,
    };
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        let mut value = || {
            arguments
                .next()
                .ok_or_else(|| format!("{argument} needs a value"))
        };
        match argument.as_str() {
            "--simulate" => options.simulate = true,
            "--bluez" => options.bluez = true,
            "--stella" => options.stella = Some(value()?),
            "--cards" => options.cards = true,
            "--plain" => options.plain = true,
            "--record" => options.record = Some(value()?.into()),
            "--log" => options.log = Some(value()?.into()),
            "--port" => options.port = Some(value()?),
            "--app" => options.app = value()?,
            "--passphrase" => options.passphrase = Some(Passphrase::new(value()?)),
            _ => return Err(format!("unknown argument {argument}")),
        }
    }
    let bridges =
        u8::from(options.simulate) + u8::from(options.bluez) + u8::from(options.stella.is_some());
    if bridges > 1 {
        return Err("--simulate, --bluez and --stella are one or another".to_owned());
    }
    if options.cards && !options.bluez && options.stella.is_none() {
        return Err("--cards goes with --bluez or --stella".to_owned());
    }
    if options.record.is_some() && !options.simulate && options.stella.is_none() {
        return Err(
            "--record goes with --simulate or --stella: no other bridge measures".to_owned(),
        );
    }
    Ok(options)
}

pub(crate) fn challenge() -> Challenge {
    let mut out = [0; Challenge::LEN];
    getrandom::fill(&mut out).expect("the operating system provides randomness");
    Challenge::new(out)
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

/// Sends the bridge what is pending, then records and applies what it reports.
pub(crate) fn turn(
    bridge: &mut dyn Bridge,
    reader: &mut Reader,
    recording: &mut Option<Recording<impl Write>>,
    pending: &mut Vec<Tell>,
) {
    for tell in pending.drain(..) {
        if let Err(reason) = bridge.send(&tell) {
            reader.say_as(Tone::Bad, format!("bridge: {reason}"));
        }
    }
    match bridge.poll() {
        Ok(reports) => {
            reader.bridge_fault(None);
            let now = Instant::now();
            for report in reports {
                if let Some(running) = recording
                    && let Err(error) = running.note(now, &report)
                {
                    *recording = None;
                    reader.say_as(Tone::Bad, format!("recording: stopped: {error}"));
                }
                pending.extend(reader.heard(report, &mut challenge));
            }
        }
        Err(reason) => reader.bridge_fault(Some(reason)),
    }
    for line in bridge.said() {
        reader.say(format!("board: {line}"));
    }
}

/// Writes what the reader has said since the last call
/// into the session's log, if it is kept.
pub(crate) fn keep(journal: &mut Option<Journal<impl Write>>, reader: &mut Reader) {
    let failed = journal.as_mut().and_then(|kept| kept.keep(reader).err());
    if let Some(error) = failed {
        *journal = None;
        reader.say_as(Tone::Bad, format!("log: stopped: {error}"));
    }
}

/// Does what a typed line was for.
fn entered(
    typed: Typing,
    reader: &mut Reader,
    recording: &mut Option<Recording<impl Write>>,
) -> Vec<Tell> {
    match (typed.entry, recording) {
        (Entry::Passphrase, _) if typed.words.is_empty() => Vec::new(),
        (Entry::Passphrase, _) => {
            let passphrase = Passphrase::new(typed.words);
            reader.asked(Ask::Enrol(passphrase), &mut challenge)
        }
        (Entry::Place, Some(recording)) => {
            recording.set_place(Place::new(&typed.words));
            Vec::new()
        }
        (Entry::Place, None) => Vec::new(),
    }
}

fn run(
    bridge: &mut dyn Bridge,
    reader: &mut Reader,
    recording: &mut Option<Recording<impl Write>>,
    journal: &mut Option<Journal<impl Write>>,
    started: Instant,
) -> io::Result<()> {
    let mut terminal = ratatui::init();
    let mut typing: Option<Typing> = None;
    let mut pending: Vec<Tell> = reader.asked(Ask::Hello, &mut challenge);
    let name = bridge.name();

    let outcome = loop {
        reader.clock(started.elapsed());
        turn(bridge, reader, recording, &mut pending);
        keep(journal, reader);

        let recorded = recording.as_ref().map(ToString::to_string);
        let kept = journal
            .as_ref()
            .map(|journal| journal.path().display().to_string());
        let shown = ui::Shown {
            bridge: &name,
            recording: recorded.as_deref(),
            log: kept.as_deref(),
            typing: typing.as_ref(),
        };
        if let Err(error) = terminal.draw(|frame| ui::draw(frame, reader, &shown)) {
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
            (Some(_), KeyCode::Enter) => {
                if let Some(typed) = typing.take() {
                    pending.extend(entered(typed, reader, recording));
                }
            }
            (Some(_), KeyCode::Esc) => typing = None,
            (Some(typed), KeyCode::Backspace) => {
                typed.words.pop();
            }
            (Some(typed), KeyCode::Char(character)) => typed.words.push(character),
            (Some(_), _) => {}
            (None, KeyCode::Char('q')) => break Ok(()),
            (None, KeyCode::Char('p')) => typing = Some(Typing::new(Entry::Passphrase)),
            (None, KeyCode::Char('l')) if recording.is_some() => {
                typing = Some(Typing::new(Entry::Place));
            }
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

fn open(options: &Options) -> Result<Box<dyn Bridge>, String> {
    let device = || Device::open(options.port.clone(), &options.app);
    let radio: Box<dyn Bridge> = if options.simulate {
        Box::new(Simulated::default())
    } else if options.bluez {
        adapter()?
    } else if let Some(port) = &options.stella {
        Box::new(Stella::open(port)?)
    } else {
        Box::new(device()?)
    };
    Ok(if options.cards {
        Box::new(Pair::new(radio, Box::new(device()?)))
    } else {
        radio
    })
}

fn main() -> ExitCode {
    let options = match options(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(reason) => {
            eprintln!("{reason}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    let mut bridge = match open(&options) {
        Ok(bridge) => bridge,
        Err(reason) => {
            eprintln!("{reason}\n\nTo try the program without hardware: lab-harness --simulate");
            return ExitCode::FAILURE;
        }
    };

    // After the bridge, as a file left by a failed start would refuse the next one.
    let mut recording = match options.record.as_deref().map(Recording::create).transpose() {
        Ok(recording) => recording,
        Err(reason) => {
            eprintln!("cannot record: {reason}");
            return ExitCode::FAILURE;
        }
    };

    let mut journal = match options.log.as_deref().map(Journal::create).transpose() {
        Ok(journal) => journal,
        Err(reason) => {
            eprintln!("cannot keep the log: {reason}");
            return ExitCode::FAILURE;
        }
    };

    let started = Instant::now();
    let mut reader = Reader::new(bridge.ranges());
    if let Some(passphrase) = options.passphrase {
        reader.asked(Ask::Enrol(passphrase), &mut challenge);
    }
    if let Some(path) = &options.record {
        reader.say(format!("recording: into {}", path.display()));
    }
    if let Some(path) = &options.log {
        reader.say(format!("log: into {}", path.display()));
    }

    let outcome = if options.plain {
        plain::run(
            bridge.as_mut(),
            &mut reader,
            &mut recording,
            &mut journal,
            started,
        )
    } else {
        run(
            bridge.as_mut(),
            &mut reader,
            &mut recording,
            &mut journal,
            started,
        )
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(arguments: &[&str]) -> Result<Options, String> {
        options(arguments.iter().map(|&argument| argument.to_owned()))
    }

    #[test]
    fn the_board_can_have_the_device_beside_it() {
        let options = parsed(&["--stella", "/dev/ttyACM0", "--cards", "--plain"]).unwrap();
        assert_eq!(options.stella.as_deref(), Some("/dev/ttyACM0"));
        assert!(options.cards && options.plain);
    }

    #[test]
    fn bridges_do_not_mix() {
        assert!(parsed(&["--bluez", "--stella", "/dev/ttyACM0"]).is_err());
        assert!(parsed(&["--simulate", "--bluez"]).is_err());
        assert!(parsed(&["--cards"]).is_err());
        assert!(parsed(&["--simulate", "--cards"]).is_err());
        assert!(parsed(&["--bluez", "--cards"]).is_ok());
        assert!(parsed(&["--stella"]).is_err());
    }

    #[test]
    fn the_log_is_kept_with_any_bridge_and_the_last_path_given_wins() {
        assert_eq!(
            parsed(&["--log", "a.log"]).unwrap().log,
            Some(PathBuf::from("a.log"))
        );
        assert!(parsed(&["--bluez", "--log", "a.log"]).is_ok());
        let both = parsed(&["--log", "default.log", "--log", "mine.log"]).unwrap();
        assert_eq!(both.log, Some(PathBuf::from("mine.log")));
        assert!(parsed(&["--log"]).is_err());
    }

    #[test]
    fn only_a_bridge_that_measures_is_recorded() {
        let options = parsed(&["--stella", "/dev/ttyACM0", "--record", "walk.csv"]).unwrap();
        assert_eq!(options.record, Some(PathBuf::from("walk.csv")));
        assert!(parsed(&["--simulate", "--record", "walk.csv"]).is_ok());
        assert!(parsed(&["--bluez", "--record", "walk.csv"]).is_err());
        assert!(parsed(&["--record", "walk.csv"]).is_err());
    }
}
