//! Keeps the whole of a session's log in a file,
//! as the screen shows it but without colour.
//!
//! The screen holds only the last lines,
//! and they are gone when the harness quits.

use std::{
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};

use crate::reader::Reader;

pub struct Journal<W> {
    out: W,
    path: PathBuf,
    /// How many of the reader's lines are in the file.
    written: usize,
}

impl Journal<BufWriter<File>> {
    /// Creates the file, and the directory it goes in.
    ///
    /// # Errors
    ///
    /// When there is such a file already,
    /// or it cannot be created.
    pub fn create(path: &Path) -> Result<Self, String> {
        let told = |error: io::Error| format!("{}: {error}", path.display());
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory).map_err(told)?;
        }
        let file = File::create_new(path).map_err(told)?;
        Ok(Self::new(BufWriter::new(file), path))
    }
}

impl<W: Write> Journal<W> {
    fn new(out: W, path: &Path) -> Self {
        Self {
            out,
            path: path.to_owned(),
            written: 0,
        }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes the lines said since the last call.
    /// Call it before anything empties the reader's log.
    ///
    /// # Errors
    ///
    /// When the file can no longer be written to.
    pub fn keep(&mut self, reader: &Reader) -> io::Result<()> {
        let new = reader.said() - self.written;
        let notes = reader.notes();
        let skip = notes.len().saturating_sub(new);
        for note in notes.skip(skip) {
            writeln!(self.out, "{note}")?;
        }
        self.written = reader.said();
        self.out.flush()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn each_line_is_written_once_with_its_time() {
        let mut reader = Reader::default();
        let mut journal = Journal::new(Vec::new(), Path::new("session.log"));
        reader.say("first");
        reader.clock(Duration::from_millis(1250));
        reader.say("second");
        journal.keep(&reader).unwrap();
        reader.say("third");
        journal.keep(&reader).unwrap();
        journal.keep(&reader).unwrap();

        let written = String::from_utf8(journal.out).unwrap();
        // Lines rather than one text: the stamps are padded on the left,
        // which an indented text would take for its indentation.
        assert!(written.ends_with('\n'), "{written:?}");
        assert_eq!(
            written.lines().collect::<Vec<_>>(),
            ["    0.00 first", "    1.25 second", "    1.25 third"]
        );
    }

    #[test]
    fn lines_taken_off_the_log_after_writing_are_not_missed() {
        let mut reader = Reader::default();
        let mut journal = Journal::new(Vec::new(), Path::new("session.log"));
        reader.say("first");
        journal.keep(&reader).unwrap();
        let _ = reader.take_log().count();
        reader.say("second");
        journal.keep(&reader).unwrap();

        let written = String::from_utf8(journal.out).unwrap();
        assert_eq!(
            written.lines().collect::<Vec<_>>(),
            ["    0.00 first", "    0.00 second"]
        );
    }
}
