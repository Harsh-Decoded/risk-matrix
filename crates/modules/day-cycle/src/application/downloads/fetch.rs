//! Fetches the files of one site, one after the other.

use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use jiff::civil::Date;
use reference::{files as readers, in_words};

use super::{Key, MOST, key};
use crate::adapters::download::{Fault, Secured, mcx_members, nse_members, web};
use crate::adapters::folder;
use crate::domain::downloads::{Missing, Source, Wanted};
use crate::domain::input::{Input, recognise};
use crate::domain::logins::{McxLogin, NseLogin};

pub type Results = Vec<(Key, Result<(), Fault>)>;

/// The login that a site wants.
pub enum Login {
    NotNeeded,
    Nse(NseLogin),
    Mcx(McxLogin),
}

/// What became of the files of a site.
pub struct Fetched {
    pub site: String,
    pub login: Login,
    pub signed_in: Result<(), Fault>,
    pub files: Results,
}

pub struct Fetcher {
    /// The folder of our own that the files go into.
    pub downloads: PathBuf,
    pub secured: Secured,
}

impl Fetcher {
    pub async fn fetch(&self, site: String, login: Login, due: Vec<Missing>) -> Fetched {
        let (signed_in, files) = match &login {
            Login::NotNeeded => (Ok(()), self.open_files(&due).await),
            Login::Nse(login) => self.files_of_nse(login, &due).await,
            Login::Mcx(login) => self.files_of_mcx(login, &due).await,
        };
        Fetched { site, login, signed_in, files }
    }

    async fn open_files(&self, due: &[Missing]) -> Results {
        let mut out = Results::new();
        for Missing { wanted, .. } in due {
            let Source::Web(url) = &wanted.source else { continue };
            let result = self.store(wanted, &wanted.name, async |to| web::fetch(&self.secured, url, to).await).await;
            out.push((key(wanted), result));
        }
        out
    }

    async fn files_of_nse(&self, login: &NseLogin, due: &[Missing]) -> (Result<(), Fault>, Results) {
        let session = match nse_members::Session::sign_in(&self.secured, login).await {
            Ok(session) => session,
            Err(problem) => return (Err(problem.clone()), all_of(due, &problem)),
        };
        let mut out = Results::new();
        for Missing { wanted, .. } in due {
            let Source::NseMembers { segment, folder, file } = &wanted.source else { continue };
            let fetch = async |to: &Path| session.fetch(segment, folder, file, to).await;
            out.push((key(wanted), self.store(wanted, &wanted.name, fetch).await));
        }
        session.sign_out().await;
        (Ok(()), out)
    }

    async fn files_of_mcx(&self, login: &McxLogin, due: &[Missing]) -> (Result<(), Fault>, Results) {
        let mut session = match mcx_members::Session::sign_in(&self.secured, login).await {
            Ok(session) => session,
            Err(problem) => return (Err(problem.clone()), all_of(due, &problem)),
        };
        let mut out = Results::new();
        for (at, missing) in due.iter().enumerate() {
            let result = self.fetch_from_mcx(&mut session, missing, &mut out).await;
            let broken = match &result {
                Err(Fault::Broken(why)) => Some(Fault::NotAsked(why.clone())),
                _ => None,
            };
            out.push((key(&missing.wanted), result));
            // after a break nobody knows whose answer comes next
            if let Some(problem) = broken {
                out.extend(all_of(&due[at + 1..], &problem));
                break;
            }
        }
        session.sign_out().await;
        (Ok(()), out)
    }

    /// A file of a pattern at which the connection breaks goes into `broken` by its own name.
    async fn fetch_from_mcx(
        &self,
        session: &mut mcx_members::Session<'_>,
        missing: &Missing,
        broken: &mut Results,
    ) -> Result<(), Fault> {
        let wanted = &missing.wanted;
        let Source::McxMembers { folder, file } = &wanted.source else { return Ok(()) };
        if !wanted.has_several() {
            return self.store(wanted, file, async |to| session.fetch(folder, file, to).await).await;
        }
        let names = session.list(folder, file).await?;
        if names.is_empty() {
            return Err(Fault::NotThere("the server has none yet".into()));
        }
        let mut out = Ok(());
        for name in missing.in_order(names) {
            if missing.has(&name) {
                continue;
            }
            match self.store(wanted, &name, async |to| session.fetch(folder, &name, to).await).await {
                Ok(()) => {}
                // the ones after it can be good all the same
                Err(Fault::NotThere(why)) => out = out.and(Err(Fault::NotThere(format!("{name}: {why}")))),
                Err(Fault::Unusable(why)) => out = out.and(Err(Fault::Unusable(format!("{name}: {why}")))),
                Err(problem) => {
                    let problem = Fault::Broken(format!("{name}: {problem}"));
                    broken.push(((wanted.day, name), Err(problem.clone())));
                    return Err(problem);
                }
            }
        }
        out
    }

    fn folder_of(&self, wanted: &Wanted) -> PathBuf {
        match wanted.day {
            Some(day) => self.downloads.join(day.to_string()),
            None => self.downloads.clone(),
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
            return Err(Fault::Unusable("this is no name for a file".into()));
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
}

fn all_of(due: &[Missing], problem: &Fault) -> Results {
    due.iter().map(|m| (key(&m.wanted), Err(problem.clone()))).collect()
}

/// Whether what has come is the file that was asked for, and whole.
fn look_at(wanted: &Wanted, name: &str, path: &Path) -> Result<(), Fault> {
    let found = folder::look_into(path, name, SystemTime::UNIX_EPOCH, &recognise);
    let dates: Vec<Option<Date>> =
        found.iter().filter_map(|f| f.input).filter(|(input, _)| wanted.is_for(*input)).map(|(_, date)| date).collect();
    if dates.is_empty() {
        let names: Vec<&str> = found.iter().map(|f| &f.name[..]).take(MOST).collect();
        return Err(Fault::Unusable(format!("what comes is not this file: {}", names.join(", "))));
    }
    if !dates.iter().any(|date| wanted.takes(*date)) {
        let newest = dates.into_iter().flatten().max().map(in_words).unwrap_or_default();
        return Err(Fault::NotThere(format!("the one that lies there is of {newest}")));
    }
    for file in found.iter().filter(|f| f.input.is_some_and(|(input, _)| wanted.is_for(input))) {
        let bytes = file.read().map_err(|e| Fault::Unusable(format!("it cannot be unpacked: {e}")))?;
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
            return Err(Fault::Unusable("the site sends something else than the list".into()));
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
