//! The harness's screen.

use lab_protocol::Verdict;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
};

use crate::reader::{Bluetooth, Nfc, Reader};

/// What the operator is typing, when a key has opened the passphrase line.
pub type Typing<'a> = Option<&'a str>;

/// How many connected phones the Bluetooth panel lists before it stops growing.
const MAX_PHONE_LINES: usize = 6;

const KEYS: &str =
    "a advertise   c challenge   d drop phone   n nfc poll   t automatic   p passphrase   q quit";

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
        Nfc::Challenged => "challenge sent, waiting",
        Nfc::Telling => "telling the card the verdict",
        Nfc::Done => "done; card still in the field",
    }
}

fn panel(frame: &mut Frame, area: Rect, title: &str, lines: Vec<Line>) {
    let block = Block::bordered().title(format!(" {title} "));
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// The Bluetooth panel: the reader's settings, then a line for each connected phone.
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
    }
    lines
}

/// Draws everything.
pub fn draw(frame: &mut Frame, reader: &Reader, bridge: &str, typing: Typing) {
    // The Bluetooth panel grows by a line for each connected phone, up to a handful.
    let phones = u16::try_from(reader.phones.len().min(MAX_PHONE_LINES)).unwrap_or(0);
    let [top, middle, log, bottom] = Layout::vertical([
        Constraint::Length(5),
        Constraint::Length(5 + phones.max(1)),
        Constraint::Min(4),
        Constraint::Length(3),
    ])
    .areas(frame.area());
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(middle);

    let framing = match reader.bridge {
        Some(version) => format!("framing {version}"),
        None => "has not answered yet".to_owned(),
    };
    panel(
        frame,
        top,
        "Wireless lab reader",
        vec![
            Line::from(vec![
                label("bridge      "),
                Span::raw(format!("{bridge}, {framing}")),
            ]),
            Line::from(vec![label("enrolled    "), Span::raw(reader.enrolled())]),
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
        ],
    );

    panel(frame, left, "Bluetooth", bluetooth_lines(reader));
    panel(
        frame,
        right,
        "NFC",
        vec![
            Line::from(vec![label("state       "), Span::raw(nfc(reader.nfc))]),
            Line::from(vec![
                label("card        "),
                Span::raw(reader.card.as_deref().unwrap_or("none")),
            ]),
            Line::from(vec![label("last        "), verdict(reader.last_nfc)]),
        ],
    );

    // The newest lines that fit, oldest at the top.
    let room = usize::from(log.height.saturating_sub(2));
    let skip = reader.log().len().saturating_sub(room);
    let lines = reader.log().skip(skip).map(Line::from).collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(Block::bordered().title(" Log ")),
        log,
    );

    let (title, text) = match typing {
        Some(typed) => (
            " Passphrase: Enter enrols, Esc cancels ",
            Line::from(format!("{typed}_")),
        ),
        None => (" Keys ", Line::from(KEYS)),
    };
    frame.render_widget(
        Paragraph::new(text).block(Block::bordered().title(title)),
        bottom,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    fn rendered(reader: &Reader, typing: Typing) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal
            .draw(|frame| draw(frame, reader, "simulated", typing))
            .unwrap();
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
        let screen = rendered(&reader, None);
        for expected in [
            "Wireless lab reader",
            "has not answered yet",
            "0 granted",
            "Bluetooth",
            "idle",
            "NFC",
            "a line in the log",
            "q quit",
        ] {
            assert!(screen.contains(expected), "missing {expected:?}");
        }
    }

    #[test]
    fn typing_replaces_the_keys() {
        let screen = rendered(&Reader::default(), Some("secret words"));
        assert!(screen.contains("secret words_"));
        assert!(!screen.contains("q quit"));
    }
}
