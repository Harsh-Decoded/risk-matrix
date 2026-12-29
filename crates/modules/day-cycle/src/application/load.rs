//! Loads the files of one trading day. Every file is stored in one step together with its entry in the record, so a
//! load can stop anywhere and be started again.

mod bans;
mod company_actions;
mod index_options;
mod rules;

use std::cmp::Reverse;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::{Exchange, Segment};
use margin::day_files;
use margin::{DayFile, FileKind, StoredFile};
use positions::{BrokerLine, Former, Layout, LeftOut, Matching, OpenedBy};
use reference::files::{self, FileProblem, Lines, Refusal, Refused};
use reference::{BrokerAccount, Calendar, Client, DayState, Finder, Snapshot, StoreError, in_words};
use sqlx::{Connection, PgConnection, Postgres, Transaction};

use crate::adapters::folder::{self, FoundFile, hash};
use crate::adapters::journal::{self, Entry};
use crate::adapters::{lock, runs};
use crate::domain::acceptance::{Size, doubt};
use crate::domain::input::{Input, recognise};
use crate::domain::outlook::needs_a_look;
use crate::domain::report::{FileReport, Outcome, Present, Report, SegmentReport, judge};
use crate::domain::run::{Job, Run as Entered, RunResult};

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("another load is running")]
    Busy,
    #[error("the folder {folder} cannot be read: {problem}")]
    Folder { folder: String, problem: std::io::Error },
    #[error("the database: {0}")]
    Database(#[from] sqlx::Error),
    /// What somebody asked for cannot be done, and why.
    #[error("{0}")]
    NotPossible(String),
    #[error("a margin file: {0}")]
    Margin(#[from] day_files::StoreError),
}

/// Where a day is loaded from, and to.
pub struct Places<'a> {
    /// The standing lists lie in it, and the files of a day in its folder of that name.
    pub folder: &'a Path,
    /// The same, with what the program has fetched by itself. Of the same file in both, the newer one counts.
    pub downloads: &'a Path,
    /// Where margin files are kept.
    pub margin_files: &'a Path,
    /// How the broker writes the opening positions. Without it there are none.
    pub opening: Option<&'a Layout>,
}

/// `accept_doubtful` loads files that look too short or have too many bad lines.
pub async fn load_day(
    db: &mut PgConnection,
    places: &Places<'_>,
    day: Date,
    accept_doubtful: bool,
) -> Result<Report, LoadError> {
    let result = load_days(db, places, &[day], accept_doubtful, Timestamp::now()).await;
    match &result {
        Ok(_) | Err(LoadError::Busy) => {}
        // when the database is away this fails too, and the person hears of the first fault
        Err(problem) => drop(runs::add_failure(db, Job::Load, Some(day), &problem.to_string()).await),
    }
    Ok(result?.remove(0))
}

/// Several days in one go, the earlier first. Whoever calls it enters a load that fails. The record says what each load did, when it did something.
pub async fn load_days(
    db: &mut PgConnection,
    places: &Places<'_>,
    days: &[Date],
    accept_doubtful: bool,
    now: Timestamp,
) -> Result<Vec<Report>, LoadError> {
    if !lock::take(db).await? {
        return Err(LoadError::Busy);
    }
    let result = load_and_record(db, places, days, accept_doubtful, now).await;
    lock::give_back(db).await;
    result
}

async fn load_and_record(
    db: &mut PgConnection,
    places: &Places<'_>,
    days: &[Date],
    accept_doubtful: bool,
    now: Timestamp,
) -> Result<Vec<Report>, LoadError> {
    let mut out = Vec::new();
    for day in days {
        let started = Timestamp::now();
        let goes_on = reference::is_untold(db).await?;
        let report = load(db, places, *day, (accept_doubtful, now)).await?;
        let earlier = runs::standing(db, *day).await?.map(|s| s.report);
        let stands = report.clone().after(earlier.as_ref());
        // a corrected file can come to the same words
        if goes_on || report.has_loaded() || earlier.as_ref() != Some(&stands) {
            let result = if needs_a_look(&stands) { RunResult::Look } else { RunResult::Fine };
            let broke_off = "a load before this one broke off, and what it has stored counts from now on; ";
            let summary = [if goes_on { broke_off } else { "" }, &report.in_one_line()].concat();
            tracing::info!(event = "day.loaded", day = %day, summary, "a day was loaded");
            let run = Entered { job: Job::Load, day: Some(*day), started, ended: Timestamp::now(), result, summary };
            let mut tx = db.begin().await?;
            runs::keep_report(&mut tx, &stands).await?;
            runs::add(&mut tx, &run).await?;
            tx.commit().await?;
        }
        out.push(report);
    }
    Ok(out)
}

