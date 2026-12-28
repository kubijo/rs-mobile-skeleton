use lab_protocol::{SignalStrength, Verdict};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
};

use crate::reader::{APPROACH, Bluetooth, Nfc, Note, PhoneLink, Reader, Tone};

/// What a line is typed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    Passphrase,
    Place,
}

/// An open line, with what is typed into it so far.
pub struct Typing {
    pub entry: Entry,
    pub words: String,
}

impl Typing {
    #[must_use]
    pub const fn new(entry: Entry) -> Self {
        Self {
            entry,
            words: String::new(),
        }
    }
}

/// What the screen shows besides the reader.
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    /// The bridge's name.
    pub bridge: &'a str,
    /// How the recording is going, if there is one.
    pub recording: Option<&'a str>,
    /// Where the log is kept, if it is.
    pub log: Option<&'a str>,
    pub typing: Option<&'a Typing>,
}

/// The colour of a tone, where it has one.
const fn toned(tone: Tone) -> Style {
    match tone {
        Tone::Plain => Style::new(),
        Tone::Good => Style::new().fg(Color::Green),
        Tone::Odd => Style::new().fg(Color::Yellow),
        Tone::Bad => Style::new().fg(Color::Red),
    }
}

/// The colour of what a line is about,
/// which comes before its first colon.
fn about_what(source: &str) -> Style {
    match source {
        "bluetooth" => Style::new().fg(Color::Cyan),
        "nfc" => Style::new().fg(Color::Magenta),
        "ranging" => Style::new().fg(Color::Blue),
        _ => Style::new().add_modifier(Modifier::BOLD),
    }
}

/// A line of the log: its time dimmed,
/// what it is about, and the rest in its tone.
fn note_line(note: &Note) -> Line<'static> {
    let mut spans = vec![
        Span::styled(note.stamp(), Style::new().fg(Color::DarkGray)),
        Span::raw(" "),
    ];
    match note.text.split_once(": ") {
        Some((source, rest)) if !source.contains(' ') => {
            spans.push(Span::styled(format!("{source}:"), about_what(source)));
            spans.push(Span::styled(format!(" {rest}"), toned(note.tone)));
        }
        _ => spans.push(Span::styled(note.text.clone(), toned(note.tone))),
    }
    Line::from(spans)
}

/// The Bluetooth panel grows with
/// the connected phones, up to this many.
const MAX_PHONE_LINES: usize = 6;

/// Each key the screen answers to, and what it does.
const KEYS: [(char, &str); 8] = [
    ('a', "advertise"),
    ('c', "challenge"),
    ('d', "drop"),
    ('n', "nfc"),
    ('t', "automatic"),
    ('u', "approach"),
    ('p', "passphrase"),
    ('q', "quit"),
];
/// While there is a recording to put a place in.
const RECORDING_KEYS: [(char, &str); 1] = [('l', "place")];

/// A key as a pill: the key in bold on a bright ground,
/// then what it does on a dark one, and a gap before the next.
fn pill(key: char, does: &str) -> [Span<'static>; 3] {
    [
        Span::styled(
            format!(" {key} "),
            Style::new()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" {does} "),
            Style::new().fg(Color::White).bg(Color::DarkGray),
        ),
        Span::raw(" "),
    ]
}

/// The keys a row at a time, as many whole pills to a row as fit in `width`.
fn keys(recording: bool, width: u16) -> Vec<Line<'static>> {
    let extra: &[(char, &str)] = if recording { &RECORDING_KEYS } else { &[] };
    let mut rows = vec![Line::default()];
    let mut used = 0;
    for &(key, does) in KEYS.iter().chain(extra) {
        let [key, does, gap] = pill(key, does);
        let needs = key.width() + does.width();
        if used > 0 && used + needs > usize::from(width) {
            rows.push(Line::default());
            used = 0;
        }
        let row = rows.last_mut().expect("there is always a row");
        row.spans.extend([key, does, gap]);
        used += needs + 1;
    }
    rows
}

fn ranging(reader: &Reader) -> String {
    match (reader.ranger, reader.ranging, reader.distance) {
        (false, _, _) => "no radio".to_owned(),
        (true, None, _) => "idle".to_owned(),
        (true, Some(phone), None) => format!("phone {phone}: no distance yet"),
        (true, Some(phone), Some(distance)) => {
            let centimetres = distance.centimetres();
            format!(
                "phone {phone}: {}.{:02} m",
                centimetres / 100,
                centimetres % 100
            )
        }
    }
}

