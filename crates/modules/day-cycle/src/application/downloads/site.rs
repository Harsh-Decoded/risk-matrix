//! A site that wants a login: what is in the login's file, and how the sign-ins went.

use std::io;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use kernel::{State, ist};

use crate::adapters::download::Fault;
use crate::adapters::refusals;
use crate::domain::logins::{Refusals, SignIns};

/// One of the sites on which only members can get files.
#[derive(Debug)]
pub struct Site<L> {
    /// How people call it.
    name: &'static str,
    pub login: Option<L>,
    /// Why there is no login.
    problem: Option<String>,
    sign_ins: SignIns,
    /// The login that these are counted for, and since when its file is as it is.
    counted: Option<(L, Timestamp)>,
    /// Where they are kept for the next start, and what is kept there.
    memory: PathBuf,
    kept: Option<Refusals>,
}

impl<L: Clone + PartialEq> Site<L> {
    pub fn new(name: &'static str, memory: PathBuf) -> Self {
        let kept = refusals::read(&memory);
        Self { name, login: None, problem: None, sign_ins: SignIns::default(), counted: None, memory, kept }
    }

    /// Looks at the login again, because a person can change it at any time.
    pub fn read(&mut self, path: &Path, read: impl Fn(&str) -> Result<Option<L>, String>) {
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
    pub fn remember(&mut self) {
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
    pub fn usable(&self, now: Timestamp) -> Option<L> {
        self.login.clone().filter(|_| self.sign_ins.may_try(now))
    }

    /// `with` is the login that the site has seen. A person can have written another one since.
    pub fn note(&mut self, with: &L, signed_in: &Result<(), Fault>, now: Timestamp) {
        if self.counted.as_ref().is_none_or(|(counted, _)| counted != with) {
            return;
        }
        match signed_in {
            Ok(()) => self.sign_ins = SignIns::default(),
            Err(Fault::Refused { why, is_wrong }) => self.sign_ins.refused(why.clone(), *is_wrong, now),
            // whether the login is right, nobody has said
            Err(_) => {}
        }
    }

    pub fn describe(&self) -> Option<(State, String)> {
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
