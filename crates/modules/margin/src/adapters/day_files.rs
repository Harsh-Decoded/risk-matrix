//! The margin files of the days as the calculations read them: packed in a folder, with an entry each in the database.
//!
//! One program loads a day and another one calculates. A SPAN file has far more in it than the contracts we have, and is
//! only ever read as a whole, so it stays a file.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use jiff::civil::Date;
use reference::files::{FileProblem, Lines};
use reference::in_words;
use sqlx::PgConnection;

use crate::adapters::{cross_files, rate_files, span_file};
use crate::domain::day_file::{DayFile, FileKind, StoredFile};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("the database did not accept it: {0}")]
    Database(#[from] sqlx::Error),
    #[error("it cannot be stored in {folder}: {problem}")]
    Folder { folder: String, problem: io::Error },
}

/// Reads the whole file and says how much of it can be used.
pub fn check(kind: FileKind, made_on: Date, bytes: &[u8]) -> Result<Lines<()>, FileProblem> {
    Ok(match kind {
        FileKind::Span(_) => {
            let read = span_file::read(bytes)?;
            let Some(date) = read.file.date else {
                return Err(FileProblem::Unreadable("it does not say which day it is of".into()));
            };
            same_day(date, made_on)?;
            let mut lines = Lines::default();
            lines.bad = read.bad;
            (0..read.file.contracts.len()).for_each(|_| lines.add(0, Ok(())));
            lines
        }
        FileKind::ShareExposure => counted(rate_files::share_exposure(bytes)?),
        FileKind::OptionExposure => counted(rate_files::option_exposure(bytes)?),
        FileKind::CurrencyExposure => counted(rate_files::currency_exposure(bytes)?),
        FileKind::CashRates => {
            let (date, lines) = rate_files::cash(bytes)?;
            same_day(date, made_on)?;
            counted(lines)
        }
        FileKind::CommodityRates => counted(rate_files::commodity(bytes, made_on)?),
        FileKind::IndexShares => {
            let (date, lines) = cross_files::baskets(bytes)?;
            same_day(date, made_on)?;
            counted(lines)
        }
        FileKind::IndexPairs => {
            let (date, lines) = cross_files::pairs(bytes)?;
            same_day(date, made_on)?;
            counted(lines)
        }
    })
}

fn same_day(date: Date, made_on: Date) -> Result<(), FileProblem> {
    if date == made_on {
        return Ok(());
    }
    Err(FileProblem::Unreadable(format!("it is of {}, and its name says {}", in_words(date), in_words(made_on))))
}

fn counted<T>(lines: Lines<T>) -> Lines<()> {
    let mut out = Lines::default();
    (out.left_out, out.bad) = (lines.left_out, lines.bad);
    lines.good.iter().for_each(|_| out.add(0, Ok(())));
    out
}

/// Each content has a file of its own, so a program that is reading the old one is not disturbed.
fn path(folder: &Path, made_on: Date, hash: &str) -> PathBuf {
    folder.join(made_on.to_string()).join(format!("{hash}.gz"))
}

/// Puts a file where the calculations find it. The entry counts once the caller's transaction ends.
pub async fn store(db: &mut PgConnection, folder: &Path, file: &StoredFile, bytes: &[u8]) -> Result<(), StoreError> {
    let path = path(folder, file.made_on, &file.hash);
    write(&path, bytes).map_err(|problem| StoreError::Folder { folder: folder.display().to_string(), problem })?;
    sqlx::query(
        "INSERT INTO margin.day_file (kind, made_on, edition, file_name, content_hash) VALUES ($1, $2::date, $3, $4, $5)
         ON CONFLICT (kind, made_on, edition)
         DO UPDATE SET file_name = excluded.file_name, content_hash = excluded.content_hash, updated_at = now()",
    )
    .bind(file.file.kind.code())
    .bind(file.made_on.to_string())
    .bind(i16::from(file.file.edition))
    .bind(&file.name)
    .bind(&file.hash)
    .execute(db)
    .await?;
    Ok(())
}

/// Whether the calculations can find this file: it has its entry, and it is there.
pub async fn is_stored(
    db: &mut PgConnection,
    folder: &Path,
    file: DayFile,
    made_on: Date,
    name: &str,
) -> Result<bool, sqlx::Error> {
    let hash: Option<String> = sqlx::query_scalar(
        "SELECT content_hash FROM margin.day_file
         WHERE kind = $1 AND made_on = $2::date AND edition = $3 AND file_name = $4",
    )
    .bind(file.kind.code())
    .bind(made_on.to_string())
    .bind(i16::from(file.edition))
    .bind(name)
    .fetch_optional(db)
    .await?;
    Ok(hash.is_some_and(|hash| path(folder, made_on, &hash).exists()))
}

/// Under its name there is either the whole file or none.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(path.parent().expect("a folder of the day"))?;
    let unfinished = path.with_extension("unfinished");
    let mut packed = GzEncoder::new(File::create(&unfinished)?, Compression::fast());
    packed.write_all(bytes)?;
    packed.finish()?.sync_all()?;
    fs::rename(&unfinished, path)
}

pub fn read(folder: &Path, file: &StoredFile) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let packed = File::open(path(folder, file.made_on, &file.hash))?;
    GzDecoder::new(BufReader::new(packed)).read_to_end(&mut out)?;
    Ok(out)
}

