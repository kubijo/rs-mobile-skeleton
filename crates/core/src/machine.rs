//! The example: a lock that opens on request
//! and closes again on its own a little later.
//!
//! "Later" needs a timer, and timers belong to the platform.
//! So the machine asks for one and waits to be told it fired.
//! Whatever else a real app needs goes the same way:
//! an effect out, an event back.

use std::time::Duration;

/// How long the lock stays open.
///
/// On CI's emulator the UI walk has needed
/// 5.4 seconds to close it early.
pub const RELOCK_AFTER: Duration = Duration::from_secs(10);

/// Tells a timer from an earlier one that fires late.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimerId(u64);

uniffi::custom_newtype!(TimerId, u64);

/// Something that happened outside the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Event {
    /// The user asked to open the lock, or to close it early.
    ToggleRequested,
    TimerFired {
        id: TimerId,
    },
}

/// Something the platform is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Effect {
    /// Report [`Event::TimerFired`] with
    /// this `id` once `after` has passed.
    StartTimer {
        id: TimerId,
        after: Duration,
    },
    CancelTimer {
        id: TimerId,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LockState {
    Locked,
    Unlocked,
}

/// Everything the screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct ViewState {
    pub lock: LockState,
    /// Since the app started.
    pub unlock_count: u32,
    /// While unlocked, how long the lock stays open in total.
    pub relocks_after: Option<Duration>,
}

/// What to show after an event, and what to do about it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Step {
    pub view: ViewState,
    pub effects: Vec<Effect>,
}

#[derive(Debug, Default)]
pub struct Machine {
    /// Present exactly while the lock is open.
    pending_relock: Option<TimerId>,
    unlock_count: u32,
    timers_issued: u64,
}

impl Machine {
    #[must_use]
    pub fn view(&self) -> ViewState {
        let unlocked = self.pending_relock.is_some();
        ViewState {
            lock: if unlocked {
                LockState::Unlocked
            } else {
                LockState::Locked
            },
            unlock_count: self.unlock_count,
            relocks_after: unlocked.then_some(RELOCK_AFTER),
        }
    }

    pub fn handle(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::ToggleRequested => {
                if let Some(id) = self.pending_relock.take() {
                    return vec![Effect::CancelTimer { id }];
                }
                let id = self.next_timer();
                self.pending_relock = Some(id);
                self.unlock_count = self.unlock_count.saturating_add(1);
                vec![Effect::StartTimer {
                    id,
                    after: RELOCK_AFTER,
                }]
            }
            Event::TimerFired { id } => {
                // A cancelled timer can still fire on the platform's side.
                if self.pending_relock == Some(id) {
                    self.pending_relock = None;
                }
                Vec::new()
            }
        }
    }

    fn next_timer(&mut self) -> TimerId {
        self.timers_issued += 1;
        TimerId(self.timers_issued)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started_timer(effects: &[Effect]) -> TimerId {
        match effects {
            [Effect::StartTimer { id, after }] => {
                assert_eq!(*after, RELOCK_AFTER);
                *id
            }
            other => panic!("expected one started timer, got {other:?}"),
        }
    }

    #[test]
    fn it_starts_locked_and_asks_for_nothing() {
        let machine = Machine::default();
        assert_eq!(
            machine.view(),
            ViewState {
                lock: LockState::Locked,
                unlock_count: 0,
                relocks_after: None
            }
        );
    }

    #[test]
    fn a_request_opens_the_lock_and_asks_for_a_timer() {
        let mut machine = Machine::default();
        started_timer(&machine.handle(Event::ToggleRequested));
        assert_eq!(
            machine.view(),
            ViewState {
                lock: LockState::Unlocked,
                unlock_count: 1,
                relocks_after: Some(RELOCK_AFTER)
            }
        );
    }

    #[test]
    fn the_timer_closes_the_lock() {
        let mut machine = Machine::default();
        let id = started_timer(&machine.handle(Event::ToggleRequested));
        assert_eq!(machine.handle(Event::TimerFired { id }), []);
        assert_eq!(machine.view().lock, LockState::Locked);
        assert_eq!(machine.view().unlock_count, 1);
    }

    #[test]
    fn a_second_request_closes_it_early_and_cancels_the_timer() {
        let mut machine = Machine::default();
        let id = started_timer(&machine.handle(Event::ToggleRequested));
        assert_eq!(
            machine.handle(Event::ToggleRequested),
            [Effect::CancelTimer { id }]
        );
        assert_eq!(machine.view().lock, LockState::Locked);
    }

    #[test]
    fn a_cancelled_timer_that_fires_anyway_does_not_close_a_later_opening() {
        let mut machine = Machine::default();
        let first = started_timer(&machine.handle(Event::ToggleRequested));
        machine.handle(Event::ToggleRequested);
        let second = started_timer(&machine.handle(Event::ToggleRequested));
        assert_ne!(first, second);

        machine.handle(Event::TimerFired { id: first });
        assert_eq!(machine.view().lock, LockState::Unlocked);

        machine.handle(Event::TimerFired { id: second });
        assert_eq!(machine.view().lock, LockState::Locked);
        assert_eq!(machine.view().unlock_count, 2);
    }

    #[test]
    fn a_timer_firing_while_locked_changes_nothing() {
        let mut machine = Machine::default();
        assert_eq!(machine.handle(Event::TimerFired { id: TimerId(99) }), []);
        assert_eq!(machine.view().lock, LockState::Locked);
    }
}
