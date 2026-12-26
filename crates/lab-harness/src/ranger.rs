//! The harness's ways of reaching an ultra-wideband radio.
//!
//! The reader decides when to range and with whom; a ranger is the radio that does it. It is a
//! separate device from the bridge, because the bridges at hand have no such radio: a board on
//! its own cable, told what to do over the standard command interface ([`crate::uci`]).
//! [`Simulated`] is a phone that walks up to the reader and away again, inside this program.

use lab_protocol::ranging::{ADDRESS_LEN, Session};

/// What the reader asks of its ultra-wideband radio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RangeOrder {
    /// Start ranging on `session` with the phone that answers on `peer`.
    Start {
        session: Session,
        peer: [u8; ADDRESS_LEN],
    },
    /// Stop, and forget the session.
    Stop,
}

/// What the radio reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RangeReport {
    /// A distance to the phone, in centimetres.
    Distance(u16),
    /// A round the phone did not answer, or answered unreadably.
    Missed,
    /// The radio could not do what it was asked; the text says why. Ranging is over.
    Failed(String),
}

/// Something that ranges on the reader's behalf.
pub trait Ranger {
    /// What to call it on screen.
    fn name(&self) -> String;

    /// Sends an order.
    ///
    /// # Errors
    ///
    /// When the radio can no longer be reached; the text says why.
    fn send(&mut self, order: &RangeOrder) -> Result<(), String>;

    /// Whatever the radio has reported since the last call, without waiting.
    ///
    /// # Errors
    ///
    /// When the radio can no longer be reached; the text says why.
    fn poll(&mut self) -> Result<Vec<RangeReport>, String>;
}

/// How far away the simulated phone starts, and turns back, in centimetres.
const FAR_CM: u16 = 400;
/// How close it comes.
const CLOSE_CM: u16 = 20;
/// How far it moves between two measurements.
const STEP_CM: u16 = 20;
/// How many polls pass between two measurements. A poll is a twentieth of a second.
const POLLS_PER_MEASUREMENT: u8 = 4;

/// A phone that walks up to the reader and away again, for as long as a session runs.
#[derive(Default)]
pub struct Simulated {
    running: bool,
    distance: u16,
    approaching: bool,
    polls: u8,
}

impl Ranger for Simulated {
    fn name(&self) -> String {
        "simulated".to_owned()
    }

    fn send(&mut self, order: &RangeOrder) -> Result<(), String> {
        match order {
            RangeOrder::Start { .. } => {
                self.running = true;
                self.distance = FAR_CM;
                self.approaching = true;
                self.polls = 0;
            }
            RangeOrder::Stop => self.running = false,
        }
        Ok(())
    }

    fn poll(&mut self) -> Result<Vec<RangeReport>, String> {
        if !self.running {
            return Ok(Vec::new());
        }
        self.polls += 1;
        if self.polls < POLLS_PER_MEASUREMENT {
            return Ok(Vec::new());
        }
        self.polls = 0;
        let report = RangeReport::Distance(self.distance);
        if self.approaching {
            self.distance = self.distance.saturating_sub(STEP_CM).max(CLOSE_CM);
            self.approaching = self.distance > CLOSE_CM;
        } else {
            self.distance = (self.distance + STEP_CM).min(FAR_CM);
            self.approaching = self.distance == FAR_CM;
        }
        Ok(vec![report])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_protocol::ranging::{CHANNEL, PREAMBLE};

    const SILENCE: [u16; 0] = [];

    fn start() -> RangeOrder {
        RangeOrder::Start {
            session: Session {
                id: 1,
                channel: CHANNEL,
                preamble: PREAMBLE,
                reader: [0, 1],
                key: [0; 8],
            },
            peer: [2, 3],
        }
    }

    fn distances(ranger: &mut Simulated, polls: usize) -> Vec<u16> {
        (0..polls)
            .flat_map(|_| ranger.poll().unwrap())
            .filter_map(|report| match report {
                RangeReport::Distance(centimetres) => Some(centimetres),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_simulated_phone_is_silent_until_started_and_after_stopping() {
        let mut ranger = Simulated::default();
        assert_eq!(distances(&mut ranger, 20), SILENCE);
        ranger.send(&start()).unwrap();
        assert_ne!(distances(&mut ranger, 20), SILENCE);
        ranger.send(&RangeOrder::Stop).unwrap();
        assert_eq!(distances(&mut ranger, 20), SILENCE);
    }

    #[test]
    fn the_simulated_phone_comes_close_and_leaves_again() {
        let mut ranger = Simulated::default();
        ranger.send(&start()).unwrap();
        let walked = distances(&mut ranger, 400);
        assert_eq!(walked.first(), Some(&FAR_CM));
        assert!(walked.contains(&CLOSE_CM));
        let closest = walked.iter().position(|d| *d == CLOSE_CM).unwrap();
        assert!(walked[closest..].contains(&FAR_CM));
    }
}
