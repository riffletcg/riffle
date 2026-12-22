//! Following one log file as a client writes it.
//!
//! A client appends to its log while it runs and begins the log again when it starts: it
//! moves the old file aside and makes a new one, or empties the file and writes from the
//! top. A [`Tail`] gives the log's whole lines as they arrive, and says when the log began
//! again, so that what follows is never read as a continuation of what came before.
//!
//! The file is opened afresh at every look and only read, so the client is never kept from
//! moving or replacing it. Three signs say the log began again, and any one is enough: the
//! file at the path is another file than before, it is shorter than what was already read,
//! or its first bytes changed. A log that is emptied and written past the old place within
//! one look, with the same first bytes, shows none of them and is read as a continuation;
//! a client's first bytes are the same at every start, so this is the one case missed.

use std::fs::File;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// How many of a file's first bytes are held to tell it from the file that replaces it.
const HEAD: u64 = 1024;

/// What a look at the log found.
#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    /// No file is at the path.
    Missing,
    /// The file is larger than the limit, and none of it was read.
    TooLarge,
    /// No new whole line.
    Same,
    /// More whole lines of the log already being followed.
    More(Vec<u8>),
    /// The log began again, or is being read for the first time: its whole lines from the
    /// top.
    Fresh(Vec<u8>),
}

/// A file as it was last seen.
struct Seen {
    file: u128,
    head: Vec<u8>,
    read: u64,
}

/// One log file being followed.
pub struct Tail {
    path: PathBuf,
    limit: u64,
    seen: Option<Seen>,
}

/// What tells one file from another at the same path: its device and number, which a file
/// moved aside keeps and its replacement does not share.
#[cfg(unix)]
fn identity(log: &File) -> io::Result<u128> {
    use std::os::unix::fs::MetadataExt;
    let metadata = log.metadata()?;
    Ok(u128::from(metadata.dev()) << 64 | u128::from(metadata.ino()))
}

/// What tells one file from another at the same path: its volume and number, as on Unix.
/// When it was made does not: for some seconds after a file is moved aside, Windows gives
/// a new file of its name the time the old one was made.
#[cfg(windows)]
fn identity(log: &File) -> io::Result<u128> {
    let file = winapi_util::file::information(log)?;
    Ok(u128::from(file.volume_serial_number()) << 64 | u128::from(file.file_index()))
}

