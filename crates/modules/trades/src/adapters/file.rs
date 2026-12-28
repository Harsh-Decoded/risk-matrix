//! Reads what is new in a file that another program writes to.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::thread;

use jiff::Timestamp;
use sha2::{Digest, Sha256};
use tokio::sync::oneshot;

/// Enough for one look, so that a large file does not hold up everything else.
const AT_ONCE: u64 = 8 * 1024 * 1024;
/// How much of the start and the end of what was read is compared to notice a file that was written again.
const COMPARED: u64 = 4096;

/// How far a file is read. Always up to the end of a line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    pub bytes: u64,
    pub lines: u64,
    pub start: String,
    pub end: String,
}

/// Whole lines that were not read before.
#[derive(Debug, PartialEq, Eq)]
pub struct Part {
    pub text: String,
    /// Of the first line.
    pub first_line: u64,
    /// The place after it.
    pub place: Place,
    /// Whether the file has more already.
    pub more: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Look {
    /// `unfinished`: the file ends in the middle of a line.
    New { part: Option<Part>, unfinished: bool },
    /// What was read before is not there any more. `size` is the size of the file now.
    WrittenAgain { size: u64 },
    /// Nobody has written to the file since the moment asked for.
    Old { written: Timestamp },
}

/// `since`: a file that nobody has written to after this moment is not read.
pub fn look(path: &Path, place: &Place, since: Option<Timestamp>) -> io::Result<Look> {
    let mut file = File::open(path)?;
    let about = file.metadata()?;
    if let Some(since) = since {
        let written = Timestamp::try_from(about.modified()?).map_err(io::Error::other)?;
        if written < since {
            return Ok(Look::Old { written });
        }
    }
    let size = about.len();
    if place.bytes > 0
        && (size < place.bytes || marks(&mut file, place.bytes)? != (place.start.clone(), place.end.clone()))
    {
        return Ok(Look::WrittenAgain { size });
    }
    let (part, unfinished) = read(&mut file, place, AT_ONCE)?;
    Ok(Look::New { part, unfinished })
}

/// The whole file, for one that was written again.
pub fn from_the_start(path: &Path) -> io::Result<Part> {
    let mut file = File::open(path)?;
    let nothing = Part { text: String::new(), first_line: 1, place: Place::default(), more: false };
    Ok(read(&mut file, &Place::default(), u64::MAX)?.0.unwrap_or(nothing))
}

/// Reading from a share whose computer is switched off can hang for minutes. On a thread of its own it holds up neither
/// the other files nor the end of the program.
pub async fn on_a_thread<T: Send + 'static>(work: impl FnOnce() -> io::Result<T> + Send + 'static) -> io::Result<T> {
    let (done, result) = oneshot::channel();
    thread::Builder::new().name("trades-file".into()).spawn(move || {
        // nobody waits any more when the program is about to end
        let _ = done.send(work());
    })?;
    result.await.unwrap_or_else(|_| Err(io::Error::other("reading the file broke off")))
}

fn read(file: &mut File, place: &Place, at_most: u64) -> io::Result<(Option<Part>, bool)> {
    file.seek(SeekFrom::Start(place.bytes))?;
    let mut bytes = Vec::new();
    file.take(at_most).read_to_end(&mut bytes)?;
    let is_full = bytes.len() as u64 == at_most;
    let end = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |at| at + 1);
    // a line that alone is longer than one look has no end either
    let unfinished = end < bytes.len() && (!is_full || end == 0);
    bytes.truncate(end);
    if bytes.is_empty() {
        return Ok((None, unfinished));
    }
    let read_to = place.bytes + end as u64;
    let (start, end) = marks(file, read_to)?;
    let lines = place.lines + bytes.iter().filter(|b| **b == b'\n').count() as u64;
    let place_after = Place { bytes: read_to, lines, start, end };
    // some order systems write names in an old character set, and PostgreSQL has no text with a zero byte
    let text = String::from_utf8_lossy(&bytes).replace('\0', " ");
    Ok((Some(Part { text, first_line: place.lines + 1, place: place_after, more: is_full }), unfinished))
}

