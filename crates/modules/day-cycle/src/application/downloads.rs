//! Asks the exchanges for the files that the days need, again and again until they are there.

mod fetch;
mod site;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::{Check, State, ist};
use reference::Calendar;
use tokio::task::{JoinError, JoinSet};
use tokio::time::{Instant, timeout_at};

use self::fetch::{Fetched, Fetcher, Login};
use self::site::Site;
use crate::adapters::download::{Fault, Secured};
use crate::adapters::folder;
use crate::domain::downloads::{Kept, MCX_MEMBERS, NSE_MEMBERS, Source, Wanted, files, lists};
use crate::domain::input::{Input, recognise};
use crate::domain::logins::{McxLogin, NseLogin};
use crate::domain::plan::days_to_load;

const NAME: &str = "Downloads";
/// How many files the status page names for one reason.
const MOST: usize = 4;
/// So long the status page waits for the sites. A file that takes longer goes on coming.
const PATIENCE: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
pub struct DownloadPlaces {
    /// Where people put files. What is there already is not fetched.
    pub by_hand: PathBuf,
    /// Our own, with the same folders in it.
    pub downloads: PathBuf,
    pub nse_login: PathBuf,
    pub mcx_login: PathBuf,
}

pub struct Downloads {
    places: DownloadPlaces,
    fetcher: Arc<Fetcher>,
    nse: Site<NseLogin>,
    mcx: Site<McxLogin>,
    /// When each file was asked for last, and what came of it.
    asked: HashMap<Key, (Timestamp, Result<(), Fault>)>,
    /// Faults that are in the log already, with a file of each.
    logged: BTreeMap<String, String>,
    /// The work at each site, and the sites that it goes on at.
    running: JoinSet<Fetched>,
    busy: BTreeSet<String>,
    patience: Duration,
}

/// A file by its day and name.
type Key = (Option<Date>, String);

fn key(wanted: &Wanted) -> Key {
    (wanted.day, wanted.name.clone())
}

impl Downloads {
    pub fn new(places: DownloadPlaces, secured: Secured) -> Self {
        let memory = |of: &str| places.downloads.join(format!(".refused-{of}"));
        Self {
            nse: Site::new(NSE_MEMBERS, memory("nse")),
            mcx: Site::new(MCX_MEMBERS, memory("mcx")),
            fetcher: Arc::new(Fetcher { downloads: places.downloads.clone(), secured }),
            places,
            asked: HashMap::new(),
            logged: BTreeMap::new(),
            running: JoinSet::new(),
            busy: BTreeSet::new(),
            patience: PATIENCE,
        }
    }

    /// Fetches everything that is due, and gives what the status page says about it.
    pub async fn step(&mut self, calendar: &Calendar, now: Timestamp) -> io::Result<Check> {
        self.nse.read(&self.places.nse_login, NseLogin::read);
        self.mcx.read(&self.places.mcx_login, McxLogin::read);
        // what has come since the last look
        while let Some(done) = self.running.try_join_next() {
            self.take(done, now);
        }
        let wanted = self.missing(calendar, now)?;
        self.start(&wanted, now);
        let until = Instant::now() + self.patience;
        while let Ok(Some(done)) = timeout_at(until, self.running.join_next()).await {
            self.take(done, now);
        }
        self.nse.remember();
        self.mcx.remember();
        let still: Vec<Key> = wanted.iter().map(key).collect();
        // a list that has come is not wanted any more, and its entry is what says so
        self.asked.retain(|key, _| key.0.is_none() || still.contains(key));
        let missing = self.missing(calendar, now)?;
        self.log(&missing);
        let newest = self.newest_edition(&missing)?;
        Ok(self.describe(&missing, newest, now))
    }

    /// Asks every site for what is due, except the ones that are at work and those whose login may not be used now.
    fn start(&mut self, wanted: &[Wanted], now: Timestamp) {
        let mut due: BTreeMap<&str, Vec<&Wanted>> = BTreeMap::new();
        for wanted in wanted.iter().filter(|w| self.is_due(w, now)) {
            due.entry(wanted.source.site()).or_default().push(wanted);
        }
        for (site, mut files) in due {
            let login = match site {
                NSE_MEMBERS => self.nse.usable(now).map(Login::Nse),
                MCX_MEMBERS => self.mcx.usable(now).map(Login::Mcx),
                _ => Some(Login::NotNeeded),
            };
            let Some(login) = login.filter(|_| !self.busy.contains(site)) else { continue };
            files.sort_by_key(|w| !matches!(self.asked.get(&key(w)), Some((_, Err(Fault::NotAsked(_))))));
            self.busy.insert(site.into());
            let (fetcher, site) = (Arc::clone(&self.fetcher), site.to_string());
            let files = files.into_iter().cloned().collect();
            self.running.spawn(async move { fetcher.fetch(site, login, files).await });
        }
    }

    fn take(&mut self, done: Result<Fetched, JoinError>, now: Timestamp) {
        let done = done.unwrap_or_else(|e| std::panic::resume_unwind(e.into_panic()));
        self.busy.remove(&done.site);
        match &done.login {
            Login::NotNeeded => {}
            Login::Nse(login) => self.nse.note(login, &done.signed_in, now),
            Login::Mcx(login) => self.mcx.note(login, &done.signed_in, now),
        }
        self.asked.extend(done.files.into_iter().map(|(key, result)| (key, (now, result))));
    }

    /// What can be out by now and is not there.
    fn missing(&self, calendar: &Calendar, now: Timestamp) -> io::Result<Vec<Wanted>> {
        let today = ist::from_utc(now).date();
        let mut out: Vec<Wanted> = lists(today).into_iter().filter(|w| !self.has_come(w, today)).collect();
        for day in days_to_load(calendar, now) {
            let kept = self.kept(day)?;
            out.extend(files(calendar, day).into_iter().filter(|wanted| {
                !kept.iter().any(|(input, kept)| wanted.is_for(*input) && wanted.is_done_with(kept, now))
            }));
        }
        out.retain(|w| w.from <= now);
        Ok(out)
    }

