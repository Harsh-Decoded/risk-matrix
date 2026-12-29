//! Asks the exchanges for the files that the days need, again and again until they are there.

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::{Check, State, ist};
use reference::{Calendar, files as readers, in_words};

use crate::adapters::download::{Fault, Secured, mcx_members, nse_members, web};
use crate::adapters::{folder, refusals};
use crate::domain::downloads::{Kept, Source, Wanted, files, lists};
use crate::domain::input::{Input, recognise};
use crate::domain::logins::{McxLogin, NseLogin, Refusals, SignIns};
use crate::domain::plan::days_to_load;

const NAME: &str = "Downloads";
/// How many files the status page names for one reason.
const MOST: usize = 4;

#[derive(Debug, Clone)]
pub struct DownloadPlaces {
    /// Where people put files. What is there already is not fetched.
    pub by_hand: PathBuf,
    /// Our own, with the same folders in it.
    pub downloads: PathBuf,
    pub nse_login: PathBuf,
    pub mcx_login: PathBuf,
}

/// One of the sites on which only members can get files.
#[derive(Debug)]
struct Site<L> {
    /// How people call it.
    name: &'static str,
    login: Option<L>,
    /// Why there is no login.
    problem: Option<String>,
    sign_ins: SignIns,
    /// The login that these are counted for, and since when its file is as it is.
    counted: Option<(L, Timestamp)>,
    /// Where they are kept for the next start, and what is kept there.
    memory: PathBuf,
    kept: Option<Refusals>,
}

pub struct Downloads {
    places: DownloadPlaces,
    secured: Secured,
    nse: Site<NseLogin>,
    mcx: Site<McxLogin>,
    /// When each file was asked for last, and what came of it.
    asked: HashMap<Key, (Timestamp, Result<(), Fault>)>,
    /// Faults that are in the log already, with a file of each.
    logged: BTreeMap<String, String>,
}

/// A file by its day and name.
type Key = (Option<Date>, String);

fn key(wanted: &Wanted) -> Key {
    (wanted.day, wanted.name.clone())
}

impl<L: Clone + PartialEq> Site<L> {
    fn new(name: &'static str, memory: PathBuf) -> Self {
        let kept = refusals::read(&memory);
        Self { name, login: None, problem: None, sign_ins: SignIns::default(), counted: None, memory, kept }
    }

