//! The state machine. Events come in, effects go out, and nothing here touches the outside world.
//!
//! The example is a lock that opens on request and closes again on its own a little later.
//! Closing "later" needs a timer, and timers belong to the platform, so the machine only asks
//! for one and waits to be told it fired. Bluetooth, storage and the network follow the same
//! shape in a real app: an effect out, an event back.

use std::time::Duration;

/// How long the lock stays open before it closes again on its own.
pub const RELOCK_AFTER: Duration = Duration::from_secs(5);

/// Names one timer the machine asked for, so a late firing of an old one can be told apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimerId(u64);

uniffi::custom_newtype!(TimerId, u64);

/// Something that happened outside and that the machine should know about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Event {
    /// The user asked to open the lock, or to close it early.
    ToggleRequested,
    /// A timer the machine asked for has run out.
    TimerFired { id: TimerId },
}

/// Something the machine wants done and cannot do itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Effect {
    /// Report [`Event::TimerFired`] with this `id` once `after` has passed.
    StartTimer { id: TimerId, after: Duration },
    /// Forget the timer; its firing is no longer wanted.
    CancelTimer { id: TimerId },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LockState {
    Locked,
    Unlocked,
}

/// Everything a shell needs to draw the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct ViewModel {
    pub state: LockState,
    /// How many times the lock has been opened since the app started.
    pub unlock_count: u32,
    /// While unlocked, how long the lock stays open in total.
    pub relocks_after: Option<Duration>,
}

/// The outcome of one event: what to show now, and what to do next.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Step {
    pub view: ViewModel,
    pub effects: Vec<Effect>,
}

#[derive(Debug, Default)]
pub struct Machine {
    /// The timer that will close the lock. Present exactly while the lock is open.
    pending_relock: Option<TimerId>,
    unlock_count: u32,
    timers_issued: u64,
}

impl Machine {
    #[must_use]
    pub fn view(&self) -> ViewModel {
        let unlocked = self.pending_relock.is_some();
        ViewModel {
            state: if unlocked {
                LockState::Unlocked
            } else {
                LockState::Locked
            },
            unlock_count: self.unlock_count,
            relocks_after: unlocked.then_some(RELOCK_AFTER),
        }
    }

    /// Applies `event` and returns what the shell must now do.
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
                // A timer cancelled on the Rust side can still fire on the platform side.
                // Only the one being waited for closes the lock.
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
            ViewModel {
                state: LockState::Locked,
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
            ViewModel {
                state: LockState::Unlocked,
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
        assert_eq!(machine.view().state, LockState::Locked);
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
        assert_eq!(machine.view().state, LockState::Locked);
    }

    #[test]
    fn a_cancelled_timer_that_fires_anyway_does_not_close_a_later_opening() {
        let mut machine = Machine::default();
        let first = started_timer(&machine.handle(Event::ToggleRequested));
        machine.handle(Event::ToggleRequested);
        let second = started_timer(&machine.handle(Event::ToggleRequested));
        assert_ne!(first, second);

        machine.handle(Event::TimerFired { id: first });
        assert_eq!(machine.view().state, LockState::Unlocked);

        machine.handle(Event::TimerFired { id: second });
        assert_eq!(machine.view().state, LockState::Locked);
        assert_eq!(machine.view().unlock_count, 2);
    }

    #[test]
    fn a_timer_firing_while_locked_changes_nothing() {
        let mut machine = Machine::default();
        assert_eq!(machine.handle(Event::TimerFired { id: TimerId(99) }), []);
        assert_eq!(machine.view().state, LockState::Locked);
    }
}
