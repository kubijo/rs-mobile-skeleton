//! What the radios measure, written to a file as it comes in.
//!
//! A row is one reading, under [`HEADER`]. The phone sends its own
//! readings here, so both sides are in one file and on one clock.

use std::{
    fmt,
    fs::{self, File},
    io::{self, Write},
    path::Path,
    time::Instant,
};

use lab_protocol::bridge::FromBridge;

use crate::reader::Heard;

const HEADER: &str = "seconds,phone,measure,value,place";

/// Where the phone is while it is measured, in the operator's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place(String);

impl Place {
    /// Returns `None` for no words, which stands for nowhere in particular.
    #[must_use]
    pub fn new(words: &str) -> Option<Self> {
        let words = words.trim();
        (!words.is_empty()).then(|| Self(words.to_owned()))
    }

    /// As a field that may have commas and quotes in it.
    fn field(&self) -> String {
        format!("\"{}\"", self.0.replace('"', "\"\""))
    }
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub struct Recording<W> {
    out: W,
    started: Instant,
    readings: usize,
    place: Option<Place>,
}

impl Recording<File> {
    /// Creates the file, and the directory it goes in.
    ///
    /// # Errors
    ///
    /// When there is such a file already, or it cannot be created.
    pub fn create(path: &Path) -> Result<Self, String> {
        let told = |error: io::Error| format!("{}: {error}", path.display());
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory).map_err(told)?;
        }
        let file = File::create_new(path).map_err(told)?;
        Self::new(file, Instant::now()).map_err(told)
    }
}

impl<W: Write> Recording<W> {
    fn new(mut out: W, started: Instant) -> io::Result<Self> {
        writeln!(out, "{HEADER}")?;
        Ok(Self {
            out,
            started,
            readings: 0,
            place: None,
        })
    }

    /// Goes with every reading from here on.
    pub fn set_place(&mut self, place: Option<Place>) {
        self.place = place;
    }

    /// Writes the report down, if it is a reading.
    ///
    /// # Errors
    ///
    /// When the file can no longer be written to.
    pub fn note(&mut self, now: Instant, heard: &Heard) -> io::Result<()> {
        let (measure, value) = match &heard.report {
            FromBridge::SignalAtReader(strength) => ("reader_dbm", i32::from(strength.dbm())),
            FromBridge::SignalAtPhone(strength) => ("phone_dbm", i32::from(strength.dbm())),
            FromBridge::Ranged(distance) => ("distance_cm", i32::from(distance.centimetres())),
            _ => return Ok(()),
        };
        let seconds = now.duration_since(self.started).as_secs_f64();
        let phone = heard.phone;
        let place = self.place.as_ref().map_or_default(Place::field);
        // In one write, so that stopping the program leaves whole rows.
        let row = format!("{seconds:.3},{phone},{measure},{value},{place}\n");
        self.out.write_all(row.as_bytes())?;
        self.readings += 1;
        Ok(())
    }
}

impl<W> fmt::Display for Recording<W> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} readings", self.readings)?;
        match &self.place {
            Some(place) => write!(f, ", now at {place}"),
            None => f.write_str(", no place set"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use indoc::indoc;
    use lab_protocol::{SignalStrength, ranging::Distance};

    use super::*;
    use crate::{
        challenge,
        link::{Bridge, Simulated},
        reader::{Ask, Phone, Reader},
        turn,
    };

    fn heard(report: FromBridge) -> Heard {
        let phone = Phone::FIRST;
        Heard { phone, report }
    }

    #[test]
    fn readings_become_rows_and_the_rest_is_left_out() {
        let started = Instant::now();
        let at = |milliseconds| started + Duration::from_millis(milliseconds);
        let mut recording = Recording::new(Vec::new(), started).unwrap();
        let near = FromBridge::SignalAtReader(SignalStrength::from_dbm(-52));
        let hears = FromBridge::SignalAtPhone(SignalStrength::from_dbm(-54));
        let far = FromBridge::Ranged(Distance::from_centimetres(142));

        recording
            .note(at(0), &heard(FromBridge::BleConnected))
            .unwrap();
        recording.note(at(250), &heard(near)).unwrap();
        recording.set_place(Place::new(" 3 m, \"left\" pocket "));
        recording.note(at(1_000), &heard(hears)).unwrap();
        recording.set_place(Place::new("  "));
        recording.note(at(61_005), &heard(far)).unwrap();

        assert_eq!(recording.to_string(), "3 readings, no place set");
        assert_eq!(
            String::from_utf8(recording.out).unwrap(),
            indoc! {r#"
                seconds,phone,measure,value,place
                0.250,0,reader_dbm,-52,
                1.000,0,phone_dbm,-54,"3 m, ""left"" pocket"
                61.005,0,distance_cm,142,
            "#}
        );
    }

    /// Records a simulated phone's first steps into `out`.
    fn walk<W: Write>(out: W) -> (Option<Recording<W>>, Reader) {
        let mut bridge = Simulated::default();
        let mut reader = Reader::new(bridge.ranges());
        let mut recording = Some(Recording::new(out, Instant::now()).unwrap());
        let mut pending = reader.asked(Ask::ToggleAdvertising, &mut challenge);
        for _ in 0..40 {
            turn(&mut bridge, &mut reader, &mut recording, &mut pending);
        }
        (recording, reader)
    }

    #[test]
    fn a_walk_is_recorded_from_both_sides() {
        let (recording, _) = walk(Vec::new());
        let rows = String::from_utf8(recording.unwrap().out).unwrap();
        for reading in [",distance_cm,390,", ",reader_dbm,-62,", ",phone_dbm,-62,"] {
            assert!(rows.contains(reading), "no {reading} in\n{rows}");
        }
    }

    #[test]
    fn a_full_disk_ends_the_recording_and_nothing_else() {
        let mut disk = [0; HEADER.len() + 1];
        let (recording, reader) = walk(&mut disk[..]);
        assert!(recording.is_none());
        let stopped = |line: &&str| line.starts_with("recording: stopped");
        assert_eq!(reader.log().filter(stopped).count(), 1);
        assert_eq!(reader.granted, 1);
    }
}