async fn load(
    db: &mut PgConnection,
    places: &Places<'_>,
    day: Date,
    (accept_doubtful, now): (bool, Timestamp),
) -> Result<Report, LoadError> {
    let opening_of = |name: &str| Some((Input::Opening, Some(places.opening?.day_of(name)?)));
    let list = |path: PathBuf| {
        folder::list(&path, &|name| recognise(name).or_else(|| opening_of(name)))
            .map_err(|problem| LoadError::Folder { folder: path.display().to_string(), problem })
    };
    let (standing, of_day) = (list(places.folder.to_path_buf())?, list(places.folder.join(day.to_string()))?);
    let is_standing = |f: &FoundFile| f.input.is_some_and(|(i, _)| i.is_standing());
    let (standing, elsewhere): (Vec<_>, Vec<_>) = standing.into_iter().partition(is_standing);
    let (misplaced, by_hand): (Vec<_>, Vec<_>) = of_day.into_iter().partition(is_standing);
    let mut standing = standing;
    standing.extend(list(places.downloads.to_path_buf())?.into_iter().filter(is_standing));
    // so that the newest has the last word where several count
    standing.sort_by_key(|f| f.modified);
    let mut of_day = by_hand.clone();
    of_day.extend(list(places.downloads.join(day.to_string()))?);

    let mut run = Run {
        db,
        day,
        margin_files: places.margin_files,
        accept_doubtful,
        now,
        report: Report { day, segments: vec![], files: vec![], unused: vec![], warnings: vec![] },
    };
    run.holidays(&standing).await?;
    run.special_sessions(&standing).await?;
    run.company_actions(&standing).await?;
    run.clients(&standing).await?;
    run.other_names(&standing).await?;
    run.limits(&standing).await?;
    run.own_bans(&standing).await?;
    run.index_limits(&standing).await?;
    run.rules(&standing).await?;
    let calendar = reference::calendar(run.db).await?;
    let mut used = Vec::new();
    for segment in Segment::ALL {
        run.segment(segment, &calendar, &of_day, &mut used).await?;
    }
    let trades = run.report.segments.iter().any(|s| s.state != DayState::Closed);
    if trades {
        run.look_at_actions(calendar.previous_trading_day(Segment::NseCash, day)).await?;
        run.funds(&of_day, &mut used).await?;
    }
    let is_open = |s: &SegmentReport| s.segment == Segment::NseFo && s.state != DayState::Closed;
    if run.report.segments.iter().any(is_open) {
        let previous = calendar.previous_trading_day(Segment::NseFo, day);
        run.bans(previous, &of_day, &mut used).await?;
        run.volatility(previous, &of_day, &mut used).await?;
    }
    run.finish().await?;
    if trades {
        run.opening(places.opening, &of_day, &mut used).await?;
    }

    let mut report = run.report;
    // nobody can do anything about what else an exchange packs into its archives
    let unused = by_hand.iter().filter(|f| !used.contains(&f.name)).map(|f| match f.input {
        Some((input, _)) => format!("{}: not needed for {}", f.name, input.label()),
        None => format!("{}: not a file we know", f.name),
    });
    report.unused.extend(unused);
    report.unused.extend(elsewhere.iter().map(|f| format!("{}: files of a day belong in its folder", f.name)));
    report.unused.extend(misplaced.iter().map(|f| format!("{}: belongs next to the folders of the days", f.name)));
    Ok(report)
}

/// A file that was read and can be believed.
struct Prepared<T> {
    input: Input,
    file_name: String,
    hash: String,
    size: Size,
    bytes: Vec<u8>,
    items: Vec<T>,
    notes: Vec<String>,
}

/// What storing a file came to: lines that were stored, and what there is to say.
type Stored = (usize, Vec<String>);

struct Run<'a> {
    db: &'a mut PgConnection,
    day: Date,
    margin_files: &'a Path,
    accept_doubtful: bool,
    now: Timestamp,
    report: Report,
}