/// Both sides' readings, or nothing before there are any.
fn signal(link: &PhoneLink) -> Option<String> {
    let words = |strength: Option<SignalStrength>| {
        strength.map_or_else(|| "none".to_owned(), |strength| strength.to_string())
    };
    let (reader, phone) = (link.signal_at_reader, link.signal_at_phone);
    (reader.is_some() || phone.is_some())
        .then(|| format!("here {}, at the phone {}", words(reader), words(phone)))
}

fn approach(reader: &Reader) -> String {
    if reader.approach {
        format!("challenges within {APPROACH}")
    } else {
        "off".to_owned()
    }
}

fn label(text: &str) -> Span<'_> {
    Span::styled(text, Style::new().add_modifier(Modifier::DIM))
}

fn verdict(verdict: Option<Verdict>) -> Span<'static> {
    match verdict {
        None => Span::raw("none yet"),
        Some(verdict) if verdict.granted() => Span::styled(
            verdict.describe(),
            Style::new().fg(Color::Green).add_modifier(Modifier::BOLD),
        ),
        Some(verdict) => Span::styled(
            verdict.describe(),
            Style::new().fg(Color::Red).add_modifier(Modifier::BOLD),
        ),
    }
}

fn bluetooth(state: Bluetooth) -> &'static str {
    match state {
        Bluetooth::Idle => "idle",
        Bluetooth::Advertising => "advertising, no phone",
        Bluetooth::Connected => "connected, not ready",
        Bluetooth::Ready => "ready for a challenge",
        Bluetooth::Challenged => "challenge sent, waiting",
    }
}

fn nfc(state: Nfc) -> &'static str {
    match state {
        Nfc::Idle => "idle",
        Nfc::Polling => "polling, no card",
        Nfc::Selecting => "selecting the application",
        Nfc::Challenged(_) => "challenge sent, waiting",
        Nfc::Telling => "telling the card the verdict",
        Nfc::Done => "done; card still in the field",
    }
}

fn panel(frame: &mut Frame, area: Rect, title: &str, lines: Vec<Line>) {
    let block = Block::bordered().title(format!(" {title} "));
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn bluetooth_lines(reader: &Reader) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(vec![
            label("state       "),
            Span::raw(if reader.phones.is_empty() {
                bluetooth(reader.bluetooth()).to_owned()
            } else {
                format!("{} connected", reader.phones.len())
            }),
        ]),
        Line::from(vec![
            label("challenge   "),
            Span::raw(if reader.automatic {
                "as soon as a phone is ready"
            } else {
                "on a touch or on request"
            }),
        ]),
        Line::from(vec![label("ranging     "), Span::raw(ranging(reader))]),
        Line::from(vec![label("approach    "), Span::raw(approach(reader))]),
    ];
    if reader.phones.is_empty() {
        lines.push(Line::from(vec![
            label("last        "),
            verdict(reader.last_bluetooth),
        ]));
    }
    for (phone, link) in reader.phones.iter().take(MAX_PHONE_LINES) {
        lines.push(Line::from(vec![
            Span::styled(
                format!("phone {phone:<6}"),
                Style::new().add_modifier(Modifier::DIM),
            ),
            Span::raw(format!("{}; last: ", bluetooth(link.state))),
            verdict(link.last),
        ]));
        if let Some(signal) = signal(link) {
            lines.push(Line::from(vec![label("  signal    "), Span::raw(signal)]));
        }
    }
    lines
}

fn about(reader: &Reader, bridge: &str) -> Vec<Line<'static>> {
    let framing = match reader.bridge {
        Some(version) => format!("framing {version}"),
        None => "has not answered yet".to_owned(),
    };
    vec![
        Line::from(vec![
            label("bridge      "),
            Span::raw(format!("{bridge}, {framing}")),
        ]),
        Line::from(vec![
            label("enrolled    "),
            Span::raw(reader.enrolled().to_string()),
        ]),
        Line::from(vec![
            label("totals      "),
            Span::styled(
                format!("{} granted", reader.granted),
                Style::new().fg(Color::Green),
            ),
            Span::raw("   "),
            Span::styled(
                format!("{} refused", reader.refused),
                Style::new().fg(Color::Red),
            ),
        ]),
    ]
}

