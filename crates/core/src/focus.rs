//! The example: a timer for working without interruption.
//!
//! A session is kept as the moment it ends, not as the time it has left.
//! So nothing has to keep running for it to end on time:
//! whoever looks next, however late, finds it finished.
//!
//! The platform keeps the text, wakes the app and shows things outside it.
//! Whatever else a real app needs goes the same way:
//! an effect out, an event back.

use std::{
    collections::BTreeMap,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

/// The version of the kept text that this build writes.
pub const VERSION: u32 = 1;

const SECONDS_PER_MINUTE: u64 = 60;
const SECONDS_PER_DAY: i64 = 24 * 60 * 60;

/// The shortest is for trying the app out, and for its UI walk.
pub const LENGTHS: [Duration; 3] = [
    Duration::from_mins(1),
    Duration::from_mins(25),
    Duration::from_mins(50),
];
const USUAL_LENGTH: Duration = LENGTHS[1];

/// How many days back finished sessions are kept.
const KEPT_DAYS: i64 = 90;

const STOP: &str = "Stop";

/// How far the local time is ahead of UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UtcOffset(i32);

uniffi::custom_newtype!(UtcOffset, i32);

impl UtcOffset {
    #[must_use]
    pub const fn seconds(seconds: i32) -> Self {
        Self(seconds)
    }
}

/// A point in time, and the offset that tells which day it falls on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct Moment {
    pub at: SystemTime,
    pub offset: UtcOffset,
}

/// A day on the local calendar, counted from the first of 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Day(i64);

impl Moment {
    fn day(self) -> Day {
        let local = EpochMillis::from(self.at).0.div_euclid(1_000) + i64::from(self.offset.0);
        Day(local.div_euclid(SECONDS_PER_DAY))
    }

    /// When the next local day starts, as long as the offset stays the same.
    fn next_midnight(self) -> SystemTime {
        let local = (self.day().0 + 1) * SECONDS_PER_DAY;
        EpochMillis((local - i64::from(self.offset.0)) * 1_000).into()
    }
}

/// The form in which a point in time is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct EpochMillis(i64);

impl From<SystemTime> for EpochMillis {
    fn from(time: SystemTime) -> Self {
        let millis = |span: Duration| i64::try_from(span.as_millis()).unwrap_or(i64::MAX);
        Self(match time.duration_since(UNIX_EPOCH) {
            Ok(after) => millis(after),
            Err(before) => -millis(before.duration()),
        })
    }
}

impl From<EpochMillis> for SystemTime {
    fn from(EpochMillis(millis): EpochMillis) -> Self {
        let span = Duration::from_millis(millis.unsigned_abs());
        if millis < 0 {
            UNIX_EPOCH - span
        } else {
            UNIX_EPOCH + span
        }
    }
}

/// Something the person did, or that happened to the device.
///
/// Starting and stopping are two events and not one that toggles,
/// so that a widget which is behind cannot do the opposite of what it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FocusEvent {
    StartRequested,
    /// The session counts for nothing.
    StopRequested,
    /// For the next session.
    LengthChosen {
        length: Duration,
    },
    AnnouncementsSwitched {
        on: bool,
    },
    /// The app started, was woken, or may have lost what it asked for earlier,
    /// as it does when the device restarts.
    Resumed,
}

/// Something the platform is asked to do.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum FocusEffect {
    /// Keep `text` for the app's next start, over what was there.
    Save {
        text: String,
    },
    /// At `at`, closed or not, say `announcement`
    /// and report [`FocusEvent::Resumed`] if the system allows it.
    /// It takes the place of an earlier one.
    WakeAt {
        at: SystemTime,
        announcement: Option<Announcement>,
    },
    CancelWake,
    /// Show the session outside the app, or correct what is shown.
    /// `stop` is what a button that stops it says.
    ShowSession {
        session: Session,
        stop: String,
    },
    HideSession,
    /// Draw the widgets and the like again, from the text last saved.
    RefreshSurfaces,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Announcement {
    pub title: String,
    pub text: String,
}

/// The session that is running.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Session {
    pub title: String,
    pub started: SystemTime,
    pub ends: SystemTime,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LengthChoice {
    pub length: Duration,
    pub title: String,
    pub chosen: bool,
}

/// The sessions finished on one day.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DayView {
    pub title: String,
    pub summary: String,
}