    /// Looks at the login again, because a person can change it at any time.
    fn read(&mut self, path: &Path, read: impl Fn(&str) -> Result<Option<L>, String>) {
        // before the text, so that a change in between is one for the next start
        let since = std::fs::metadata(path).and_then(|about| about.modified()).ok();
        let since = since.and_then(|time| Timestamp::try_from(time).ok()).unwrap_or_default();
        let text = match std::fs::read_to_string(path) {
            Ok(text) => Ok(text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(format!("cannot be read: {e}")),
        };
        let (login, problem) = match text.and_then(|text| read(&text)) {
            Ok(login) => (login, None),
            Err(problem) => (None, Some(problem)),
        };
        // a file that is empty or half written for a moment holds no other login
        if let Some(login) = &login {
            self.sign_ins = match (&self.counted, &self.kept) {
                (Some((counted, _)), _) if counted == login => std::mem::take(&mut self.sign_ins),
                (None, Some(kept)) if kept.login_since == since => kept.sign_ins.clone(),
                _ => SignIns::default(),
            };
            self.counted = Some((login.clone(), since));
        }
        (self.login, self.problem) = (login, problem);
    }

    /// Keeps refused sign-ins for the next start.
    fn remember(&mut self) {
        let Some((_, since)) = self.counted else { return };
        let refused = Refusals { login_since: since, sign_ins: self.sign_ins.clone() };
        let refused = Some(refused).filter(|r| r.sign_ins != SignIns::Fine);
        if refused == self.kept {
            return;
        }
        if let Err(problem) = refusals::write(&self.memory, refused.as_ref()) {
            tracing::warn!(event = "download.refusal_not_kept", site = self.name, %problem, "a new start would sign in again");
        }
        self.kept = refused;
    }

    /// The login, when it may be used now.
    fn usable(&self, now: Timestamp) -> Option<L> {
        self.login.clone().filter(|_| self.sign_ins.may_try(now))
    }

    fn note(&mut self, signed_in: &Result<(), Fault>, now: Timestamp) {
        match signed_in {
            Ok(()) => self.sign_ins = SignIns::default(),
            Err(Fault::Refused { why, is_wrong }) => self.sign_ins.refused(why.clone(), *is_wrong, now),
            // whether the login is right, nobody has said
            Err(_) => {}
        }
    }

    fn describe(&self) -> Option<(State, String)> {
        let name = self.name;
        if let Some(problem) = &self.problem {
            return Some((State::Failed, format!("the login for {name} cannot be used: {problem}")));
        }
        match (&self.login, &self.sign_ins) {
            (None, _) => Some((State::Ok, format!("no login for {name}, so its files are placed by hand"))),
            (_, SignIns::Fine) => None,
            (_, SignIns::Refused { why, not_before: None, .. }) => {
                let what = "it is not tried again until the login is changed";
                Some((State::Failed, format!("{name} refused the sign-in, {why}: {what}")))
            }
            (_, SignIns::Refused { why, not_before: Some(at), .. }) => {
                let at = ist::from_utc(*at).strftime("%H:%M");
                Some((State::Failed, format!("{name} refused the sign-in, {why}: tried again at {at}")))
            }
        }
    }
}

type Results = Vec<(Key, Result<(), Fault>)>;

impl Downloads {
    pub fn new(places: DownloadPlaces, secured: Secured) -> Self {
        let memory = |of: &str| places.downloads.join(format!(".refused-{of}"));
        Self {
            nse: Site::new("NSE's site for members", memory("nse")),
            mcx: Site::new("MCX's file server", memory("mcx")),
            places,
            secured,
            asked: HashMap::new(),
            logged: BTreeMap::new(),
        }
    }

    /// Fetches everything that is due, and gives what the status page says about it.
    pub async fn step(&mut self, calendar: &Calendar, now: Timestamp) -> io::Result<Check> {
        self.nse.read(&self.places.nse_login, NseLogin::read);
        self.mcx.read(&self.places.mcx_login, McxLogin::read);
        let wanted = self.missing(calendar, now)?;
        let due: Vec<&Wanted> = wanted.iter().filter(|w| self.is_due(w, now)).collect();

        let of = |site: fn(&Source) -> bool| due.iter().copied().filter(|w| site(&w.source)).collect::<Vec<_>>();
        let (nse_login, mcx_login) = (self.nse.usable(now), self.mcx.usable(now));
        let (open, nse, mcx) = tokio::join!(
            self.open_files(of(|s| matches!(s, Source::Web(_)))),
            self.files_of_nse(nse_login, of(|s| matches!(s, Source::NseMembers { .. }))),
            self.files_of_mcx(mcx_login, of(|s| matches!(s, Source::McxMembers { .. }))),
        );
        if let Some(signed_in) = &nse.0 {
            self.nse.note(signed_in, now);
        }
        if let Some(signed_in) = &mcx.0 {
            self.mcx.note(signed_in, now);
        }
        self.nse.remember();
        self.mcx.remember();
        for (key, result) in open.into_iter().chain(nse.1).chain(mcx.1) {
            self.asked.insert(key, (now, result));
        }
        let still: Vec<Key> = wanted.iter().map(key).collect();
        // a list that has come is not wanted any more, and its entry is what says so
        self.asked.retain(|key, _| key.0.is_none() || still.contains(key));
        let missing = self.missing(calendar, now)?;
        self.log(&missing);
        Ok(self.describe(&missing, now))
    }