impl Run<'_> {
    async fn holidays(&mut self, files: &[FoundFile]) -> Result<(), LoadError> {
        for file in files.iter().filter(|f| f.input.is_some_and(|(i, _)| i == Input::Holidays)) {
            let Some(list) = self.prepare(Input::Holidays, file, false, files::holidays::holidays).await? else {
                continue;
            };
            let all: Vec<_> = list.items.iter().flatten().cloned().collect();
            let mut tx = self.db.begin().await?;
            let stored = reference::store_holidays(&mut tx, &all).await.map(|()| (list.items.len(), vec![]));
            self.report.files.push(end(tx, self.day, list, stored).await?);
        }
        Ok(())
    }

    async fn special_sessions(&mut self, files: &[FoundFile]) -> Result<(), LoadError> {
        let input = Input::SpecialSessions;
        let Some(file) = newest(files, input) else { return Ok(()) };
        if let Some(list) = self.prepare(input, file, false, files::special_sessions::special_sessions).await? {
            let mut tx = self.db.begin().await?;
            let stored = reference::store_special_sessions(&mut tx, &list.items).await;
            let stored = stored.map(|()| (list.items.len(), vec![]));
            self.report.files.push(end(tx, self.day, list, stored).await?);
        }
        Ok(())
    }

    /// The two lists are stored in one step, because they can move a PAN from one to the other.
    async fn clients(&mut self, files: &[FoundFile]) -> Result<(), LoadError> {
        let mut accounts: Option<Prepared<BrokerAccount>> = None;
        let mut clients: Option<Prepared<Client>> = None;
        if let Some(file) = newest(files, Input::BrokerAccounts) {
            accounts = self.prepare(Input::BrokerAccounts, file, false, files::clients::broker_accounts).await?;
        }
        if let Some(file) = newest(files, Input::Clients) {
            clients = self.prepare(Input::Clients, file, false, files::clients::clients).await?;
        }
        if accounts.is_none() && clients.is_none() {
            return Ok(());
        }
        let mut tx = self.db.begin().await?;
        let result = reference::store_clients(
            &mut tx,
            accounts.as_ref().map(|a| &a.items[..]),
            clients.as_ref().map(|c| &c.items[..]),
        )
        .await;
        let refused = result.is_err();
        let (notes, reasons) = match result {
            Ok(stored) if clients.is_some() && !stored.not_listed.is_empty() => {
                let left = stored.not_listed;
                (vec![format!("{} not in the list stay as they are: {}", left.len(), some_of(&left))], vec![])
            }
            Ok(_) => (vec![], vec![]),
            Err(StoreError::Database(e)) => return Err(e.into()),
            Err(StoreError::Clients(problems)) => (vec![], problems),
            Err(other) => (vec![], vec![other.to_string()]),
        };
        if refused {
            tx.rollback().await?;
            tx = self.db.begin().await?;
        }
        if let Some(list) = accounts {
            let notes = if clients.is_none() { reasons.clone() } else { vec![] };
            self.report.files.push(record(&mut tx, self.day, list, refused, None, notes).await?);
        }
        if let Some(list) = clients {
            let notes = if refused { reasons } else { notes };
            self.report.files.push(record(&mut tx, self.day, list, refused, None, notes).await?);
        }
        tx.commit().await?;
        Ok(())
    }

    async fn other_names(&mut self, files: &[FoundFile]) -> Result<(), LoadError> {
        let input = Input::OtherNames;
        let Some(file) = newest(files, input) else { return Ok(()) };
        if let Some(list) = self.prepare(input, file, false, files::other_names::other_names).await? {
            let mut tx = self.db.begin().await?;
            let stored = reference::store_other_names(&mut tx, &list.items).await;
            let stored = stored.map(|()| (list.items.len(), vec![]));
            self.report.files.push(end(tx, self.day, list, stored).await?);
        }
        Ok(())
    }

    async fn limits(&mut self, files: &[FoundFile]) -> Result<(), LoadError> {
        let input = Input::Limits;
        let Some(file) = newest(files, input) else { return Ok(()) };
        if let Some(list) = self.prepare(input, file, false, limits::read_limit_list).await? {
            let mut tx = self.db.begin().await?;
            limits::store_limits(&mut tx, &list.items).await?;
            let lines = list.items.len();
            self.report.files.push(end(tx, self.day, list, Ok((lines, vec![]))).await?);
        }
        Ok(())
    }

    async fn funds(&mut self, files: &[FoundFile], used: &mut Vec<String>) -> Result<(), LoadError> {
        let input = Input::Funds;
        let Some(file) = self.choose(input, self.day, files, used) else { return Ok(()) };
        // whoever was left out can be a client by now, also one that a person has entered on a page
        let in_use = journal::in_use(self.db, input, self.day, &file.name).await?;
        let again = in_use.as_ref().is_some_and(|f| !f.is_whole);
        let warnings = self.report.warnings.len();
        let Some(list) = self.prepare(input, file, again, files::funds::funds).await? else { return Ok(()) };
        let mut tx = self.db.begin().await?;
        let stored = reference::store_funds(&mut tx, self.day, &list.items).await.map(|unknown| {
            let notes = (!unknown.is_empty())
                .then(|| format!("{} left out: not in the client list: {}", unknown.len(), some_of(&unknown)));
            (list.items.len() - unknown.len(), notes.into_iter().collect())
        });
        let is_as_before = matches!(&stored, Ok((loaded, _))
            if in_use.is_some_and(|f| (&f.hash, f.loaded) == (&list.hash, *loaded)));
        let report = if is_as_before {
            tx.rollback().await?;
            // what there is to say of it was said when it was loaded
            self.report.warnings.truncate(warnings);
            FileReport::new(input, Some(&file.name), Outcome::Unchanged, vec![])
        } else {
            end(tx, self.day, list, stored).await?
        };
        self.report.files.push(report);
        Ok(())
    }

    async fn segment(
        &mut self,
        segment: Segment,
        calendar: &Calendar,
        files: &[FoundFile],
        used: &mut Vec<String>,
    ) -> Result<(), LoadError> {
        let day = self.day;
        if let Some(reason) = calendar.closed(segment, day) {
            let mut notes = vec![reason.to_string()];
            let mut tx = self.db.begin().await?;
            match reference::close_day(&mut tx, segment, day).await {
                Ok(()) => tx.commit().await?,
                Err(StoreError::Database(e)) => return Err(e.into()),
                Err(other) => notes.push(other.to_string()),
            }
            self.report.segments.push(SegmentReport { segment, state: DayState::Closed, notes });
            return Ok(());
        }
        if !calendar.knows_year(segment, day) {
            let year = day.year();
            let warning = format!("{segment}: no holiday list for {year} is loaded, so every weekday counts as open");
            self.report.warnings.push(warning);
        }
        let previous = calendar.previous_trading_day(segment, day);
        // days build on each other: a day that is loaded cannot be followed by the one before it
        let is_ahead = calendar.hours(segment, previous).is_some_and(|h| self.now < h.close);
        if is_ahead && !reference::has_contracts(self.db, segment, previous).await? {
            let notes = vec![format!("{} comes first", in_words(previous))];
            self.report.segments.push(SegmentReport { segment, state: DayState::NotReady, notes });
            return Ok(());
        }

        let mut has_contracts = reference::has_contracts(self.db, segment, day).await?;
        let input = Input::Contracts(segment);
        if let Some(file) = self.choose(input, previous, files, used) {
            let read = |bytes: &[u8]| files::contracts(segment, day, bytes);
            if let Some(list) = self.prepare(input, file, !has_contracts, read).await? {
                let mut tx = self.db.begin().await?;
                let stored = reference::store_contracts(&mut tx, segment, day, &list.items).await.map(|s| {
                    (list.items.len(), vec![format!("{} new, {} changed, {} ended", s.new, s.changed, s.ended)])
                });
                has_contracts |= stored.is_ok();
                self.report.files.push(end(tx, day, list, stored).await?);
            }
        }
        if has_contracts {
            self.changed_contracts(segment).await?;
        }

        let input = Input::ClosingPrices(segment);
        if let Some(file) = self.choose(input, previous, files, used) {
            // those of the day that has just ended can be loaded with its own contracts
            if has_contracts || reference::has_contracts(self.db, segment, previous).await? {
                let read = |bytes: &[u8]| {
                    let mut lines = files::closing_prices::closing_prices(bytes, segment)?;
                    lines.check(|l| other_date(l.date, previous));
                    Ok(lines)
                };
                // a contract that only today's file has named can have a closing price too
                let again = journal::contracts_came_after(self.db, input, day, &[segment]).await?;
                if let Some(list) = self.prepare(input, file, again, read).await? {
                    let mut tx = self.db.begin().await?;
                    let stored = reference::store_closing_prices(&mut tx, segment, previous, &list.items).await;
                    let stored = stored.map(|s| {
                        let unknown = format!("{} left out: no contract file has named the contract", s.unknown);
                        (s.stored, if s.unknown > 0 { vec![unknown] } else { vec![] })
                    });
                    self.report.files.push(end(tx, day, list, stored).await?);
                }
            } else {
                let notes = vec!["they wait for the contracts".to_string()];
                self.report.files.push(FileReport::new(input, Some(&file.name), Outcome::Waiting, notes));
            }
        }

        let indices = match segment {
            Segment::NseFo => Some(Exchange::Nse),
            Segment::Mcx => Some(Exchange::Mcx),
            _ => None,
        };
        if let Some(exchange) = indices {
            self.index_closes(exchange, previous, files, used).await?;
        }
        self.margin_files(segment, previous, files, used).await?;
        let present = Present {
            contracts: has_contracts,
            closing_prices: reference::has_closing_prices(self.db, segment, previous).await?,
            index_closes: match indices {
                Some(exchange) => Some(reference::has_index_closes(self.db, exchange, previous).await?),
                None => None,
            },
        };
        let (state, notes) = judge(present, previous);
        self.report.segments.push(SegmentReport { segment, state, notes });
        Ok(())
    }

    async fn index_closes(
        &mut self,
        exchange: Exchange,
        previous: Date,
        files: &[FoundFile],
        used: &mut Vec<String>,
    ) -> Result<(), LoadError> {
        let input = Input::IndexCloses(exchange);
        let Some(file) = self.choose(input, previous, files, used) else { return Ok(()) };
        let read = |bytes: &[u8]| {
            let mut lines = files::index_closes::index_closes(bytes, exchange)?;
            lines.check(|l| other_date(l.date, previous));
            Ok(lines)
        };
        if let Some(list) = self.prepare(input, file, false, read).await? {
            let mut tx = self.db.begin().await?;
            let stored = reference::store_index_closes(&mut tx, exchange, previous, &list.items).await;
            let stored = stored.map(|()| (list.items.len(), vec![]));
            self.report.files.push(end(tx, self.day, list, stored).await?);
        }
        Ok(())
    }

    /// The positions that clients hold when the day begins. They are worked out in every load, because contracts and
    /// prices that arrived after the file can settle what was open before.
    async fn opening(
        &mut self,
        layout: Option<&Layout>,
        files: &[FoundFile],
        used: &mut Vec<String>,
    ) -> Result<(), LoadError> {
        let input = Input::Opening;
        let Some(layout) = layout else {
            self.report
                .warnings
                .push("no settings say how the broker writes the opening positions, so there are none".into());
            return Ok(());
        };
        let Some(file) = self.choose(input, self.day, files, used) else { return Ok(()) };
        let snapshot = reference::read_snapshot(self.db, self.day).await?;
        if snapshot.days.is_empty() {
            let notes = vec!["they wait for the contracts".to_string()];
            self.report.files.push(FileReport::new(input, Some(&file.name), Outcome::Waiting, notes));
            return Ok(());
        }
        let read = |bytes: &[u8]| positions::read_broker_file(bytes, layout);
        let Some(mut list) = self.prepare(input, file, true, read).await? else { return Ok(()) };
        let expired = self.expired(&list.items, &snapshot).await?;
        let changed = reference::read_changed(self.db, self.day, snapshot.other_names.clone()).await?;
        let former = Former { finder: Finder::new(Arc::new(changed.formerly)), changes: changed.changes };
        let finder = Finder::new(Arc::new(snapshot));
        let opened = Matching::new(self.day, &finder, &expired, &former, layout.counts_in).open(&list.items);

        list.notes.extend(opened.taken_as.iter().cloned());
        list.notes.extend(name_some(&opened.left_out));
        let in_use = journal::in_use(self.db, input, self.day, &list.file_name).await?;
        let same_file = in_use.is_some_and(|f| f.hash == list.hash);
        let mut tx = self.db.begin().await?;
        let is_new = positions::store_opening(&mut tx, self.day, OpenedBy::Broker, &opened).await?;
        let report = if same_file && !is_new {
            FileReport::new(input, Some(&list.file_name), Outcome::Unchanged, list.notes)
        } else {
            let loaded = list.items.len() - opened.left_out.len();
            record(&mut tx, self.day, list, false, Some(loaded), vec![]).await?
        };
        tx.commit().await?;
        self.report.files.push(report);
        Ok(())
    }

    /// Finds the contracts of `lines` that ended before the day.
    async fn expired(&mut self, lines: &[BrokerLine], today: &Snapshot) -> Result<Finder, LoadError> {
        let first = lines.iter().filter_map(|l| l.contract.expiry()).min().filter(|e| *e < self.day);
        let expired = match first {
            Some(first) => reference::read_expired(self.db, first, self.day, today.other_names.clone()).await?,
            None => Snapshot::default(),
        };
        Ok(Finder::new(Arc::new(expired)))
    }

    /// Unlike the other files, all of a day are kept: the live margin and the peak use different ones.
    async fn margin_files(
        &mut self,
        segment: Segment,
        previous: Date,
        files: &[FoundFile],
        used: &mut Vec<String>,
    ) -> Result<(), LoadError> {
        for kind in FileKind::ALL.into_iter().filter(|k| k.segment() == segment) {
            let mut mine: Vec<_> = files
                .iter()
                .filter_map(|found| match found.input {
                    Some((Input::Margin(file), Some(made_on))) if file.kind == kind => Some((made_on, file, found)),
                    _ => None,
                })
                .collect();
            // of two with the same number the newer one, as for every other input. The other stays unused.
            mine.sort_by_key(|(made_on, file, found)| (*made_on, file.edition, Reverse(found.modified)));
            mine.dedup_by_key(|(made_on, file, _)| (*made_on, file.edition));
            for (made_on, file, found) in &mine {
                used.push(found.name.clone());
                let input = Input::Margin(*file);
                if !(previous..=self.day).contains(made_on) {
                    let notes = vec![not_for(*made_on, self.day)];
                    self.report.files.push(FileReport::new(input, Some(&found.name), Outcome::Refused, notes));
                    continue;
                }
                let read = |bytes: &[u8]| day_files::check(kind, *made_on, bytes);
                // the journal knows what was loaded, but not whether another file took its place or its copy is gone
                let folder = self.margin_files;
                let again = !day_files::is_stored(self.db, folder, *file, *made_on, &found.name).await?;
                let Some(list) = self.prepare(input, found, again, read).await? else { continue };
                let (name, hash) = (list.file_name.clone(), list.hash.clone());
                let mut tx = self.db.begin().await?;
                let entry = StoredFile { file: *file, made_on: *made_on, name, hash };
                day_files::store(&mut tx, self.margin_files, &entry, &list.bytes).await?;
                self.report.files.push(record(&mut tx, self.day, list, false, None, vec![]).await?);
                tx.commit().await?;
            }
            if mine.is_empty() {
                let stored = day_files::stored(self.db, previous, self.day).await?;
                if !stored.iter().any(|f| f.file.kind == kind) {
                    let input = Input::Margin(DayFile { kind, edition: 0 });
                    let notes = kind.without_it().map(String::from).into_iter().collect();
                    self.report.files.push(FileReport::new(input, None, Outcome::Missing, notes));
                }
            }
        }
        Ok(())
    }

    /// The file to load for `input`: of several, the one for the latest date, and of these the newest. Reports what is
    /// missing or for another date.
    fn choose<'f>(
        &mut self,
        input: Input,
        previous: Date,
        files: &'f [FoundFile],
        used: &mut Vec<String>,
    ) -> Option<&'f FoundFile> {
        let (first, last) = input.dates(self.day, previous);
        let mine = || files.iter().filter(|f| f.input.is_some_and(|(i, _)| i == input));
        let date = |f: &FoundFile| f.input.and_then(|(_, date)| date);
        let fits = mine().filter(|f| date(f).is_none_or(|d| (first..=last).contains(&d)));
        if let Some(file) = fits.max_by_key(|f| (date(f), f.modified)) {
            used.push(file.name.clone());
            return Some(file);
        }
        let (outcome, file_name, notes) = match mine().max_by_key(|f| date(f)) {
            Some(file) => {
                used.push(file.name.clone());
                let note = date(file).map(|of| match input {
                    Input::Contracts(_) if of == self.day => {
                        format!("NSE made it after the close of {}, so it is for the trading day after", in_words(of))
                    }
                    _ => not_for(of, last),
                });
                (Outcome::Refused, Some(&file.name[..]), note.into_iter().collect())
            }
            None => (Outcome::Missing, None, vec![]),
        };
        self.report.files.push(FileReport::new(input, file_name, outcome, notes));
        None
    }

    /// Reads a file and decides whether it can be loaded. `None` when there is nothing to do; the report says why.
    /// With `again` it is loaded although nothing in it is new.
    async fn prepare<T>(
        &mut self,
        input: Input,
        file: &FoundFile,
        again: bool,
        read: impl Fn(&[u8]) -> Result<Lines<T>, FileProblem>,
    ) -> Result<Option<Prepared<T>>, LoadError> {
        let bytes = match file.read() {
            Ok(bytes) => bytes,
            Err(e) => {
                self.refuse_unread(input, file, format!("it cannot be opened: {e}")).await?;
                return Ok(None);
            }
        };
        let hash = hash(&bytes);
        let in_use = journal::in_use(self.db, input, self.day, &file.name).await?;
        let is_in_use = in_use.is_some_and(|f| f.hash == hash);
        if !again && is_in_use {
            self.report.files.push(FileReport::new(input, Some(&file.name), Outcome::Unchanged, vec![]));
            return Ok(None);
        }
        let size = Size { lines: 0, good: 0, bad: 0 };
        let file_name = file.name.clone();
        let mut out = Prepared { input, file_name, hash, size, bytes, items: vec![], notes: vec![] };
        match read(&out.bytes) {
            Err(problem) => out.notes.push(problem.to_string()),
            Ok(lines) => {
                out.size = Size { lines: lines.total(), good: lines.good.len(), bad: lines.bad.total() };
                out.notes = describe("left out", &lines.left_out);
                out.notes.extend(describe("cannot be read", &lines.bad));
                out.items = lines.good;
                let last = if input.differs_in_length() { None } else { journal::last_lines(self.db, input).await? };
                match doubt(out.size, last, input.needs_every_line()) {
                    _ if out.items.is_empty() => out.notes.push("no line of it can be used".into()),
                    // what is in use was believed before, or a person accepted it
                    Some(reason) if !self.accept_doubtful && !is_in_use => out.notes.push(reason),
                    doubt => {
                        out.notes.extend(doubt.map(|reason| format!("accepted by hand, although {reason}")));
                        self.note_age(&mut out).await?;
                        return Ok(Some(out));
                    }
                }
            }
        }
        let mut tx = self.db.begin().await?;
        self.report.files.push(record(&mut tx, self.day, out, true, None, vec![]).await?);
        tx.commit().await?;
        Ok(None)
    }

    /// The downloads read the record and ask again for what was refused, so this needs an entry too.
    async fn refuse_unread(&mut self, input: Input, file: &FoundFile, why: String) -> Result<(), LoadError> {
        // of a file that nobody can read at all there is no content to enter
        let Ok(hash) = file.hash() else {
            self.report.files.push(FileReport::new(input, Some(&file.name), Outcome::Refused, vec![why]));
            return Ok(());
        };
        let (size, remarks) = (Size { lines: 0, good: 0, bad: 0 }, vec![why]);
        let entry =
            Entry { day: self.day, input, file_name: &file.name, hash: &hash, size, loaded: None, remarks: &remarks };
        journal::add(self.db, entry).await?;
        self.report.files.push(FileReport::new(input, Some(&file.name), Outcome::Refused, remarks));
        Ok(())
    }

    /// Contracts and funds change every day, so the same file again is an old one that nobody replaced. The name does not
    /// always tell: MCX's contracts and the funds have no date, and the others may be dated a day early.
    async fn note_age<T>(&mut self, out: &mut Prepared<T>) -> Result<(), LoadError> {
        if !matches!(out.input, Input::Contracts(_) | Input::Funds) {
            return Ok(());
        }
        if let Some(earlier) = journal::earlier_day_of(self.db, out.input, self.day, &out.hash).await? {
            let earlier = in_words(earlier);
            out.notes.push(format!("it is the same file as on {earlier}, so it may be old"));
            self.report.warnings.push(format!("{}: the same file as on {earlier}", out.input.label()));
        }
        Ok(())
    }

    async fn finish(&mut self) -> Result<(), LoadError> {
        let open = self.report.segments.iter().filter(|s| s.state != DayState::Closed);
        let states: Vec<(Segment, DayState)> = open.map(|s| (s.segment, s.state)).collect();
        let before = reference::states_of(self.db, self.day).await?;
        let is_told = !reference::is_untold(self.db).await?;
        if is_told && states.iter().all(|(segment, state)| before.get(segment) == Some(state)) {
            // the other programs would read the whole day again for nothing
            return Ok(());
        }
        let mut tx = self.db.begin().await?;
        match reference::finish_day(&mut tx, self.day, &states).await {
            Ok(()) => Ok(tx.commit().await?),
            Err(StoreError::Database(e)) => Err(e.into()),
            Err(other) => Err(sqlx::Error::Protocol(other.to_string()).into()),
        }
    }
}

