//! The harness without its screen, for scripts.
//!
//! It reads commands from standard input, one a line,
//! until `quit` or the end of it. It writes the reader's log,
//! `distance PHONE CENTIMETRES` whenever that changes,
//! and `distance PHONE -` when ranging ends.

use std::{
    io::{self, BufRead, IsTerminal, Write},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::Instant,
};

use crossterm::style::{Stylize, style};
use lab_protocol::{Passphrase, ranging::Distance};

use crate::{
    TICK, challenge,
    journal::Journal,
    keep,
    link::Bridge,
    reader::{Ask, Note, Phone, Reader, Tell, Tone},
    record::{Place, Recording},
    turn,
};

pub const COMMANDS: &str = "\
advertise       start or stop advertising over Bluetooth
challenge       challenge every phone that is ready
drop            drop the connected phones
nfc             start or stop looking for a card
automatic       whether a phone is challenged as soon as it is ready
approach        whether a phone is challenged for coming close
enrol WORDS     derive the enrolled credential from a passphrase
place [WORDS]   put these words, or none, beside every reading recorded from here on
help           this list
quit            end the program";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Ask(Ask),
    Place(Option<Place>),
    Help,
    Quit,
    /// An empty line or a comment.
    Nothing,
    Unknown(String),
}

#[must_use]
pub fn command(line: &str) -> Command {
    let line = line.trim();
    let (word, rest) = line
        .split_once(char::is_whitespace)
        .map_or((line, ""), |(word, rest)| (word, rest.trim()));
    let ask = match (word, rest) {
        ("" | "#", _) => return Command::Nothing,
        _ if word.starts_with('#') => return Command::Nothing,
        ("help", "") => return Command::Help,
        ("quit", "") => return Command::Quit,
        ("place", words) => return Command::Place(Place::new(words)),
        ("advertise", "") => Ask::ToggleAdvertising,
        ("challenge", "") => Ask::Challenge,
        ("drop", "") => Ask::Drop,
        ("nfc", "") => Ask::TogglePolling,
        ("automatic", "") => Ask::ToggleAutomatic,
        ("approach", "") => Ask::ToggleApproach,
        ("enrol", words) if !words.is_empty() => Ask::Enrol(Passphrase::new(words)),
        _ => return Command::Unknown(line.to_owned()),
    };
    Command::Ask(ask)
}

#[must_use]
pub fn distance(phone: Phone, distance: Option<Distance>) -> String {
    match distance {
        Some(distance) => format!("distance {phone} {}", distance.centimetres()),
        None => format!("distance {phone} -"),
    }
}

/// A line of the log for a terminal:
/// its time dimmed, and the rest in its tone.
fn coloured(note: &Note) -> String {
    let text = style(note.text.as_str());
    let text = match note.tone {
        Tone::Plain => text,
        Tone::Good => text.green(),
        Tone::Odd => text.yellow(),
        Tone::Bad => text.red(),
    };
    format!("{} {text}", note.stamp().dark_grey())
}

/// Writes the log since the last call,
/// and the distance if it changed.
///
/// The distance lines carry no time,
/// so that a script can match them whole.
fn report(
    out: &mut impl Write,
    reader: &mut Reader,
    shown: &mut Option<(Phone, Distance)>,
    colour: bool,
) -> io::Result<()> {
    for note in reader.take_log() {
        if colour {
            writeln!(out, "{}", coloured(&note))?;
        } else {
            writeln!(out, "{note}")?;
        }
    }
    let now = reader.ranging.zip(reader.distance);
    if now != *shown {
        match (now, *shown) {
            (Some((phone, far)), _) => writeln!(out, "{}", distance(phone, Some(far)))?,
            (None, Some((phone, _))) => writeln!(out, "{}", distance(phone, None))?,
            (None, None) => {}
        }
        *shown = now;
    }
    out.flush()
}