    /// Whether a list was fetched today. Its file does not tell, because it is the same on most days.
    fn has_come(&self, list: &Wanted, today: Date) -> bool {
        self.asked.get(&key(list)).is_some_and(|(at, result)| result.is_ok() && ist::from_utc(*at).date() == today)
    }

    /// The files of a day that are there, whoever has put them there.
    fn kept(&self, day: Date) -> io::Result<Vec<(Input, Kept)>> {
        let mut out = Vec::new();
        for (root, by_hand) in [(&self.places.by_hand, true), (&self.places.downloads, false)] {
            for found in folder::list(&root.join(day.to_string()), &recognise)? {
                let Some((input, date)) = found.input else { continue };
                out.push((input, Kept { name: found.name, date, by_hand }));
            }
        }
        Ok(out)
    }

    /// Nobody knows when MCX makes the next edition, so a person has to see which one is the newest.
    fn newest_edition(&self, missing: &[Wanted]) -> io::Result<Option<String>> {
        let Some(wanted) = missing.iter().rfind(|w| w.has_several()) else { return Ok(None) };
        let kept = wanted.day.map(|day| self.kept(day)).transpose()?.unwrap_or_default();
        let newest = kept.into_iter().filter(|(input, _)| wanted.is_for(*input)).map(|(_, kept)| kept.name).max();
        Ok(newest.map(|name| format!("the newest {} is {name}", wanted.input.label())))
    }

    fn is_due(&self, wanted: &Wanted, now: Timestamp) -> bool {
        self.asked.get(&key(wanted)).is_none_or(|(at, _)| now.duration_since(*at) >= wanted.every())
    }

    /// The same fault is logged once. That a file is not there yet is none. Gives how many were new.
    fn log(&mut self, missing: &[Wanted]) -> usize {
        let mut faults = BTreeMap::new();
        for wanted in missing {
            if let Some((_, Err(problem))) = self.asked.get(&key(wanted))
                && !matches!(problem, Fault::NotThere(_) | Fault::NotAsked(_))
            {
                faults.entry(problem.to_string()).or_insert_with(|| wanted.name.clone());
            }
        }
        let mut new = 0;
        for (problem, file) in faults.iter().filter(|(problem, _)| !self.logged.contains_key(*problem)) {
            tracing::warn!(event = "download.failed", file, problem, "a file cannot be fetched");
            new += 1;
        }
        self.logged = faults;
        new
    }

    fn describe(&self, missing: &[Wanted], newest_edition: Option<String>, now: Timestamp) -> Check {
        let has_login = |w: &&Wanted| match w.source {
            Source::Web(_) => true,
            Source::NseMembers { .. } => self.nse.login.is_some(),
            Source::McxMembers { .. } => self.mcx.login.is_some(),
        };
        // of those that come all day long, the ones that are out are there
        let has_all = |w: &&Wanted| w.has_several() && matches!(self.asked.get(&key(w)), Some((_, Ok(()))));
        let mine: Vec<&Wanted> = missing.iter().filter(has_login).filter(|w| !has_all(w)).collect();
        let late: Vec<&&Wanted> = mine.iter().filter(|w| now >= w.by).collect();
        let mut state = State::Ok;
        let mut parts = Vec::new();
        if !late.is_empty() {
            state = State::Warning;
            parts.push(format!("late: {}", self.by_reason(&late)));
        }
        let early = mine.len() - late.len();
        if early > 0 {
            let broken = mine.iter().filter(|w| now < w.by).filter_map(|w| match self.asked.get(&key(w)) {
                Some((_, Err(problem @ (Fault::Broken(_) | Fault::Unusable(_))))) => Some(problem.to_string()),
                _ => None,
            });
            let why = broken.min().map(|p| format!(", the last fault: {p}")).unwrap_or_default();
            state = state.max(State::Waiting);
            parts.push(format!("{early} not there yet{why}"));
        }
        if parts.is_empty() {
            parts.push("everything that can be out has come".into());
        }
        parts.extend(newest_edition);
        for problem in self.fetcher.secured.problems() {
            state = State::Failed;
            parts.push(format!("{problem}, so it is not used"));
        }
        for (bad, detail) in [self.nse.describe(), self.mcx.describe()].into_iter().flatten() {
            state = state.max(bad);
            parts.push(detail);
        }
        Check::new(NAME, state, parts.join("; "))
    }

    /// When a site is away, all its files are late for one reason, and that is said once.
    fn by_reason(&self, late: &[&&Wanted]) -> String {
        let mut reasons: Vec<(String, Vec<String>)> = Vec::new();
        for wanted in late {
            let reason = match self.asked.get(&key(wanted)) {
                Some((_, Err(problem))) => format!(": {problem}"),
                None if self.busy.contains(wanted.source.site()) => ": the site has not answered yet".into(),
                _ => String::new(),
            };
            let file = format!("{} ({})", wanted.input.label(), wanted.name);
            match reasons.iter_mut().find(|(r, _)| *r == reason) {
                Some((_, files)) => files.push(file),
                None => reasons.push((reason, vec![file])),
            }
        }
        let one = |(reason, files): &(String, Vec<String>)| {
            let more = files.len().saturating_sub(MOST);
            let named = files[..files.len() - more].join(", ");
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            format!("{named}{more}{reason}")
        };
        reasons.iter().map(one).collect::<Vec<_>>().join("; ")
    }
}

#[cfg(test)]
mod tests;
