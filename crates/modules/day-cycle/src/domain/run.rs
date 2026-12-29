//! What the program did, and what a person asked it for.

use jiff::Timestamp;
use jiff::civil::Date;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Job {
    Load,
    Close,
    CleanUp,
    /// A day that the broker's file did not open.
    OpenFromOwn,
    /// A full copy of the database, made by the container backup.
    Backup,
    RestoreTest,
}

impl Job {
    pub const ALL: [Self; 6] =
        [Self::Load, Self::Close, Self::CleanUp, Self::OpenFromOwn, Self::Backup, Self::RestoreTest];

    pub fn code(self) -> &'static str {
        match self {
            Self::Load => "load",
            Self::Close => "close",
            Self::CleanUp => "clean_up",
            Self::OpenFromOwn => "open_from_own",
            Self::Backup => "backup",
            Self::RestoreTest => "restore_test",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Load => "Load of a day",
            Self::Close => "Closing of a day",
            Self::CleanUp => "Clean-up",
            Self::OpenFromOwn => "Opening from our own positions",
            Self::Backup => "Copy of the database",
            Self::RestoreTest => "Test of a copy",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunResult {
    Fine,
    /// Done, and something is missing or was refused.
    Look,
    Failed,
}

impl RunResult {
    pub const ALL: [Self; 3] = [Self::Fine, Self::Look, Self::Failed];

    pub fn code(self) -> &'static str {
        match self {
            Self::Fine => "fine",
            Self::Look => "look",
            Self::Failed => "failed",
        }
    }
}

/// One run that changed something or failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub job: Job,
    /// `None` for a job that is not about one day.
    pub day: Option<Date>,
    pub started: Timestamp,
    pub ended: Timestamp,
    pub result: RunResult,
    pub summary: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    /// Load the files of the day now, also when nothing looks new.
    Load,
    /// The same, and take files that look too short or have too many bad lines.
    LoadDoubtful,
    /// Open the day from our own closing positions, because the broker's file does not come.
    OpenFromOwn,
}

impl Wish {
    pub const ALL: [Self; 3] = [Self::Load, Self::LoadDoubtful, Self::OpenFromOwn];

    pub fn code(self) -> &'static str {
        match self {
            Self::Load => "load",
            Self::LoadDoubtful => "load_doubtful",
            Self::OpenFromOwn => "open_from_own",
        }
    }
}

/// What a person asked for on a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub id: i64,
    pub day: Date,
    pub wish: Wish,
    pub asked: Timestamp,
    pub started: Option<Timestamp>,
    pub ended: Option<Timestamp>,
    /// What came of it, once it has ended.
    pub answer: Option<String>,
}