impl Tail {
    /// Follow the file at a path, reading no log larger than `limit` bytes.
    pub fn new(path: PathBuf, limit: u64) -> Self {
        Self {
            path,
            limit,
            seen: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Look at the file once and give what is new in it.
    ///
    /// A last line the client has not finished writing is left for the next look.
    pub fn look(&mut self) -> io::Result<Change> {
        let mut log = match File::open(&self.path) {
            Ok(log) => log,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                self.seen = None;
                return Ok(Change::Missing);
            }
            Err(error) => return Err(error),
        };
        let metadata = log.metadata()?;
        if metadata.len() > self.limit {
            self.seen = None;
            return Ok(Change::TooLarge);
        }
        let mut head = Vec::new();
        log.by_ref().take(HEAD).read_to_end(&mut head)?;
        let file = identity(&log)?;
        let followed = self.seen.take().filter(|seen| {
            seen.file == file && metadata.len() >= seen.read && head.starts_with(&seen.head)
        });
        let fresh = followed.is_none();
        let read = followed.map_or(0, |seen| seen.read);

        let mut lines = Vec::new();
        log.seek(SeekFrom::Start(read))?;
        log.take(self.limit - read).read_to_end(&mut lines)?;
        let whole = lines.iter().rposition(|byte| *byte == b'\n');
        lines.truncate(whole.map_or(0, |last| last + 1));
        self.seen = Some(Seen {
            file,
            head,
            read: read + lines.len() as u64,
        });
        Ok(match (fresh, lines.is_empty()) {
            (true, _) => Change::Fresh(lines),
            (false, true) => Change::Same,
            (false, false) => Change::More(lines),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, OpenOptions};
    use std::io::Write;

    use super::*;

    const LIMIT: u64 = 1 << 20;

    struct Log {
        folder: tempfile::TempDir,
        tail: Tail,
    }

    impl Log {
        fn new() -> Self {
            let folder = tempfile::tempdir().expect("a folder for the test");
            let tail = Tail::new(folder.path().join("Player.log"), LIMIT);
            Self { folder, tail }
        }

        fn write(&self, text: &str) {
            let mut log = OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.tail.path())
                .expect("the log opens");
            log.write_all(text.as_bytes()).expect("the log is written");
        }

        fn look(&mut self) -> Change {
            self.tail.look().expect("the log is read")
        }
    }

    fn fresh(text: &str) -> Change {
        Change::Fresh(text.as_bytes().to_vec())
    }

    fn more(text: &str) -> Change {
        Change::More(text.as_bytes().to_vec())
    }

    #[test]
    fn a_log_is_read_from_the_top_and_then_as_it_grows() {
        let mut log = Log::new();
        assert_eq!(log.look(), Change::Missing);
        log.write("one\ntwo\n");
        assert_eq!(log.look(), fresh("one\ntwo\n"));
        assert_eq!(log.look(), Change::Same);
        log.write("three\n");
        assert_eq!(log.look(), more("three\n"));
    }

    #[test]
    fn a_line_still_being_written_waits_until_it_is_whole() {
        let mut log = Log::new();
        log.write("one\n{\"half\":");
        assert_eq!(log.look(), fresh("one\n"));
        assert_eq!(log.look(), Change::Same);
        log.write("true}\n");
        assert_eq!(log.look(), more("{\"half\":true}\n"));
    }

    #[test]
    fn a_log_moved_aside_and_made_again_begins_again() {
        let mut log = Log::new();
        log.write("old one\nold two\n");
        log.look();
        let aside = log.folder.path().join("Player-prev.log");
        fs::rename(log.tail.path(), aside).expect("the log is moved aside");
        // The new log is already longer than what was read of the old one, and starts with
        // the same bytes, so only its being another file says it is new.
        log.write("old one\nold two\nnew three\n");
        assert_eq!(log.look(), fresh("old one\nold two\nnew three\n"));
    }

    #[test]
    fn a_log_emptied_and_written_again_begins_again() {
        let mut log = Log::new();
        log.write("old one\nold two\n");
        log.look();
        fs::write(log.tail.path(), "new\n").expect("the log is written over");
        assert_eq!(log.look(), fresh("new\n"));

        fs::write(
            log.tail.path(),
            "other first bytes, and longer than before\n",
        )
        .expect("the log is written over");
        assert_eq!(
            log.look(),
            fresh("other first bytes, and longer than before\n")
        );
    }

    #[test]
    fn a_log_that_goes_away_is_read_from_the_top_when_it_comes_back() {
        let mut log = Log::new();
        log.write("one\n");
        log.look();
        fs::remove_file(log.tail.path()).expect("the log is removed");
        assert_eq!(log.look(), Change::Missing);
        log.write("one\n");
        assert_eq!(log.look(), fresh("one\n"));
    }

    #[test]
    fn a_log_past_the_limit_is_not_read() {
        let mut log = Log::new();
        log.tail = Tail::new(log.tail.path().to_owned(), 8);
        log.write("one\n");
        assert_eq!(log.look(), fresh("one\n"));
        log.write("and more than eight bytes\n");
        assert_eq!(log.look(), Change::TooLarge);
    }

    #[test]
    fn an_empty_new_log_is_fresh_with_nothing_in_it() {
        let mut log = Log::new();
        log.write("");
        assert_eq!(log.look(), fresh(""));
        assert_eq!(log.look(), Change::Same);
    }
}