    /// What can be out by now and is not there.
    fn missing(&self, calendar: &Calendar, now: Timestamp) -> io::Result<Vec<Wanted>> {
        let today = ist::from_utc(now).date();
        let mut out: Vec<Wanted> = lists(today).into_iter().filter(|w| !self.has_come(w, today)).collect();
        for day in days_to_load(calendar, now) {
            let kept = self.kept(day)?;
            out.extend(files(calendar, day).into_iter().filter(|wanted| {
                !kept.iter().any(|(input, kept)| wanted.is_for(*input) && wanted.is_done_with(*kept, now))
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
            let all = folder::list(&root.join(day.to_string()), &recognise)?;
            out.extend(all.into_iter().filter_map(|f| f.input).map(|(input, date)| (input, Kept { date, by_hand })));
        }
        Ok(out)
    }

    fn is_due(&self, wanted: &Wanted, now: Timestamp) -> bool {
        self.asked.get(&key(wanted)).is_none_or(|(at, _)| now.duration_since(*at) >= wanted.every())
    }

    async fn open_files(&self, due: Vec<&Wanted>) -> Results {
        let mut out = Results::new();
        for wanted in due {
            let Source::Web(url) = &wanted.source else { continue };
            let result = self.store(wanted, &wanted.name, async |to| web::fetch(&self.secured, url, to).await).await;
            out.push((key(wanted), result));
        }
        out
    }

    /// Whether the sign-in went well, when there was one, and what became of the files.
    async fn files_of_nse(&self, login: Option<NseLogin>, due: Vec<&Wanted>) -> (Option<Result<(), Fault>>, Results) {
        let Some(login) = login.filter(|_| !due.is_empty()) else { return (None, Results::new()) };
        let session = match nse_members::Session::sign_in(&self.secured, &login).await {
            Ok(session) => session,
            Err(problem) => return (Some(Err(problem.clone())), all_of(&due, &problem)),
        };
        let mut out = Results::new();
        for wanted in due {
            let Source::NseMembers { segment, folder, file } = &wanted.source else { continue };
            let fetch = async |to: &Path| session.fetch(segment, folder, file, to).await;
            out.push((key(wanted), self.store(wanted, &wanted.name, fetch).await));
        }
        session.sign_out().await;
        (Some(Ok(())), out)
    }

    async fn files_of_mcx(&self, login: Option<McxLogin>, due: Vec<&Wanted>) -> (Option<Result<(), Fault>>, Results) {
        let Some(login) = login.filter(|_| !due.is_empty()) else { return (None, Results::new()) };
        let mut session = match mcx_members::Session::sign_in(&self.secured, &login).await {
            Ok(session) => session,
            Err(problem) => return (Some(Err(problem.clone())), all_of(&due, &problem)),
        };
        let mut out = Results::new();
        for wanted in due {
            let result = self.fetch_from_mcx(&mut session, wanted).await;
            // after a break nobody knows whose answer comes next
            let is_broken = matches!(result, Err(Fault::Broken(_)));
            out.push((key(wanted), result));
            if is_broken {
                break;
            }
        }
        session.sign_out().await;
        (Some(Ok(())), out)
    }

    async fn fetch_from_mcx(&self, session: &mut mcx_members::Session<'_>, wanted: &Wanted) -> Result<(), Fault> {
        let Source::McxMembers { folder, file } = &wanted.source else { return Ok(()) };
        if !wanted.has_several() {
            return self.store(wanted, file, async |to| session.fetch(folder, file, to).await).await;
        }
        let names = session.list(folder, file).await?;
        if names.is_empty() {
            return Err(Fault::NotThere("the server has none yet".into()));
        }
        for name in names {
            if !self.folder_of(wanted).join(&name).exists() {
                self.store(wanted, &name, async |to| session.fetch(folder, &name, to).await).await?;
            }
        }
        Ok(())
    }

    fn folder_of(&self, wanted: &Wanted) -> PathBuf {
        match wanted.day {
            Some(day) => self.places.downloads.join(day.to_string()),
            None => self.places.downloads.clone(),
        }
    }

    /// Fetches a file under a name that nobody looks at, and gives it its own when it is what was wanted.
    async fn store(
        &self,
        wanted: &Wanted,
        name: &str,
        fetch: impl AsyncFnOnce(&Path) -> Result<(), Fault>,
    ) -> Result<(), Fault> {
        let folder = self.folder_of(wanted);
        // a server names some of the files
        if name.contains(['/', '\\']) || name.starts_with('.') {
            return Err(Fault::Broken(format!("{name} is no name for a file")));
        }
        let writing = |e: io::Error| Fault::Broken(format!("it cannot be written: {e}"));
        std::fs::create_dir_all(&folder).map_err(writing)?;
        let (part, whole) = (folder.join(format!(".{name}.part")), folder.join(name));
        let result = match fetch(&part).await {
            Ok(()) => look_at(wanted, name, &part),
            Err(problem) => Err(problem),
        };
        let is_new = result.is_ok() && !is_same(&part, &whole);
        if is_new {
            std::fs::rename(&part, &whole).map_err(writing)?;
            tracing::info!(event = "download.stored", file = name, "a file has come");
        } else if let Err(e) = std::fs::remove_file(&part)
            && e.kind() != io::ErrorKind::NotFound
        {
            return Err(writing(e));
        }
        result
    }

    /// The same fault is logged once. That a file is not there yet is none. Gives how many were new.
    fn log(&mut self, missing: &[Wanted]) -> usize {
        let mut faults = BTreeMap::new();
        for wanted in missing {
            if let Some((_, Err(problem @ (Fault::Broken(_) | Fault::Refused { .. })))) = self.asked.get(&key(wanted)) {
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

    fn describe(&self, missing: &[Wanted], now: Timestamp) -> Check {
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
                Some((_, Err(problem @ Fault::Broken(_)))) => Some(problem.to_string()),
                _ => None,
            });
            let why = broken.min().map(|p| format!(", the last fault: {p}")).unwrap_or_default();
            state = state.max(State::Waiting);
            parts.push(format!("{early} not there yet{why}"));
        }
        if parts.is_empty() {
            parts.push("everything that can be out has come".into());
        }
        for problem in self.secured.problems() {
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

fn all_of(due: &[&Wanted], problem: &Fault) -> Results {
    due.iter().map(|w| (key(w), Err(problem.clone()))).collect()
}

/// Whether what has come is the file that was asked for, and whole.
fn look_at(wanted: &Wanted, name: &str, path: &Path) -> Result<(), Fault> {
    let found = folder::look_into(path, name, SystemTime::UNIX_EPOCH, &recognise);
    let dates: Vec<Option<Date>> =
        found.iter().filter_map(|f| f.input).filter(|(input, _)| wanted.is_for(*input)).map(|(_, date)| date).collect();
    if dates.is_empty() {
        let names: Vec<&str> = found.iter().map(|f| &f.name[..]).take(MOST).collect();
        return Err(Fault::Broken(format!("what comes is not this file: {}", names.join(", "))));
    }
    if !dates.iter().any(|date| wanted.takes(*date)) {
        let newest = dates.into_iter().flatten().max().map(in_words).unwrap_or_default();
        return Err(Fault::NotThere(format!("the one that lies there is of {newest}")));
    }
    for file in found.iter().filter(|f| f.input.is_some_and(|(input, _)| wanted.is_for(input))) {
        let bytes = file.read().map_err(|e| Fault::Broken(format!("it cannot be unpacked: {e}")))?;
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Err(Fault::NotThere("it is empty".into()));
        }
        let has_lines = match wanted.input {
            Input::Holidays => readers::holidays::holidays(&bytes).is_ok_and(|l| !l.good.is_empty()),
            Input::CompanyActions => {
                readers::company_actions::company_actions(&bytes).is_ok_and(|l| !l.good.is_empty())
            }
            // the load says what is wrong in the others
            _ => true,
        };
        if !has_lines {
            return Err(Fault::Broken("the site sends something else than the list".into()));
        }
    }
    Ok(())
}

/// A file that has not changed keeps its time, so nothing is loaded again for it.
fn is_same(new: &Path, old: &Path) -> bool {
    let size = |path: &Path| std::fs::metadata(path).map(|m| m.len()).ok();
    size(old).is_some_and(|s| size(new) == Some(s))
        && matches!((std::fs::read(new), std::fs::read(old)), (Ok(new), Ok(old)) if new == old)
}

#[cfg(test)]
mod tests {
    use jiff::SignedDuration;
    use jiff::civil::date;
    use kernel::Segment;
    use reference::{Closure, Holiday};

    use super::*;
    use crate::adapters::download::made_up::{
        Exchanges, Folder, Shows, mcx_login, mcx_login_with, nse_login, nse_login_with,
    };

    const MONDAY: Date = date(2026, 12, 28);
    const TUESDAY: Date = date(2026, 12, 29);
    const CONTRACTS: &str = "nsearchives.nseindia.com/content/fo/NSE_FO_contract_28122026.csv.gz";

    struct Desk {
        exchanges: Exchanges,
        folder: Folder,
        downloads: Downloads,
        calendar: Calendar,
    }

    impl Desk {
        /// Only NSE's futures and options trade, unless `open` says something else.
        async fn new(open: Segment) -> Self {
            let (exchanges, folder) = (Exchanges::open(Shows::Everything).await, Folder::new());
            let closed = Segment::ALL.into_iter().filter(|s| *s != open).flat_map(|segment| {
                [MONDAY, TUESDAY].map(|date| Holiday { segment, date, closure: Closure::Full, occasion: "x".into() })
            });
            let calendar = Calendar::new(closed);
            let downloads = Self::downloads(&exchanges, &folder);
            Self { exchanges, folder, downloads, calendar }
        }

        fn downloads(exchanges: &Exchanges, folder: &Folder) -> Downloads {
            let of = |name: &str| folder.0.join(name);
            let places = DownloadPlaces {
                by_hand: of("by-hand"),
                downloads: of("downloads"),
                nse_login: of("nse"),
                mcx_login: of("mcx"),
            };
            Downloads::new(places, exchanges.secured(&of("certificates")))
        }

        async fn at(&mut self, day: Date, hour: i8, minute: i8) -> Check {
            self.downloads.step(&self.calendar, ist::at(day, hour, minute)).await.unwrap()
        }

        fn has(&self, name: &str) -> bool {
            self.folder.0.join("downloads").join(name).exists()
        }

        fn times(&self, address: &str) -> usize {
            self.exchanges.heard().iter().filter(|h| *h == address).count()
        }

        fn write(&self, name: &str, text: &str) {
            let path = self.folder.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    fn packed(text: &str) -> Vec<u8> {
        use std::io::Write;
        let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        out.write_all(text.as_bytes()).unwrap();
        out.finish().unwrap()
    }

    fn archive(name: &str) -> Vec<u8> {
        use std::io::Write;
        let mut out = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(b"x").unwrap();
        out.finish().unwrap().into_inner()
    }

    #[tokio::test]
    async fn r24_a_file_is_asked_for_again_until_it_is_there_and_then_no_more() {
        let mut desk = Desk::new(Segment::NseFo).await;
        desk.at(MONDAY, 16, 50).await;
        assert_eq!(desk.times(CONTRACTS), 0, "it cannot be out yet");
        desk.at(MONDAY, 17, 0).await;
        assert_eq!(desk.times(CONTRACTS), 1);
        desk.at(MONDAY, 17, 9).await;
        assert_eq!(desk.times(CONTRACTS), 0, "it was asked for nine minutes ago");
        desk.exchanges.publish(CONTRACTS, packed("x"));
        desk.at(MONDAY, 17, 10).await;
        assert_eq!(desk.times(CONTRACTS), 1);
        assert!(desk.has("2026-12-29/NSE_FO_contract_28122026.csv.gz"));
        desk.at(MONDAY, 17, 20).await;
        assert_eq!(desk.times(CONTRACTS), 0);

        // a new start changes nothing
        desk.downloads = Desk::downloads(&desk.exchanges, &desk.folder);
        desk.at(MONDAY, 17, 30).await;
        assert_eq!(desk.times(CONTRACTS), 0);
    }

    #[tokio::test]
    async fn r24_not_published_yet_is_no_fault_until_the_file_is_late() {
        let mut desk = Desk::new(Segment::NseFo).await;
        let check = desk.at(TUESDAY, 8, 20).await;
        assert_eq!(check.state, State::Waiting, "{check:?}");
        assert!(desk.downloads.logged.is_empty());
        let check = desk.at(TUESDAY, 8, 30).await;
        assert_eq!(check.state, State::Warning);
        let late =
            "late: Holidays (holidays-downloaded.json), Company actions (company-actions-downloaded.json), NSE F&O";
        assert!(check.detail.starts_with(late), "{check:?}");
        assert_eq!(check.detail.matches("6 more: the site does not give it (404)").count(), 1, "{check:?}");
        assert!(desk.downloads.logged.is_empty());
    }

    #[tokio::test]
    async fn r24_the_same_fault_is_logged_once() {
        let mut desk = Desk::new(Segment::NseFo).await;
        desk.exchanges.publish_as(CONTRACTS, 503, "", "");
        for minute in [0, 10] {
            desk.at(MONDAY, 17, minute).await;
            let logged: Vec<_> = desk.downloads.logged.keys().cloned().collect();
            assert_eq!(logged, ["the site says 503"]);
        }
        let new = desk.downloads.log(&desk.downloads.missing(&desk.calendar, ist::at(MONDAY, 17, 10)).unwrap());
        assert_eq!(new, 0);
        desk.exchanges.publish(CONTRACTS, packed("x"));
        desk.at(MONDAY, 17, 20).await;
        assert!(desk.downloads.logged.is_empty());
    }

    #[tokio::test]
    async fn r24_a_file_that_is_not_what_was_asked_for_is_not_kept() {
        let mut desk = Desk::new(Segment::NseFo).await;
        let span = "nsearchives.nseindia.com/archives/nsccl/span/nsccl.20261229.i1.zip";
        desk.exchanges.publish(CONTRACTS, "not packed");
        desk.exchanges.publish(span, archive("nsccl.20261228.i01.spn"));
        desk.at(MONDAY, 18, 0).await;
        assert!(
            !desk.has("2026-12-29/NSE_FO_contract_28122026.csv.gz") && !desk.has("2026-12-29/nsccl.20261229.i1.zip")
        );
        let left = std::fs::read_dir(desk.folder.0.join("downloads/2026-12-29")).unwrap().count();
        assert_eq!(left, 0, "no half files");
        desk.exchanges.publish(span, archive("nsccl.20261229.i01.spn"));
        desk.at(MONDAY, 18, 10).await;
        assert!(desk.has("2026-12-29/nsccl.20261229.i1.zip"));
    }

    #[tokio::test]
    async fn r24_contracts_of_bse_are_asked_for_until_the_ones_of_the_day_come() {
        let mut desk = Desk::new(Segment::BseCash).await;
        let place = "www.bseindia.com/downloads/Help/file/SCRIP.zip";
        let stored = desk.folder.0.join("downloads/2026-12-29/SCRIP.zip");
        let time = || std::fs::metadata(&stored).unwrap().modified().unwrap();
        desk.exchanges.publish(place, archive("BSE_EQ_SCRIP_28122026.csv"));
        desk.at(TUESDAY, 6, 0).await;
        let first = time();
        std::thread::sleep(std::time::Duration::from_millis(20));
        desk.at(TUESDAY, 6, 10).await;
        assert_eq!((desk.times(place), time()), (2, first), "the same file again changes nothing");
        desk.exchanges.publish(place, archive("BSE_EQ_SCRIP_29122026.csv"));
        desk.at(TUESDAY, 6, 20).await;
        assert!(time() > first);
        desk.at(TUESDAY, 6, 30).await;
        assert_eq!(desk.times(place), 1);
    }

    #[tokio::test]
    async fn r27_what_a_person_has_placed_is_not_fetched() {
        let mut desk = Desk::new(Segment::NseFo).await;
        desk.write("by-hand/2026-12-29/NSE_FO_contract_28122026.csv", "x");
        desk.at(MONDAY, 17, 0).await;
        assert_eq!(desk.times(CONTRACTS), 0);
    }

    #[tokio::test]
    async fn lists_come_once_a_day_and_keep_their_time_when_nothing_is_new() {
        let mut desk = Desk::new(Segment::NseFo).await;
        let place = "www.nseindia.com/api/holiday-master?type=trading";
        desk.exchanges.publish_as(place, 200, "application/json", "{}");
        desk.at(TUESDAY, 6, 0).await;
        assert!(!desk.has("holidays-downloaded.json"), "it is no list");
        let one = r#"[{"tradingDate":"25-Dec-2026","description":"x"}]"#;
        let list = format!(r#"{{"CM":{one},"FO":{one},"CD":{one},"COM":{one}}}"#);
        desk.exchanges.publish_as(place, 200, "application/json", list);
        desk.exchanges.heard();
        for (hour, asked) in [(7, 1), (12, 0)] {
            desk.at(TUESDAY, hour, 0).await;
            assert_eq!(desk.times(place), asked, "{hour}");
        }
        desk.at(date(2026, 12, 30), 6, 0).await;
        assert_eq!(desk.times(place), 1);
        assert!(desk.has("holidays-downloaded.json"));
    }

    #[tokio::test]
    async fn files_for_members_need_a_login_and_without_one_nobody_is_asked() {
        let mut desk = Desk::new(Segment::NseFo).await;
        let file = "F_AEL_OPT_CONTRACTS_29122026.csv";
        let place = format!(
            "www.connect2nse.com/extranet-api/common/file/download/2.0?segment=FO&folderPath=/Limit%20Files&filename={file}"
        );
        desk.exchanges.publish(&place, "x");
        let check = desk.at(MONDAY, 18, 0).await;
        assert!(
            check.detail.contains("no login for NSE's site for members, so its files are placed by hand"),
            "{check:?}"
        );
        assert!(!desk.exchanges.heard().iter().any(|h| h.contains("extranet")));
        desk.write("nse", &nse_login());
        desk.at(MONDAY, 18, 1).await;
        assert!(desk.has(&format!("2026-12-29/{file}")));
        desk.write("nse", "member code = 1\n");
        let check = desk.at(MONDAY, 18, 2).await;
        assert_eq!(check.state, State::Failed);
        assert!(check.detail.contains("cannot be used: not filled in: login, password, key"), "{check:?}");
    }

    #[tokio::test]
    async fn a_certificate_of_the_desk_that_cannot_be_used_is_named() {
        let mut desk = Desk::new(Segment::Mcx).await;
        desk.write("own/page.crt", "<html>");
        let of = |name: &str| desk.folder.0.join(name);
        desk.write("roots", &desk.exchanges.root());
        desk.downloads.secured = Secured::new(&of("roots"), &of("own"), &of("kept")).unwrap();
        // nothing trades, so nobody is asked
        let sunday = Calendar::new(Segment::ALL.map(|segment| {
            let (closure, occasion) = (Closure::Full, "x".into());
            Holiday { segment, date: MONDAY, closure, occasion }
        }));
        let check = desk.downloads.step(&sunday, ist::at(MONDAY, 5, 0)).await.unwrap();
        assert_eq!(check.state, State::Failed);
        let named = "certificate page.crt: there is no certificate in it, so it is not used";
        assert!(check.detail.contains(named), "{check:?}");
    }

    #[tokio::test]
    async fn r25_a_wrong_login_is_tried_once_until_somebody_changes_it() {
        let mut desk = Desk::new(Segment::NseFo).await;
        let place = "www.connect2nse.com/extranet-api/login/2.0";
        desk.write("nse", &nse_login_with("other"));
        let check = desk.at(MONDAY, 18, 0).await;
        assert_eq!((desk.times(place), check.state), (1, State::Failed));
        assert!(check.detail.contains("it is not tried again until the login is changed"), "{check:?}");
        desk.at(MONDAY, 22, 0).await;
        assert_eq!(desk.times(place), 0);

        // a new start changes nothing, and what is remembered for it does not give the login away
        desk.downloads = Desk::downloads(&desk.exchanges, &desk.folder);
        let check = desk.at(MONDAY, 22, 5).await;
        assert_eq!((desk.times(place), check.state), (0, State::Failed));
        assert!(check.detail.contains("it is not tried again until the login is changed"), "{check:?}");
        for entry in std::fs::read_dir(desk.folder.0.join("downloads")).unwrap() {
            let path = entry.unwrap().path();
            let text = if path.is_file() { std::fs::read_to_string(&path).unwrap() } else { String::new() };
            assert!(!text.contains("other"), "{path:?}: {text}");
        }
        // neither does a file that is empty for a moment
        desk.write("nse", "");
        desk.at(MONDAY, 22, 6).await;
        desk.write("nse", &nse_login_with("other"));
        desk.at(MONDAY, 22, 7).await;
        assert_eq!(desk.times(place), 0);

        desk.write("nse", &nse_login());
        let check = desk.at(MONDAY, 22, 10).await;
        assert_eq!(desk.times(place), 1);
        assert!(!check.detail.contains("refused"), "{check:?}");
    }

    #[tokio::test]
    async fn r25_a_refused_sign_in_at_the_file_server_waits_ten_minutes() {
        // too many sessions, another number, and a server that only goes away
        for refusal in ["530 Too many sessions for this user.", "421 closing", ""] {
            let mut desk = Desk::new(Segment::Mcx).await;
            desk.exchanges.refuses_with(refusal);
            desk.write("mcx", &mcx_login_with("other"));
            for (minute, expected) in [(0, 1), (5, 0), (9, 0), (10, 1), (20, 0)] {
                desk.at(TUESDAY, 7, minute).await;
                assert_eq!(desk.times("USER desk"), expected, "{refusal} {minute}");
            }
            // the wait goes on over a new start
            desk.downloads = Desk::downloads(&desk.exchanges, &desk.folder);
            for (minute, expected) in [(25, 0), (30, 1)] {
                desk.at(TUESDAY, 7, minute).await;
                assert_eq!(desk.times("USER desk"), expected, "{refusal} {minute}");
            }
        }
    }

    #[tokio::test]
    async fn r25_a_login_that_the_file_server_calls_wrong_is_tried_once() {
        let mut desk = Desk::new(Segment::Mcx).await;
        desk.write("mcx", &mcx_login_with("other"));
        for (minute, expected) in [(0, 1), (10, 0), (30, 0)] {
            let check = desk.at(TUESDAY, 7, minute).await;
            assert_eq!(desk.times("USER desk"), expected, "{minute}");
            assert!(check.detail.contains("it is not tried again until the login is changed"), "{check:?}");
        }
    }

    #[tokio::test]
    async fn r25_a_site_that_is_down_has_refused_nobody_and_is_asked_every_ten_minutes() {
        let mut desk = Desk::new(Segment::NseFo).await;
        let place = "www.connect2nse.com/extranet-api/login/2.0";
        desk.exchanges.publish_as(place, 503, "text/html", "<html>");
        desk.write("nse", &nse_login());
        for minute in [0, 10, 20, 30] {
            let check = desk.at(MONDAY, 18, minute).await;
            assert_eq!(desk.times(place), 1, "{minute}");
            assert!(!check.detail.contains("refused"), "{check:?}");
        }
    }

    #[tokio::test]
    async fn r24_every_edition_of_mcx_comes_as_soon_as_it_is_out_and_only_once() {
        let mut desk = Desk::new(Segment::Mcx).await;
        desk.write("mcx", &mcx_login());
        let edition = |name: &str| format!("Common/RPFFile/MCXRPF-20261229-{name}-i.spn");
        desk.exchanges.publish(&edition("0930-01"), "x");
        desk.at(TUESDAY, 9, 40).await;
        desk.exchanges.publish(&edition("1130-02"), "x");
        desk.exchanges.heard();
        let start = ist::at(TUESDAY, 11, 40);
        desk.downloads.step(&desk.calendar, start).await.unwrap();
        let heard = desk.exchanges.heard();
        assert!(heard.contains(&format!("RETR {}", edition("1130-02"))), "{heard:?}");
        assert!(!heard.contains(&format!("RETR {}", edition("0930-01"))), "{heard:?}");
        desk.downloads.step(&desk.calendar, start + SignedDuration::from_mins(5)).await.unwrap();
        assert!(!desk.exchanges.heard().iter().any(|h| h.contains("RETR Common/RPFFile")));
        assert!(desk.has("2026-12-29/MCXRPF-20261229-0930-01-i.spn"));
    }
}
