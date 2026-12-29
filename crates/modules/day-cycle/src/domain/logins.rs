//! How the desk's logins at the exchanges are written down, and when a sign-in may be tried again.

use std::fmt;

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

/// For NSE's site for its members.
#[derive(Clone, PartialEq, Eq)]
pub struct NseLogin {
    pub member: String,
    pub login: String,
    pub password: String,
    /// The key that NSE sends by e-mail when a member registers for its interface.
    pub key: String,
}

/// For MCX's file server.
#[derive(Clone, PartialEq, Eq)]
pub struct McxLogin {
    pub server: String,
    pub user: String,
    pub password: String,
}

impl NseLogin {
    /// `None` while nobody has filled in anything.
    pub fn read(text: &str) -> Result<Option<Self>, String> {
        let Some([member, login, password, key]) = fields(text, ["member code", "login", "password", "key"])? else {
            return Ok(None);
        };
        Ok(Some(Self { member, login, password, key }))
    }
}

impl McxLogin {
    /// `None` while nobody has filled in anything.
    pub fn read(text: &str) -> Result<Option<Self>, String> {
        let Some([server, user, password]) = fields(text, ["server", "user", "password"])? else { return Ok(None) };
        Ok(Some(Self { server, user, password }))
    }
}

// a login that stands in a message or a log entry by accident must not give anything away
impl fmt::Debug for NseLogin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NseLogin")
    }
}

impl fmt::Debug for McxLogin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("McxLogin")
    }
}

/// What the other side says, with a sign in the place of each part of a login. Large and small letters are the same.
pub fn without(text: &str, parts: &[String]) -> String {
    let mut out = text.to_string();
    for part in parts.iter().filter(|p| !p.is_empty()) {
        let (small, part) = (out.to_ascii_lowercase(), part.to_ascii_lowercase());
        let mut from = 0;
        let mut kept = String::new();
        for (at, _) in small.match_indices(&part) {
            kept.push_str(&out[from..at]);
            kept.push('…');
            from = at + part.len();
        }
        kept.push_str(&out[from..]);
        out = kept;
    }
    out
}

/// Lines of the form `name = value`. Messages name a line by its number, because it can hold a password.
fn fields<const N: usize>(text: &str, names: [&str; N]) -> Result<Option<[String; N]>, String> {
    let mut out = [const { String::new() }; N];
    for (at, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let known = line.split_once('=').and_then(|(name, value)| {
            let name = name.trim();
            Some((names.iter().position(|n| n.eq_ignore_ascii_case(name))?, value.trim()))
        });
        let Some((field, value)) = known else {
            return Err(format!("line {} is none of: {}", at + 1, names.map(|n| format!("{n} = …")).join(", ")));
        };
        out[field] = value.to_string();
    }
    let missing: Vec<&str> = names.into_iter().zip(&out).filter(|(_, v)| v.is_empty()).map(|(n, _)| n).collect();
    match missing.len() {
        0 => Ok(Some(out)),
        n if n == N => Ok(None),
        _ => Err(format!("not filled in: {}", missing.join(", "))),
    }
}

const FIRST_WAIT: SignedDuration = SignedDuration::from_mins(10);
const LONGEST_WAIT: SignedDuration = SignedDuration::from_hours(6);

/// Keeps count of refused sign-ins. An exchange locks a login after a few of them, and only a person can open it again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignIns {
    #[default]
    Fine,
    Refused {
        why: String,
        wait: SignedDuration,
        /// `None`: not before somebody has changed the login.
        not_before: Option<Timestamp>,
    },
}

/// Refused sign-ins, kept so that a new start of the program does not try a wrong login once more. Anybody can read this,
/// so the time of its file stands for the login, from which nobody can guess a password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusals {
    pub login_since: Timestamp,
    pub sign_ins: SignIns,
}

impl SignIns {
    pub fn may_try(&self, now: Timestamp) -> bool {
        match self {
            Self::Fine => true,
            Self::Refused { not_before, .. } => not_before.is_some_and(|at| now >= at),
        }
    }

    /// `is_wrong` when the other side says that the login itself is wrong, which no waiting cures.
    pub fn refused(&mut self, why: String, is_wrong: bool, now: Timestamp) {
        let wait = match self {
            Self::Fine => FIRST_WAIT,
            Self::Refused { wait, .. } => (*wait * 2).min(LONGEST_WAIT),
        };
        *self = Self::Refused { why, wait, not_before: (!is_wrong).then(|| now + wait) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_is_read_by_name_and_a_password_may_hold_any_sign() {
        let signs = ["a=b", "#c"].concat();
        let text = format!("# from the exchange\nserver = files.example\nUser=U1\npassword = {signs}\n");
        let login = McxLogin::read(&text).unwrap().unwrap();
        assert_eq!((&login.server[..], &login.user[..], &login.password), ("files.example", "U1", &signs));
        assert_eq!(format!("{login:?}"), "McxLogin");
        assert_eq!(McxLogin::read("server =\nuser =\npassword =\n"), Ok(None));
        assert_eq!(NseLogin::read(""), Ok(None));
    }

    #[test]
    fn a_login_that_is_not_complete_is_named_without_what_is_in_it() {
        assert_eq!(McxLogin::read("server = x\nuser = y\n").unwrap_err(), "not filled in: password");
        let problem = NseLogin::read("member code = 1\nsesame open\n").unwrap_err();
        assert!(problem.starts_with("line 2 is none of: member code = …") && !problem.contains("sesame"), "{problem}");
    }

    #[test]
    fn r25_a_refused_sign_in_waits_ten_minutes_and_longer_each_time() {
        let start = Timestamp::UNIX_EPOCH;
        let after = |minutes: i64| start + SignedDuration::from_mins(minutes);
        let mut sign_ins = SignIns::default();
        assert!(sign_ins.may_try(start));
        sign_ins.refused("busy".into(), false, start);
        assert!(!sign_ins.may_try(after(9)) && sign_ins.may_try(after(10)));
        sign_ins.refused("busy".into(), false, after(10));
        assert!(!sign_ins.may_try(after(29)) && sign_ins.may_try(after(30)));
        for _ in 0..10 {
            sign_ins.refused("busy".into(), false, after(30));
        }
        assert!(sign_ins.may_try(after(30 + 6 * 60)));
    }

    #[test]
    fn what_a_server_says_is_told_without_the_login() {
        let login = ["Desk".to_string(), "p.1".to_string(), String::new()];
        assert_eq!(without("User DESK (desk) with P.1 is unknown", &login), "User … (…) with … is unknown");
        assert_eq!(without("Zugriff für ßdesk", &login), "Zugriff für ß…");
        assert_eq!(without("", &login), "");
    }

    #[test]
    fn r25_a_login_that_is_wrong_is_not_tried_again_by_itself() {
        let mut sign_ins = SignIns::default();
        sign_ins.refused("wrong password".into(), true, Timestamp::UNIX_EPOCH);
        assert!(!sign_ins.may_try(Timestamp::MAX));
    }
}