fn newest(files: &[FoundFile], input: Input) -> Option<&FoundFile> {
    files.iter().filter(|f| f.input.is_some_and(|(i, _)| i == input)).max_by_key(|f| f.modified)
}

fn not_for(found: Date, wanted: Date) -> String {
    format!("it is for {} and not for {}", in_words(found), in_words(wanted))
}

fn other_date(found: Date, wanted: Date) -> Option<Refusal> {
    (found != wanted)
        .then(|| Refusal::Bad(format!("the line is for {} and not for {}", in_words(found), in_words(wanted))))
}

fn describe(what: &str, refused: &Refused) -> Vec<String> {
    refused
        .reasons()
        .map(|(reason, count)| format!("{} {what}: {reason} (first on line {})", count.lines, count.first_line))
        .collect()
}

/// The first few codes of a list.
fn some_of(codes: &[String]) -> String {
    let more = if codes.len() > 5 { ", …" } else { "" };
    format!("{}{more}", codes[..codes.len().min(5)].join(", "))
}

/// Lines without a contract, one by one because a person has to look into each.
fn name_some(left_out: &[LeftOut]) -> Vec<String> {
    const MOST: usize = 20;
    let one = |l: &LeftOut| format!("line {} left out: client {}, {}: {}", l.line, l.client, l.contract, l.reason);
    let mut out: Vec<String> = left_out.iter().take(MOST).map(one).collect();
    if left_out.len() > MOST {
        out.push(format!("and {} more lines left out", left_out.len() - MOST));
    }
    out
}