/// # Errors
///
/// When standard output can no longer be written to.
pub fn run(
    bridge: &mut dyn Bridge,
    reader: &mut Reader,
    recording: &mut Option<Recording<impl Write>>,
    journal: &mut Option<Journal<impl Write>>,
    started: Instant,
) -> io::Result<()> {
    let (lines, commands) = mpsc::channel();
    thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if lines.send(line).is_err() {
                break;
            }
        }
    });

    let mut out = io::stdout().lock();
    let colour = out.is_terminal();
    let mut shown = None;
    let mut pending: Vec<Tell> = reader.asked(Ask::Hello, &mut challenge);
    reader.say(format!("bridge: {}", bridge.name()));
    loop {
        reader.clock(started.elapsed());
        turn(bridge, reader, recording, &mut pending);
        // Before the report empties the log.
        keep(journal, reader);
        report(&mut out, reader, &mut shown, colour)?;
        match commands.recv_timeout(TICK) {
            Ok(line) => match command(&line) {
                Command::Ask(ask) => pending.extend(reader.asked(ask, &mut challenge)),
                Command::Place(place) => match recording {
                    Some(recording) => {
                        recording.set_place(place);
                        reader.say(format!("recording: {recording}"));
                    }
                    None => reader.say("recording: there is none; start with --record PATH"),
                },
                Command::Help => writeln!(out, "{COMMANDS}")?,
                Command::Quit => return Ok(()),
                Command::Nothing => {}
                Command::Unknown(line) => reader.say(format!("unknown command: {line}")),
            },
            Err(RecvTimeoutError::Timeout) => {}
            // The input ended.
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::link::Simulated;

    #[test]
    fn a_terminal_sees_the_time_dimmed_and_the_verdict_in_its_colour() {
        let note = Note {
            at: Duration::from_millis(1250),
            tone: Tone::Good,
            text: "bluetooth: phone 0: granted".to_owned(),
        };
        let expected = format!(
            "{} {}",
            "    1.25".dark_grey(),
            "bluetooth: phone 0: granted".green()
        );
        assert_eq!(coloured(&note), expected);
        assert_ne!(coloured(&note), note.to_string());
    }

    #[test]
    fn lines_are_commands() {
        assert_eq!(command("advertise"), Command::Ask(Ask::ToggleAdvertising));
        assert_eq!(command("  nfc \n"), Command::Ask(Ask::TogglePolling));
        assert_eq!(
            command("enrol correct horse battery"),
            Command::Ask(Ask::Enrol(Passphrase::new("correct horse battery")))
        );
        assert_eq!(
            command("place 3 m, in the pocket"),
            Command::Place(Place::new("3 m, in the pocket"))
        );
        assert_eq!(command("place"), Command::Place(None));
        assert_eq!(command("quit"), Command::Quit);
        assert_eq!(command(""), Command::Nothing);
        assert_eq!(command("# wait for the phone"), Command::Nothing);
        assert_eq!(command("#comment"), Command::Nothing);
        assert_eq!(command("enrol"), Command::Unknown("enrol".to_owned()));
        assert_eq!(
            command("advertise now"),
            Command::Unknown("advertise now".to_owned())
        );
    }

    #[test]
    fn a_script_sees_the_exchange_and_the_walk() {
        let mut bridge = Simulated::default();
        let mut reader = Reader::new(bridge.ranges());
        let mut out = Vec::new();
        let mut shown = None;
        let mut unrecorded = None::<Recording<Vec<u8>>>;

        let mut pending = reader.asked(Ask::ToggleAdvertising, &mut challenge);
        for _ in 0..40 {
            turn(&mut bridge, &mut reader, &mut unrecorded, &mut pending);
            report(&mut out, &mut reader, &mut shown, false).unwrap();
        }
        pending.extend(reader.asked(Ask::Drop, &mut challenge));
        for _ in 0..10 {
            turn(&mut bridge, &mut reader, &mut unrecorded, &mut pending);
            report(&mut out, &mut reader, &mut shown, false).unwrap();
        }

        let out = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert!(lines.contains(&"distance 0 390"), "{out}");
        assert!(lines.contains(&"distance 0 380"), "{out}");
        assert_eq!(
            lines.iter().filter(|line| **line == "distance 0 -").count(),
            1
        );
        assert!(out.contains("granted"), "{out}");
    }
}