/// The height of a panel with these lines in it.
fn bordered(lines: &[Line]) -> Constraint {
    Constraint::Length(u16::try_from(lines.len() + 2).unwrap_or(u16::MAX))
}

pub fn draw(frame: &mut Frame, reader: &Reader, shown: &Shown) {
    let Shown {
        bridge,
        recording,
        log: kept,
        typing,
    } = *shown;
    let mut about = about(reader, bridge);
    if let Some(recording) = recording {
        about.push(Line::from(vec![
            label("recording   "),
            Span::raw(recording.to_owned()),
        ]));
    }
    let bluetooth = bluetooth_lines(reader);
    let bar = match typing {
        Some(typing) => vec![Line::raw(format!("{}_", typing.words))],
        // Inside the border.
        None => keys(recording.is_some(), frame.area().width.saturating_sub(2)),
    };
    let [top, middle, log, bottom] = Layout::vertical([
        bordered(&about),
        bordered(&bluetooth),
        Constraint::Min(4),
        bordered(&bar),
    ])
    .areas(frame.area());
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(middle);

    panel(frame, top, "Wireless lab reader", about);
    panel(frame, left, "Bluetooth", bluetooth);
    panel(
        frame,
        right,
        "NFC",
        vec![
            Line::from(vec![label("state       "), Span::raw(nfc(reader.nfc))]),
            Line::from(vec![
                label("card        "),
                Span::raw(
                    reader
                        .card
                        .as_ref()
                        .map_or_else(|| "none".to_owned(), ToString::to_string),
                ),
            ]),
            Line::from(vec![label("last        "), verdict(reader.last_nfc)]),
        ],
    );

    // The newest lines that fit, oldest at the top.
    let room = usize::from(log.height.saturating_sub(2));
    let skip = reader.notes().len().saturating_sub(room);
    let lines = reader.notes().skip(skip).map(note_line).collect::<Vec<_>>();
    let title = kept.map_or_else(
        || " Log ".to_owned(),
        |path| format!(" Log, kept in {path} "),
    );
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(Block::bordered().title(title)),
        log,
    );

    let title = match typing.map(|typing| typing.entry) {
        Some(Entry::Passphrase) => " Passphrase: Enter enrols, Esc cancels ",
        Some(Entry::Place) => " Place: Enter sets it, or clears it if empty; Esc cancels ",
        None => " Keys ",
    };
    frame.render_widget(
        Paragraph::new(bar).block(Block::bordered().title(title)),
        bottom,
    );
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::reader::Phone;
    use lab_protocol::{bridge::FromBridge, ranging::Distance};
    use ratatui::{Terminal, backend::TestBackend};

    fn rendered(reader: &Reader, recording: Option<&str>, typing: Option<&Typing>) -> String {
        shown_with(
            reader,
            &Shown {
                bridge: "simulated",
                recording,
                log: None,
                typing,
            },
        )
    }

    fn shown_with(reader: &Reader, shown: &Shown) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal.draw(|frame| draw(frame, reader, shown)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        buffer
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }

    #[test]
    fn the_screen_shows_the_state_and_the_keys() {
        let mut reader = Reader::default();
        reader.say("a line in the log");
        let screen = rendered(&reader, None, None);
        for expected in [
            "Wireless lab reader",
            "has not answered yet",
            "0 granted",
            "Bluetooth",
            "idle",
            "NFC",
            "a line in the log",
            " q  quit ",
        ] {
            assert!(screen.contains(expected), "missing {expected:?}");
        }
    }

    #[test]
    fn the_log_shows_when_each_line_was_said_and_where_it_is_kept() {
        let mut reader = Reader::default();
        reader.clock(Duration::from_millis(12_340));
        reader.say_as(Tone::Good, "bluetooth: phone 0: granted");
        let shown = Shown {
            bridge: "simulated",
            recording: None,
            log: Some(".tmp/lab/session.log"),
            typing: None,
        };
        let screen = shown_with(&reader, &shown);
        assert!(screen.contains("12.34 bluetooth: phone 0: granted"));
        assert!(screen.contains("Log, kept in .tmp/lab/session.log"));
    }

    #[test]
    fn a_line_is_coloured_by_what_it_is_about_and_how_it_went() {
        let note = |tone, text: &str| Note {
            at: Duration::ZERO,
            tone,
            text: text.to_owned(),
        };
        let granted = note_line(&note(Tone::Good, "bluetooth: phone 0: granted"));
        assert_eq!(granted.spans[2].content, "bluetooth:");
        assert_eq!(granted.spans[2].style.fg, Some(Color::Cyan));
        assert_eq!(granted.spans[3].content, " phone 0: granted");
        assert_eq!(granted.spans[3].style.fg, Some(Color::Green));

        let unprefixed = note_line(&note(Tone::Odd, "touched, with no phone waiting"));
        assert_eq!(unprefixed.spans[2].style.fg, Some(Color::Yellow));
    }

    #[test]
    fn a_key_reads_as_a_pill_of_the_key_and_what_it_does() {
        let [key, does, gap] = pill('q', "quit");
        assert_eq!(key.content, " q ");
        assert!(key.style.add_modifier.contains(Modifier::BOLD));
        assert_eq!(does.content, " quit ");
        assert_ne!(key.style.bg, None);
        assert_ne!(does.style.bg, None);
        assert_ne!(key.style.bg, does.style.bg, "the two halves share a ground");
        assert_eq!(gap.style.bg, None);

        let spans = |rows: Vec<Line>| rows.iter().map(|row| row.spans.len()).sum::<usize>();
        let plain = spans(keys(false, 200));
        assert_eq!(spans(keys(true, 200)), plain + 3, "a recording adds a pill");
    }

    #[test]
    fn keys_that_do_not_fit_go_on_another_row_whole() {
        assert_eq!(keys(false, 200).len(), 1);
        let rows = keys(false, 40);
        assert!(rows.len() > 1);
        for row in &rows {
            // The gap after the last pill may hang over the edge.
            assert!(row.width() <= 41, "{row:?}");
            assert_eq!(row.spans.len() % 3, 0, "a pill was split");
        }
        // Too narrow for even one: a row each, clipped, but none empty.
        assert!(keys(false, 3).iter().all(|row| !row.spans.is_empty()));
    }

    #[test]
    fn the_screen_shows_the_distance_and_the_rule() {
        assert!(rendered(&Reader::default(), None, None).contains("no radio"));
        let mut reader = Reader::new(true);
        reader.ranging = Some(Phone::FIRST.next());
        reader.distance = Some(Distance::from_centimetres(142));
        reader.approach = true;
        let screen = rendered(&reader, None, None);
        assert!(screen.contains("phone 1: 1.42 m"));
        assert!(screen.contains("challenges within 100 cm"));
    }

    #[test]
    fn a_phone_that_is_measured_shows_both_strengths() {
        let mut reader = Reader::new(true);
        let mut no_challenge = || unreachable!("nothing here asks for one");
        for report in [
            FromBridge::BleConnected,
            FromBridge::SignalAtReader(SignalStrength::from_dbm(-52)),
        ] {
            reader.report(report, &mut no_challenge);
        }
        assert!(rendered(&reader, None, None).contains("here -52 dBm, at the phone none"));

        let heard = FromBridge::SignalAtPhone(SignalStrength::from_dbm(-127));
        reader.report(heard, &mut no_challenge);
        assert!(rendered(&reader, None, None).contains("here -52 dBm, at the phone -127 dBm"));
    }

    #[test]
    fn a_recording_shows_how_it_goes_and_its_key() {
        let reader = Reader::default();
        assert!(!rendered(&reader, None, None).contains(" l  place "));
        let screen = rendered(&reader, Some("12 readings, now at 3 m"), None);
        assert!(screen.contains("12 readings, now at 3 m"));
        assert!(screen.contains(" l  place "));
    }

    #[test]
    fn typing_replaces_the_keys() {
        for (entry, title) in [
            (Entry::Passphrase, "Passphrase: Enter enrols"),
            (Entry::Place, "Place: Enter sets it"),
        ] {
            let words = "some words".to_owned();
            let screen = rendered(&Reader::default(), None, Some(&Typing { entry, words }));
            assert!(screen.contains("some words_"));
            assert!(screen.contains(title));
            assert!(!screen.contains(" q  quit "));
        }
    }
}
