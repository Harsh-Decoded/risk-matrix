//! Asks the exchanges for the files that the days need, again and again until they are there.

mod fetch;
mod site;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::path::{Path, PathBuf};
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
use crate::adapters::folder::{self, FoundFile};
use crate::domain::downloads::{Kept, MCX_MEMBERS, Missing, NSE_MEMBERS, Said, Source, Verdict, Wanted, files, lists};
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

    /// Fetches everything that is due, and gives what the status page says about it. `verdicts` are those of the load.
    pub async fn step(&mut self, calendar: &Calendar, verdicts: &[Verdict], now: Timestamp) -> io::Result<Check> {
        self.nse.read(&self.places.nse_login, NseLogin::read);
        self.mcx.read(&self.places.mcx_login, McxLogin::read);
        // what has come since the last look
        while let Some(done) = self.running.try_join_next() {
            self.take(done, now);
        }
        self.start(self.missing(calendar, verdicts, now)?, now);
        let until = Instant::now() + self.patience;
        while let Ok(Some(done)) = timeout_at(until, self.running.join_next()).await {
            self.take(done, now);
        }
        self.nse.remember();
        self.mcx.remember();
        let days = days_to_load(calendar, now);
        self.asked.retain(|(day, _), _| day.is_none_or(|day| days.contains(&day)));
        let missing = self.missing(calendar, verdicts, now)?;
        self.log(&missing);
        Ok(self.describe(&missing, now))
    }

    /// Asks every site for what is due, except the ones that are at work and those whose login may not be used now.
    fn start(&mut self, missing: Vec<Missing>, now: Timestamp) {
        let mut due: BTreeMap<String, Vec<Missing>> = BTreeMap::new();
        for missing in missing.into_iter().filter(|m| self.is_due(&m.wanted, now)) {
            due.entry(missing.wanted.source.site().into()).or_default().push(missing);
        }
        for (site, mut files) in due {
            let login = match &site[..] {
                NSE_MEMBERS => self.nse.usable(now).map(Login::Nse),
                MCX_MEMBERS => self.mcx.usable(now).map(Login::Mcx),
                _ => Some(Login::NotNeeded),
            };
            let Some(login) = login.filter(|_| !self.busy.contains(&site)) else { continue };
            files.sort_by_key(|m| !matches!(self.last(&m.wanted), Some(Err(Fault::NotAsked(_)))));
            self.busy.insert(site.clone());
            let fetcher = Arc::clone(&self.fetcher);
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

    /// What can be out by now and is still of the day, and is not there or not good enough.
    fn missing(&self, calendar: &Calendar, verdicts: &[Verdict], now: Timestamp) -> io::Result<Vec<Missing>> {
        let today = ist::from_utc(now).date();
        let mut out = self.missing_lists(verdicts, today)?;
        for day in days_to_load(calendar, now) {
            let all = self.kept(day, verdicts)?;
            for wanted in files(calendar, day) {
                let kept: Vec<Kept> =
                    all.iter().filter(|(input, _)| wanted.is_for(*input)).map(|(_, kept)| kept.clone()).collect();
                if !kept.iter().any(|k| wanted.is_done_with(k, now)) {
                    out.push(Missing { broken: self.broken(&wanted), wanted, kept });
                }
            }
        }
        out.retain(|m| m.wanted.from <= now && m.wanted.until.is_none_or(|until| now < until));
        Ok(out)
    }

    /// A list that the load has refused is asked for again too.
    fn missing_lists(&self, verdicts: &[Verdict], today: Date) -> io::Result<Vec<Missing>> {
        let mut refused = files_in(&self.places.downloads, false, &verdicts.iter().collect::<Vec<_>>())?;
        refused.retain(|(_, kept)| kept.said == Some(Said::Refused));
        let all = lists(today).into_iter().map(|wanted| {
            let mine = refused.iter().filter(|(_, kept)| kept.name == wanted.name);
            Missing { kept: mine.map(|(_, kept)| kept.clone()).collect(), wanted, broken: BTreeMap::new() }
        });
        Ok(all.filter(|m| !m.kept.is_empty() || !self.has_come(&m.wanted, today)).collect())
    }

    /// What came of it when the file was asked for last.
    fn last(&self, wanted: &Wanted) -> Option<&Result<(), Fault>> {
        self.asked.get(&key(wanted)).map(|(_, result)| result)
    }

    /// The files of a pattern at which the connection broke when they were asked for last.
    fn broken(&self, wanted: &Wanted) -> BTreeMap<String, Timestamp> {
        let of_day = self.asked.iter().filter(|((day, _), _)| *day == wanted.day && wanted.has_several());
        let broken = of_day.filter(|(_, (_, result))| matches!(result, Err(Fault::Broken(_))));
        broken.map(|((_, name), (at, _))| (name.clone(), *at)).collect()
    }

    /// Whether a list was fetched today. Its file does not tell, because it is the same on most days.
    fn has_come(&self, list: &Wanted, today: Date) -> bool {
        self.asked.get(&key(list)).is_some_and(|(at, result)| result.is_ok() && ist::from_utc(*at).date() == today)
    }

    /// The files of a day that are there, whoever has put them there.
    fn kept(&self, day: Date, verdicts: &[Verdict]) -> io::Result<Vec<(Input, Kept)>> {
        let of_day: Vec<&Verdict> = verdicts.iter().filter(|v| v.day == day).collect();
        let mut out = files_in(&self.places.by_hand.join(day.to_string()), true, &of_day)?;
        out.extend(files_in(&self.places.downloads.join(day.to_string()), false, &of_day)?);
        Ok(out)
    }

    fn is_due(&self, wanted: &Wanted, now: Timestamp) -> bool {
        self.asked.get(&key(wanted)).is_none_or(|(at, _)| now.duration_since(*at) >= wanted.every())
    }

    /// The same fault is logged once. That a file is not there yet is none. Gives how many were new.
    fn log(&mut self, missing: &[Missing]) -> usize {
        let mut faults = BTreeMap::new();
        for Missing { wanted, .. } in missing {
            if let Some(Err(problem)) = self.last(wanted)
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

    fn describe(&self, missing: &[Missing], now: Timestamp) -> Check {
        let mut state = State::Ok;
        let mut parts = Vec::new();
        let (mut refused, mut late, mut early, mut in_use) = (vec![], vec![], vec![], vec![]);
        for m in missing.iter().filter(|m| self.has_login(&m.wanted)) {
            let before = refused.len();
            refused.extend(m.refused().map(|name| (m, name)));
            // of those that come all day long, the ones that are out are there
            let has_all = m.wanted.has_several() && self.last(&m.wanted) == Some(&Ok(()));
            if refused.len() > before || has_all {
                continue;
            }
            match m.in_use() {
                _ if now < m.wanted.by => early.push(m),
                Some(name) if !m.wanted.has_several() => in_use.push((m, name)),
                _ => late.push((m, &m.wanted.name[..])),
            }
        }
        if !refused.is_empty() {
            state = State::Warning;
            parts.push(format!("refused by the load, and asked for again: {}", self.by_reason(&refused)));
        }
        if !late.is_empty() {
            state = State::Warning;
            parts.push(format!("late: {}", self.by_reason(&late)));
        }
        if !early.is_empty() {
            let broken = early.iter().filter_map(|m| match self.last(&m.wanted) {
                Some(Err(problem @ (Fault::Broken(_) | Fault::Unusable(_)))) => Some(problem.to_string()),
                _ => None,
            });
            let why = broken.min().map(|p| format!(", the last fault: {p}")).unwrap_or_default();
            state = state.max(State::Waiting);
            parts.push(format!("{} not there yet{why}", early.len()));
        }
        if !in_use.is_empty() {
            parts.push(format!("in use until a newer one comes: {}", named(&in_use)));
        }
        if parts.is_empty() {
            parts.push("everything that can be out has come".into());
        }
        // nobody knows when MCX makes the next edition, so a person has to see which one is the newest
        if let Some(m) = missing.iter().rfind(|m| m.wanted.has_several())
            && let Some(name) = m.newest()
        {
            parts.push(format!("the newest {} is {name}", m.wanted.input.label()));
        }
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

    /// Without one the files are placed by hand, and the load says what is missing.
    fn has_login(&self, wanted: &Wanted) -> bool {
        match wanted.source {
            Source::Web(_) => true,
            Source::NseMembers { .. } => self.nse.login.is_some(),
            Source::McxMembers { .. } => self.mcx.login.is_some(),
        }
    }

    /// When a site is away, all its files are late for one reason, and that is said once.
    fn by_reason(&self, files: &[(&Missing, &str)]) -> String {
        let mut reasons: Vec<(String, Vec<(&Missing, &str)>)> = Vec::new();
        for (missing, name) in files {
            let reason = self.why(missing).map(|why| format!(": {why}")).unwrap_or_default();
            match reasons.iter_mut().find(|(r, _)| *r == reason) {
                Some((_, files)) => files.push((missing, name)),
                None => reasons.push((reason, vec![(missing, name)])),
            }
        }
        reasons.iter().map(|(reason, files)| format!("{}{reason}", named(files))).collect::<Vec<_>>().join("; ")
    }

    fn why(&self, missing: &Missing) -> Option<String> {
        let kept = missing.kept.last();
        match self.last(&missing.wanted) {
            Some(Err(problem)) => Some(problem.to_string()),
            None if self.busy.contains(missing.wanted.source.site()) => Some("the site has not answered yet".into()),
            _ => match kept?.said {
                Some(Said::Old) => Some(format!("{} is the same as on an earlier day", kept?.name)),
                None => Some("the load has not looked at it yet".into()),
                Some(Said::Unsure) => {
                    let why = "is of this day, because there is none of the trading day before";
                    Some(format!("nobody can tell whether {} {why}", kept?.name))
                }
                Some(Said::New | Said::Refused) => None,
            },
        }
    }
}

/// The files of a folder that we know, and what the load has said about each.
fn files_in(folder: &Path, by_hand: bool, verdicts: &[&Verdict]) -> io::Result<Vec<(Input, Kept)>> {
    let known = folder::list(folder, &recognise)?.into_iter().filter_map(|found| {
        let (input, date) = found.input?;
        let said = said_about(&found, verdicts);
        Some((input, Kept { name: found.name, date, by_hand, said }))
    });
    Ok(known.collect())
}

/// The last word of the load about this very file. Another one of its name can lie in the other folder, or can have.
fn said_about(found: &FoundFile, verdicts: &[&Verdict]) -> Option<Said> {
    let written = Timestamp::try_from(found.modified).ok()?;
    let mut about: Vec<_> = verdicts.iter().filter(|v| v.file_name == found.name && written <= v.at).collect();
    // to read a file takes time, so this is done only when the name does not tell which one is meant
    if about.iter().any(|v| v.hash != about[0].hash) {
        let hash = folder::hash(&found.read().ok()?);
        about.retain(|v| v.hash == hash);
    }
    about.into_iter().max_by_key(|v| v.at).map(|v| v.said)
}

fn named(files: &[(&Missing, &str)]) -> String {
    let one = |(missing, name): &(&Missing, &str)| format!("{} ({name})", missing.wanted.input.label());
    let more = files.len().saturating_sub(MOST);
    let named = files[..files.len() - more].iter().map(one).collect::<Vec<_>>().join(", ");
    if more > 0 { format!("{named} and {more} more") } else { named }
}

#[cfg(test)]
mod tests;
