//! Folders that other machines or other containers fill.
//!
//! A share that is not connected is an empty folder to a program, and looks as if nothing had arrived yet. So a share
//! must prove that it is one: its file system has to be a network file system.

use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rmx_kernel::{Check, State};

const EVERY: Duration = Duration::from_secs(15);
/// A share whose computer is switched off can block a read for minutes instead of failing.
const HANGS_AFTER: Duration = Duration::from_secs(45);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// On this server, written by other machines.
    Local,
    /// On another machine, connected by this server.
    Share,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub name: String,
    pub kind: Kind,
}

/// `name=local` or `name=share`, separated by commas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderList(pub Vec<Folder>);

impl FromStr for FolderList {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let mut out: Vec<Folder> = Vec::new();
        for item in text.split(',').map(str::trim).filter(|i| !i.is_empty()) {
            let (name, kind) =
                item.split_once('=').ok_or_else(|| format!("{item:?} is not name=local or name=share"))?;
            let kind = match kind {
                "local" => Kind::Local,
                "share" => Kind::Share,
                _ => return Err(format!("{item:?} is not name=local or name=share")),
            };
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(format!("{name:?} is not a folder name: use letters, digits, - and _"));
            }
            if out.iter().any(|f| f.name == name) {
                return Err(format!("{name:?} is listed twice"));
            }
            out.push(Folder { name: name.to_string(), kind });
        }
        Ok(Self(out))
    }
}

/// The file system type of `path`, from the text of `/proc/self/mountinfo`.
fn file_system<'a>(mountinfo: &'a str, path: &Path) -> Option<&'a str> {
    let mut best: Option<(usize, &str)> = None;
    for line in mountinfo.lines() {
        let Some((left, right)) = line.split_once(" - ") else { continue };
        let Some(point) = left.split(' ').nth(4) else { continue };
        let point = unescape(point);
        let Some(kind) = right.split(' ').next() else { continue };
        // a later line hides an earlier one on the same folder
        if path.starts_with(&point) && best.is_none_or(|(len, _)| point.as_os_str().len() >= len) {
            best = Some((point.as_os_str().len(), kind));
        }
    }
    best.map(|(_, kind)| kind)
}

/// The kernel writes a space in a folder name as `\040`.
fn unescape(point: &str) -> PathBuf {
    PathBuf::from(point.replace("\\040", " "))
}

fn is_network(file_system: &str) -> bool {
    matches!(file_system, "cifs" | "smb3" | "nfs" | "nfs4")
}

fn look(path: &Path, kind: Kind) -> Result<String, String> {
    if kind == Kind::Share {
        let mounts = std::fs::read_to_string("/proc/self/mountinfo").map_err(|e| e.to_string())?;
        if !file_system(&mounts, path).is_some_and(is_network) {
            return Err("the share is not connected on this server".into());
        }
    }
    let files = std::fs::read_dir(path).map_err(|e| words(&e))?.count();
    Ok(format!("readable, {files} entries"))
}

fn words(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "the folder does not exist".into(),
        std::io::ErrorKind::PermissionDenied => "no right to read the folder".into(),
        _ => e.to_string(),
    }
}

struct Look {
    at: Instant,
    result: Result<String, String>,
}

/// Looks at one folder again and again on a thread of its own, so a share that hangs holds up nothing else.
pub struct Watched {
    name: String,
    last: Arc<Mutex<Look>>,
}

impl fmt::Debug for Watched {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Watched").field("name", &self.name).finish_non_exhaustive()
    }
}

impl Watched {
    pub fn start(folder: &Folder, path: PathBuf) -> std::io::Result<Self> {
        let kind = folder.kind;
        let last = Arc::new(Mutex::new(Look { at: Instant::now(), result: Err("not looked at yet".into()) }));
        let out = Self { name: folder.name.clone(), last: Arc::clone(&last) };
        thread::Builder::new().name(format!("folder-{}", folder.name)).spawn(move || {
            loop {
                let result = look(&path, kind);
                *last.lock().expect("no panic while locked") = Look { at: Instant::now(), result };
                thread::sleep(EVERY);
            }
        })?;
        Ok(out)
    }

    pub fn check(&self) -> Check {
        let last = self.last.lock().expect("no panic while locked");
        judge(&self.name, last.at.elapsed(), &last.result)
    }
}

fn judge(name: &str, age: Duration, result: &Result<String, String>) -> Check {
    let name = format!("Folder {name}");
    if age > HANGS_AFTER {
        return Check::new(name, State::Failed, format!("does not answer for {} seconds", age.as_secs()));
    }
    match result {
        Ok(detail) => Check::new(name, State::Ok, detail),
        Err(problem) => Check::new(name, State::Failed, problem),
    }
}

/// A folder this program must be able to write to.
pub fn check_writable(name: &str, folder: &Path) -> Check {
    let probe = folder.join(".write-check");
    match std::fs::write(&probe, b"").and_then(|()| std::fs::remove_file(&probe)) {
        Ok(()) => Check::new(name, State::Ok, "can be written"),
        Err(e) => Check::new(name, State::Failed, format!("cannot be written: {}", words(&e))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOUNTS: &str = "\
22 1 8:1 / / rw - ext4 /dev/sda1 rw
40 22 8:1 /srv/shares /shares ro - ext4 /dev/sda1 rw
41 40 0:50 / /shares/oms-1 ro master:3 - cifs //pc/oms rw
42 40 0:51 / /shares/two\\040words ro - nfs4 nas:/x rw";

    #[test]
    fn a_share_that_is_not_connected_shows_the_servers_own_disk() {
        let of = |p: &str| file_system(MOUNTS, Path::new(p)).unwrap();
        assert!(is_network(of("/shares/oms-1")));
        assert!(is_network(of("/shares/two words/today")));
        assert!(!is_network(of("/shares/oms-2")));
        assert!(!is_network(of("/shares/oms-10")), "a longer name is another folder");
    }

    #[test]
    fn folder_lists_are_read_or_refused() {
        let list: FolderList = "backoffice=local, oms-1=share".parse().unwrap();
        assert_eq!(list.0[1], Folder { name: "oms-1".into(), kind: Kind::Share });
        for bad in ["oms", "oms=cifs", "../etc=local", "a=local,a=share"] {
            assert!(bad.parse::<FolderList>().is_err(), "{bad}");
        }
    }

    #[test]
    fn a_folder_that_hangs_fails_although_its_last_look_was_good() {
        let good = Ok("readable, 3 entries".to_string());
        assert_eq!(judge("oms-1", Duration::from_secs(20), &good).state, State::Ok);
        assert_eq!(judge("oms-1", Duration::from_secs(60), &good).state, State::Failed);
    }
}