/// Every stored file made from `first` to `last`.
pub async fn stored(db: &mut PgConnection, first: Date, last: Date) -> Result<Vec<StoredFile>, sqlx::Error> {
    let rows: Vec<(String, String, i16, String, String)> = sqlx::query_as(
        "SELECT kind, made_on::text, edition, file_name, content_hash FROM margin.day_file
         WHERE made_on BETWEEN $1::date AND $2::date",
    )
    .bind(first.to_string())
    .bind(last.to_string())
    .fetch_all(db)
    .await?;
    let unexpected = |what: &str| sqlx::Error::Decode(format!("the database has {what:?} for a margin file").into());
    let to_file = |(kind, made_on, edition, name, hash): (String, String, i16, String, String)| {
        let kind = FileKind::ALL.into_iter().find(|k| k.code() == kind).ok_or_else(|| unexpected(&kind))?;
        let edition = u8::try_from(edition).map_err(|_| unexpected(&edition.to_string()))?;
        let made_on = made_on.parse().map_err(|_| unexpected(&made_on))?;
        Ok(StoredFile { file: DayFile { kind, edition }, made_on, name, hash })
    };
    rows.into_iter().map(to_file).collect()
}

/// Deletes the files made before `day`, and says how many they were. The last SPAN file of each day stays: with it a
/// margin of the past can be worked out again.
pub async fn delete_before(db: &mut PgConnection, folder: &Path, day: Date) -> Result<u64, StoreError> {
    let old = sqlx::query(
        "DELETE FROM margin.day_file f WHERE made_on < $1::date AND (NOT kind = ANY ($2) OR EXISTS (
             SELECT FROM margin.day_file l WHERE l.kind = f.kind AND l.made_on = f.made_on AND l.edition > f.edition))",
    )
    .bind(day.to_string())
    .bind(FileKind::ALL.into_iter().filter(|k| matches!(k, FileKind::Span(_))).map(FileKind::code).collect::<Vec<_>>())
    .execute(&mut *db)
    .await?;
    // everything without an entry goes, so that a stop in the middle leaves nothing behind for good
    let kept = stored(db, Date::constant(1, 1, 1), day).await?;
    let kept: HashSet<PathBuf> = kept.iter().map(|f| path(folder, f.made_on, &f.hash)).collect();
    clear(folder, day, &kept)
        .map_err(|problem| StoreError::Folder { folder: folder.display().to_string(), problem })?;
    Ok(old.rows_affected())
}

fn clear(folder: &Path, day: Date, kept: &HashSet<PathBuf>) -> io::Result<()> {
    let entries = match fs::read_dir(folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        let made_on: Option<Date> = entry.file_name().to_str().and_then(|name| name.parse().ok());
        if made_on.is_none_or(|made_on| made_on >= day) {
            continue;
        }
        let mut is_empty = true;
        for file in fs::read_dir(entry.path())? {
            let file = file?.path();
            if kept.contains(&file) {
                is_empty = false;
            } else {
                fs::remove_file(file)?;
            }
        }
        if is_empty {
            fs::remove_dir(entry.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use kernel::Segment;

    use super::*;

    const DAY: Date = date(2027, 1, 4);

    #[test]
    fn e2_a_file_for_another_date_is_refused() {
        let span = b"<spanFile><date>20270101</date></spanFile>";
        assert!(check(FileKind::Span(Segment::NseFo), DAY, span).is_err());
        let cash = b"10,01012027,0.00,0000001\n20,ALPHA,EQ,,1,1,1,1,1,1\n";
        assert!(check(FileKind::CashRates, DAY, cash).is_err());
        assert_eq!(check(FileKind::CashRates, date(2027, 1, 1), cash).unwrap().good.len(), 1);
        let shares = b"#01-01-2027|IW_010127|\nIDX,25,ALPH,57\n##1|57";
        assert!(check(FileKind::IndexShares, DAY, shares).is_err());
        assert_eq!(check(FileKind::IndexShares, date(2027, 1, 1), shares).unwrap().good.len(), 1);
        let line = |date: &str| format!("{date},1,FUTCOM,OIL,19-JAN-2027,1,5,20,2,2,0,0,1,1,20\n");
        let text = format!("a,b,c,d,e,f,g,h,i,j,k,l,m,n,o\n{}{}", line("04-01-2027"), line("01-01-2027"));
        let lines = check(FileKind::CommodityRates, DAY, text.as_bytes()).unwrap();
        assert_eq!((lines.good.len(), lines.bad.total()), (1, 1), "{lines:?}");
    }

    #[test]
    fn e2_a_span_file_that_does_not_say_its_day_is_refused() {
        let problem = |date: &str| {
            let text = span_file::with_one_future(date);
            check(FileKind::Span(Segment::NseFo), DAY, text.as_bytes()).err()
        };
        assert_eq!(problem("<date>20270104</date>").map(|p| p.to_string()), None);
        for unclear in ["", "<date>2027-01-04</date>"] {
            let problem = problem(unclear).unwrap().to_string();
            assert!(problem.contains("does not say which day"), "{problem}");
        }
    }

    #[test]
    fn a_stored_file_is_read_back_whole() {
        let folder = std::env::temp_dir().join(format!("margin-files-{}", std::process::id()));
        let kind = FileKind::CashRates;
        let file = StoredFile {
            file: DayFile { kind, edition: 1 },
            made_on: DAY,
            name: "C_VAR1_04012027_1.DAT".into(),
            hash: "abc".into(),
        };
        write(&path(&folder, DAY, "abc"), b"content").unwrap();
        assert_eq!(read(&folder, &file).unwrap(), b"content");
        assert!(read(&folder, &StoredFile { hash: "other".into(), ..file }).is_err());
        fs::remove_dir_all(&folder).unwrap();
    }
}