/// Ends the step of one file: keeps it with its entry in the record, or takes it back and records why.
async fn end<T>(
    mut tx: Transaction<'_, Postgres>,
    day: Date,
    list: Prepared<T>,
    stored: Result<Stored, StoreError>,
) -> Result<FileReport, LoadError> {
    let (refused, loaded, notes) = match stored {
        Ok((loaded, notes)) => (false, Some(loaded), notes),
        Err(StoreError::Database(e)) => return Err(e.into()),
        // found before anything was written
        Err(other) => (true, None, vec![other.to_string()]),
    };
    let report = record(&mut tx, day, list, refused, loaded, notes).await?;
    tx.commit().await?;
    Ok(report)
}

/// Enters a file into the record. All its good lines count as loaded when `loaded` does not say otherwise.
async fn record<T>(
    db: &mut PgConnection,
    day: Date,
    list: Prepared<T>,
    refused: bool,
    loaded: Option<usize>,
    more: Vec<String>,
) -> Result<FileReport, LoadError> {
    let Prepared { input, file_name, hash, size, mut notes, .. } = list;
    notes.extend(more);
    let loaded = (!refused).then(|| loaded.unwrap_or(size.good));
    journal::add(db, Entry { day, input, file_name: &file_name, hash: &hash, size, loaded, remarks: &notes }).await?;
    // whoever needs the opening positions looks at their own number
    if loaded.is_some() && input != Input::Opening {
        reference::tell_later(db).await?;
    }
    let outcome = loaded.map_or(Outcome::Refused, |loaded| Outcome::Loaded { lines: size.lines, loaded });
    Ok(FileReport::new(input, Some(&file_name), outcome, notes))
}