/// Everything there is to show, inside the app and outside it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FocusView {
    pub title: String,
    pub session: Option<Session>,
    /// What the one button does: it stops a running session and starts one otherwise.
    pub action: String,
    /// How many sessions were finished today.
    pub today: String,
    pub lengths: Vec<LengthChoice>,
    pub announces: bool,
    /// The newest first, without the days on which nothing was finished.
    pub days: Vec<DayView>,
}

/// What to show after an event, and what to do about it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FocusStep {
    pub view: FocusView,
    pub effects: Vec<FocusEffect>,
}

/// What to show from one point in time until the next frame's.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FocusFrame {
    pub from: SystemTime,
    pub view: FocusView,
}

/// What to show now and at each later change that can be foreseen,
/// for what is drawn ahead of time and without the app.
///
/// `stored` is the text last saved, if any was.
#[uniffi::export]
#[must_use]
// The bindings hand strings over by value.
#[allow(clippy::needless_pass_by_value)]
pub fn focus_ahead(stored: Option<String>, now: Moment) -> Vec<FocusFrame> {
    let mut machine = FocusMachine::open(stored.as_deref());
    machine.settle(now.at);
    let mut changes = vec![now.at, now.next_midnight()];
    changes.extend(machine.state.running.map(|it| SystemTime::from(it.ends)));
    changes.sort();
    changes
        .into_iter()
        .map(|from| {
            machine.settle(from);
            let moment = Moment { at: from, ..now };
            FocusFrame {
                from,
                view: machine.view(moment),
            }
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Running {
    ends: EpochMillis,
    length_s: u64,
}

impl Running {
    fn length(self) -> Duration {
        Duration::from_secs(self.length_s)
    }

    fn session(self) -> Session {
        let ends = SystemTime::from(self.ends);
        Session {
            title: "Focusing".to_owned(),
            started: ends - self.length(),
            ends,
        }
    }

    fn announcement(self) -> Announcement {
        Announcement {
            title: "Session finished".to_owned(),
            text: format!("You focused for {}.", in_minutes(self.length())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Finished {
    ended: EpochMillis,
    length_s: u64,
}

/// What is kept, as JSON.
///
/// To change its shape, leave this one here, add the new one, raise [`VERSION`],
/// and give [`FocusMachine::open`] an arm that turns old into new.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct V1 {
    version: u32,
    length_s: u64,
    announces: bool,
    running: Option<Running>,
    /// The oldest first.
    finished: Vec<Finished>,
}

impl Default for V1 {
    fn default() -> Self {
        Self {
            version: VERSION,
            length_s: USUAL_LENGTH.as_secs(),
            announces: false,
            running: None,
            finished: Vec::new(),
        }
    }
}

#[derive(Debug, Default)]
pub struct FocusMachine {
    state: V1,
}

impl FocusMachine {
    /// Text that is unreadable, or from a newer build, counts as none.
    /// It is written over only once something changes, in case that build comes back.
    #[must_use]
    pub fn open(stored: Option<&str>) -> Self {
        let mut state = stored
            .and_then(|text| serde_json::from_str::<V1>(text).ok())
            .filter(|state| state.version == VERSION)
            .unwrap_or_default();
        // An earlier build may have offered other lengths.
        if !LENGTHS.contains(&Duration::from_secs(state.length_s)) {
            state.length_s = USUAL_LENGTH.as_secs();
        }
        Self { state }
    }

    pub fn handle(&mut self, event: FocusEvent, now: Moment) -> FocusStep {
        let before = self.state.clone();
        self.settle(now.at);
        let mut stopped = false;

        match event {
            FocusEvent::StartRequested if self.state.running.is_none() => {
                let length_s = self.state.length_s;
                self.state.running = Some(Running {
                    ends: (now.at + Duration::from_secs(length_s)).into(),
                    length_s,
                });
            }
            FocusEvent::StopRequested => stopped = self.state.running.take().is_some(),
            FocusEvent::LengthChosen { length } if LENGTHS.contains(&length) => {
                self.state.length_s = length.as_secs();
            }
            FocusEvent::AnnouncementsSwitched { on } => self.state.announces = on,
            FocusEvent::StartRequested | FocusEvent::LengthChosen { .. } | FocusEvent::Resumed => {}
        }

        let resumed = event == FocusEvent::Resumed;
        let changed = self.state != before;
        let mut effects = Vec::new();
        if changed {
            self.forget_old(now);
            effects.push(self.save());
        }
        if stopped {
            effects.push(FocusEffect::CancelWake);
        }
        match self.state.running {
            Some(running) => {
                let moved = before.running != Some(running);
                if resumed || moved || before.announces != self.state.announces {
                    effects.push(FocusEffect::WakeAt {
                        at: running.ends.into(),
                        announcement: self.state.announces.then(|| running.announcement()),
                    });
                }
                if resumed || moved {
                    effects.push(FocusEffect::ShowSession {
                        session: running.session(),
                        stop: STOP.to_owned(),
                    });
                }
            }
            // A session that ended by itself keeps its wake,
            // which may still have the end to announce.
            None if resumed || before.running.is_some() => effects.push(FocusEffect::HideSession),
            None => {}
        }
        if resumed || changed {
            effects.push(FocusEffect::RefreshSurfaces);
        }
        FocusStep {
            view: self.view(now),
            effects,
        }
    }

    /// Records a session whose end has passed as finished at that end.
    fn settle(&mut self, now: SystemTime) {
        let Some(running) = &mut self.state.running else {
            return;
        };
        if running.ends <= now.into() {
            self.state.finished.push(Finished {
                ended: running.ends,
                length_s: running.length_s,
            });
            self.state.running = None;
        } else {
            // Once the device's clock was set back, more would be left than the whole session.
            let latest = EpochMillis::from(now + running.length());
            running.ends = running.ends.min(latest);
        }
    }

    fn forget_old(&mut self, now: Moment) {
        let Day(today) = now.day();
        self.state
            .finished
            .retain(|finished| today - finished.day(now.offset).0 < KEPT_DAYS);
    }

    fn save(&self) -> FocusEffect {
        FocusEffect::Save {
            // A struct of plain fields cannot fail to serialise.
            text: serde_json::to_string(&self.state).unwrap_or_default(),
        }
    }

    fn view(&self, now: Moment) -> FocusView {
        let session = self.state.running.map(Running::session);
        let chosen = Duration::from_secs(self.state.length_s);
        let days = self.days(now);
        FocusView {
            title: match &session {
                Some(session) => session.title.clone(),
                None => "Ready to focus".to_owned(),
            },
            action: match &session {
                Some(_) => STOP.to_owned(),
                None => format!("Start {}", in_minutes(chosen)),
            },
            session,
            today: format!("Today: {}", days.get(&0).map_or(0, |day| day.count)),
            lengths: LENGTHS
                .into_iter()
                .map(|length| LengthChoice {
                    length,
                    title: in_minutes(length),
                    chosen: length == chosen,
                })
                .collect(),
            announces: self.state.announces,
            days: days.iter().map(|(&ago, day)| day.view(ago)).collect(),
        }
    }

    /// By how many days ago each was.
    fn days(&self, now: Moment) -> BTreeMap<i64, DayTotal> {
        let Day(today) = now.day();
        let mut days = BTreeMap::<i64, DayTotal>::new();
        for finished in &self.state.finished {
            // After the clock was set back, some lie ahead.
            let ago = (today - finished.day(now.offset).0).max(0);
            let day = days.entry(ago).or_default();
            day.count += 1;
            day.focused += Duration::from_secs(finished.length_s);
        }
        days
    }
}

impl Finished {
    /// By the offset the device has now, wherever it was then.
    fn day(self, offset: UtcOffset) -> Day {
        let at = self.ended.into();
        Moment { at, offset }.day()
    }
}

#[derive(Debug, Default)]
struct DayTotal {
    count: u32,
    focused: Duration,
}

impl DayTotal {
    fn view(&self, ago: i64) -> DayView {
        let sessions = if self.count == 1 {
            "1 session".to_owned()
        } else {
            format!("{} sessions", self.count)
        };
        DayView {
            title: match ago {
                0 => "Today".to_owned(),
                1 => "Yesterday".to_owned(),
                _ => format!("{ago} days ago"),
            },
            summary: format!("{sessions}, {}", in_minutes(self.focused)),
        }
    }
}

fn in_minutes(span: Duration) -> String {
    format!("{} min", span.as_secs() / SECONDS_PER_MINUTE)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_hours(1);
    const DAY: Duration = Duration::from_hours(24);
    const PRAGUE: UtcOffset = UtcOffset::seconds(3_600);

    const fn minutes(count: u64) -> Duration {
        Duration::from_mins(count)
    }

    /// Noon in Prague, on a winter's day.
    fn noon() -> Moment {
        Moment {
            at: UNIX_EPOCH + 20_000 * DAY + 11 * HOUR,
            offset: PRAGUE,
        }
    }

    fn later(moment: Moment, by: Duration) -> Moment {
        Moment {
            at: moment.at + by,
            ..moment
        }
    }

    fn saved(step: &FocusStep) -> &str {
        step.effects
            .iter()
            .find_map(|effect| match effect {
                FocusEffect::Save { text } => Some(text.as_str()),
                _ => None,
            })
            .expect("the step saves")
    }

    /// The effects but for the saving, whose text is long.
    fn asked(step: &FocusStep) -> Vec<&FocusEffect> {
        step.effects
            .iter()
            .filter(|effect| !matches!(effect, FocusEffect::Save { .. }))
            .collect()
    }

    fn started(now: Moment) -> (FocusMachine, FocusStep) {
        let mut machine = FocusMachine::default();
        let step = machine.handle(FocusEvent::StartRequested, now);
        (machine, step)
    }

    fn day_titles(view: &FocusView) -> Vec<&str> {
        view.days.iter().map(|day| day.title.as_str()).collect()
    }

    #[test]
    fn it_starts_idle_and_keeps_nothing_yet() {
        let step = FocusMachine::default().handle(FocusEvent::Resumed, noon());
        assert_eq!(step.view.session, None);
        assert_eq!(step.view.action, "Start 25 min");
        assert_eq!(step.view.today, "Today: 0");
        assert_eq!(
            step.effects,
            [FocusEffect::HideSession, FocusEffect::RefreshSurfaces]
        );
    }

    #[test]
    fn a_start_asks_for_a_wake_at_the_end() {
        let now = noon();
        let (_, step) = started(now);
        let session = step.view.session.clone().expect("a session runs");
        assert_eq!(session.started, now.at);
        assert_eq!(session.ends, now.at + minutes(25));
        assert_eq!(step.view.action, "Stop");
        assert_eq!(
            asked(&step),
            [
                &FocusEffect::WakeAt {
                    at: session.ends,
                    announcement: None
                },
                &FocusEffect::ShowSession {
                    session,
                    stop: step.view.action.clone()
                },
                &FocusEffect::RefreshSurfaces,
            ]
        );
    }

    #[test]
    fn a_second_start_changes_nothing() {
        let now = noon();
        let (mut machine, first) = started(now);
        let step = machine.handle(FocusEvent::StartRequested, later(now, minutes(5)));
        assert_eq!(step.view.session, first.view.session);
        assert_eq!(step.effects, []);
    }

    #[test]
    fn a_stopped_session_counts_for_nothing() {
        let now = noon();
        let (mut machine, _) = started(now);
        let step = machine.handle(FocusEvent::StopRequested, later(now, minutes(5)));
        assert_eq!(step.view.session, None);
        assert_eq!(step.view.today, "Today: 0");
        assert_eq!(
            asked(&step),
            [
                &FocusEffect::CancelWake,
                &FocusEffect::HideSession,
                &FocusEffect::RefreshSurfaces
            ]
        );
    }

    #[test]
    fn a_stop_that_comes_after_the_end_takes_nothing_away() {
        let now = noon();
        let (mut machine, _) = started(now);
        let step = machine.handle(FocusEvent::StopRequested, later(now, minutes(26)));
        assert_eq!(step.view.today, "Today: 1");
        assert!(
            !step.effects.contains(&FocusEffect::CancelWake),
            "the wake may still have the end to announce"
        );

        let step = machine.handle(FocusEvent::StopRequested, later(now, minutes(27)));
        assert_eq!(step.view.session, None, "a stop never starts a session");
        assert_eq!(step.effects, []);
    }

    #[test]
    fn a_session_noticed_days_late_ended_when_it_should_have() {
        let now = noon();
        let (_, step) = started(now);
        let mut reopened = FocusMachine::open(Some(saved(&step)));
        let step = reopened.handle(FocusEvent::Resumed, later(now, 2 * DAY));
        assert_eq!(step.view.today, "Today: 0");
        assert_eq!(day_titles(&step.view), ["2 days ago"]);
        assert_eq!(step.view.days[0].summary, "1 session, 25 min");
    }

    #[test]
    fn a_restart_asks_again_for_what_a_session_needs() {
        let now = noon();
        let (_, first) = started(now);
        let mut reopened = FocusMachine::open(Some(saved(&first)));
        for after in [minutes(5), minutes(6)] {
            let step = reopened.handle(FocusEvent::Resumed, later(now, after));
            assert_eq!(step.effects.iter().collect::<Vec<_>>(), asked(&first));
        }
    }

    #[test]
    fn a_clock_set_back_leaves_no_more_than_the_whole_session() {
        let now = noon();
        let (mut machine, _) = started(now);
        let earlier = Moment {
            at: now.at - DAY,
            ..now
        };
        let step = machine.handle(FocusEvent::Resumed, earlier);
        let session = step.view.session.expect("it still runs");
        assert_eq!(session.ends, earlier.at + minutes(25));
    }

    #[test]
    fn an_end_is_announced_only_when_asked_for() {
        let now = noon();
        let (mut machine, _) = started(now);
        let switched = FocusEvent::AnnouncementsSwitched { on: true };
        let step = machine.handle(switched, later(now, minutes(1)));
        let [
            FocusEffect::WakeAt {
                at,
                announcement: Some(announcement),
            },
            FocusEffect::RefreshSurfaces,
        ] = asked(&step)[..]
        else {
            panic!("expected one wake that announces, got {:?}", step.effects);
        };
        assert_eq!(*at, now.at + minutes(25));
        assert_eq!(announcement.text, "You focused for 25 min.");
    }

    #[test]
    fn a_chosen_length_is_for_the_next_session() {
        let now = noon();
        let (mut machine, first) = started(now);
        let length = minutes(50);
        let step = machine.handle(FocusEvent::LengthChosen { length }, now);
        assert_eq!(step.view.session, first.view.session);

        machine.handle(FocusEvent::StopRequested, now);
        let step = machine.handle(FocusEvent::StartRequested, now);
        let session = step.view.session.expect("a session runs");
        assert_eq!(session.ends, now.at + length);
    }

    #[test]
    fn a_length_that_is_not_offered_is_not_taken() {
        let length = minutes(7);
        let step = FocusMachine::default().handle(FocusEvent::LengthChosen { length }, noon());
        assert_eq!(step.view.action, "Start 25 min");
        assert_eq!(step.effects, []);
    }

    #[test]
    fn a_kept_length_that_is_no_longer_offered_gives_way_to_the_usual_one() {
        let kept = r#"{"version":1,"length_s":420,"announces":true,"running":null,"finished":[]}"#;
        let step = FocusMachine::open(Some(kept)).handle(FocusEvent::Resumed, noon());
        assert_eq!(step.view.action, "Start 25 min");
        assert!(step.view.announces, "the rest is taken as it is");
    }

    #[test]
    fn a_day_changes_at_local_midnight() {
        let now = noon();
        let (mut machine, _) = started(now);
        machine.handle(FocusEvent::Resumed, later(now, minutes(25)));

        let step = machine.handle(FocusEvent::Resumed, later(now, minutes(12 * 60 - 1)));
        assert_eq!(day_titles(&step.view), ["Today"]);
        let step = machine.handle(FocusEvent::Resumed, later(now, 12 * HOUR));
        assert_eq!(day_titles(&step.view), ["Yesterday"]);
    }

    #[test]
    fn old_sessions_are_forgotten() {
        let now = noon();
        let (mut machine, _) = started(now);
        machine.handle(FocusEvent::Resumed, later(now, HOUR));
        let step = machine.handle(FocusEvent::StartRequested, later(now, 90 * DAY));
        assert_eq!(step.view.days, []);
    }

    #[test]
    fn a_newer_builds_text_is_left_alone_until_something_changes() {
        let newer = r#"{"version":2,"length_s":60,"announces":true,"running":null,"finished":[]}"#;
        let mut machine = FocusMachine::open(Some(newer));
        let step = machine.handle(FocusEvent::Resumed, noon());
        assert_eq!(step.view.action, "Start 25 min");
        assert_eq!(asked(&step).len(), step.effects.len(), "nothing is saved");
    }

    #[test]
    fn what_lies_ahead_is_the_end_and_then_midnight() {
        let now = noon();
        let (_, step) = started(now);
        let frames = focus_ahead(Some(saved(&step).to_owned()), now);
        let midnight = now.at + 12 * HOUR;
        let times: Vec<SystemTime> = frames.iter().map(|frame| frame.from).collect();
        assert_eq!(times, [now.at, now.at + minutes(25), midnight]);

        let shown: Vec<(&str, &str)> = frames
            .iter()
            .map(|frame| (frame.view.action.as_str(), frame.view.today.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("Stop", "Today: 0"),
                ("Start 25 min", "Today: 1"),
                ("Start 25 min", "Today: 0"),
            ]
        );
    }

    #[test]
    fn without_a_session_only_midnight_lies_ahead() {
        let frames = focus_ahead(None, noon());
        assert_eq!(frames.len(), 2);
    }
}