/// Of the first and the last bytes before `end`.
fn marks(file: &mut File, end: u64) -> io::Result<(String, String)> {
    let length = COMPARED.min(end);
    Ok((mark(file, 0, length)?, mark(file, end - length, length)?))
}

fn mark(file: &mut File, from: u64, length: u64) -> io::Result<String> {
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::with_capacity(length as usize);
    file.take(length).read_to_end(&mut bytes)?;
    Ok(hash(&bytes))
}

pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    fn file(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("trades-file-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder.join(name)
    }

    fn part(look: Look) -> Option<Part> {
        match look {
            Look::New { part, .. } => part,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn e10_reading_goes_on_at_the_line_where_it_stopped() {
        let path = file("grows");
        fs::write(&path, "one\ntwo\nthr").unwrap();
        let Look::New { part: Some(first), unfinished } = look(&path, &Place::default(), None).unwrap() else {
            panic!()
        };
        assert_eq!((first.text.as_str(), first.first_line, first.place.lines, unfinished), ("one\ntwo\n", 1, 2, true));
        assert_eq!(part(look(&path, &first.place, None).unwrap()), None, "half a line waits");
        fs::write(&path, "one\ntwo\nthree\r\n").unwrap();
        let second = part(look(&path, &first.place, None).unwrap()).unwrap();
        assert_eq!((second.text.as_str(), second.first_line, second.place.bytes), ("three\r\n", 3, 15));
        assert_eq!(look(&path, &second.place, None).unwrap(), Look::New { part: None, unfinished: false });
    }

    #[test]
    fn t5_a_file_that_was_written_again_is_noticed() {
        let path = file("again");
        fs::write(&path, "one\ntwo\n").unwrap();
        let place = part(look(&path, &Place::default(), None).unwrap()).unwrap().place;
        for (text, size) in [("one\n", 4), ("", 0), ("two\ntwo\nthree\n", 14), ("one\nTWO\n", 8)] {
            fs::write(&path, text).unwrap();
            assert_eq!(look(&path, &place, None).unwrap(), Look::WrittenAgain { size }, "{text:?}");
        }
        assert_eq!(from_the_start(&path).unwrap().text, "one\nTWO\n");
        fs::write(&path, "").unwrap();
        assert_eq!(from_the_start(&path).unwrap().place, Place::default());
    }

    #[test]
    fn e1_a_file_that_is_not_there_is_an_error_with_its_kind() {
        assert_eq!(look(&file("none"), &Place::default(), None).unwrap_err().kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn a_file_from_before_the_day_is_not_read() {
        let path = file("old");
        fs::write(&path, "one\n").unwrap();
        let hour = jiff::SignedDuration::from_hours(1);
        let since = |moment: Timestamp| look(&path, &Place::default(), Some(moment)).unwrap();
        assert!(matches!(since(Timestamp::now() + hour), Look::Old { .. }));
        assert!(matches!(since(Timestamp::now() - hour), Look::New { part: Some(_), .. }));
    }

    #[test]
    fn a_line_without_an_end_is_not_passed_over_in_silence() {
        let path = file("endless");
        fs::write(&path, "x".repeat(AT_ONCE as usize + 5)).unwrap();
        assert_eq!(look(&path, &Place::default(), None).unwrap(), Look::New { part: None, unfinished: true });
    }

    #[test]
    fn a_large_file_is_read_in_parts() {
        let path = file("large");
        let line = format!("{}\n", "x".repeat(1023));
        fs::write(&path, line.repeat(9 * 1024)).unwrap();
        let first = part(look(&path, &Place::default(), None).unwrap()).unwrap();
        assert_eq!((first.place.lines, first.more), (8 * 1024, true));
        let second = part(look(&path, &first.place, None).unwrap()).unwrap();
        assert_eq!((second.first_line, second.place.lines, second.more), (8 * 1024 + 1, 9 * 1024, false));
    }
}
