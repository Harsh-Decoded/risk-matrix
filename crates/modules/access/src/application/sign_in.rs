//! Signing in and out.

use std::sync::{Arc, PoisonError};

use jiff::Timestamp;
use serde_json::json;

use super::Access;
use crate::adapters::secrets::Token;
use crate::adapters::{audit, sessions, users};
use crate::domain::audit::{Action, Doer, Entry};
use crate::domain::user::Person;
use crate::domain::{attempts, rules, session};

#[derive(Debug, thiserror::Error)]
pub enum SignInProblem {
    /// The same words for an unknown name, so nobody learns which names exist.
    #[error("The user name or the password is wrong.")]
    Wrong,
    #[error("Too many tries from this computer. Wait a minute.")]
    TooMany,
    #[error("This user is locked after too many wrong passwords. An administrator can unlock it.")]
    Locked { until: Timestamp },
    #[error("This user is disabled. Ask an administrator.")]
    Disabled,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error("no random number for the session: {0}")]
    Random(#[from] getrandom::Error),
}

impl Access {
    /// The number for the browser's cookie, and who it belongs to. `doer` says where the try comes from.
    pub async fn sign_in(
        &self,
        name: &str,
        password: String,
        doer: Doer,
        now: Timestamp,
    ) -> Result<(Token, Arc<Person>), SignInProblem> {
        if let Some(address) = doer.address
            && !self.tries.lock().unwrap_or_else(PoisonError::into_inner).one_more(address, now)
        {
            tracing::warn!(event = "session.too_many_tries", %address, "too many tries to sign in from one address");
            return Err(SignInProblem::TooMany);
        }
        let name = rules::user_name(name).ok();
        let stored = match &name {
            Some(name) => users::credentials(&mut *self.db.acquire().await?, name).await?,
            None => None,
        };
        let checked = stored.map(|user| user.password_hash);
        let is_right = self.check(password, checked.clone()).await;

        // the password was checked without holding the user, so look again at what it is now
        let mut tx = self.db.begin().await?;
        let user = match &name {
            Some(name) => users::credentials(&mut tx, name).await?,
            None => None,
        };
        let (Some(name), Some(user)) = (name, user) else {
            // not the name that was typed: people type their password into the wrong field
            audit::record(&mut tx, &doer, Entry::new(Action::SignInFailed, "a name that no user has")).await?;
            tx.commit().await?;
            return Err(SignInProblem::Wrong);
        };
        let is_right = is_right && checked.as_ref() == Some(&user.password_hash);
        let doer = Doer { user: Some(name.clone()), ..doer };

        if let Some(until) = user.locked_until()?.filter(|until| attempts::is_locked(Some(*until), now)) {
            audit::record(&mut tx, &doer, Entry::new(Action::SignInWhileLocked, name)).await?;
            tx.commit().await?;
            return Err(if is_right { SignInProblem::Locked { until } } else { SignInProblem::Wrong });
        }
        if user.is_disabled {
            audit::record(&mut tx, &doer, Entry::new(Action::SignInWhileDisabled, name)).await?;
            tx.commit().await?;
            return Err(if is_right { SignInProblem::Disabled } else { SignInProblem::Wrong });
        }
        if !is_right {
            let (wrong, locked_until) = attempts::after_wrong_password(user.wrong_passwords, now);
            users::count_wrong_password(&mut tx, user.id, wrong, locked_until).await?;
            let mut entry = Entry::new(Action::SignInFailed, name);
            if let Some(until) = locked_until {
                entry = entry.now_is(json!({ "locked_until": until.to_string() }));
            }
            audit::record(&mut tx, &doer, entry).await?;
            tx.commit().await?;
            return Err(SignInProblem::Wrong);
        }

        let token = Token::random()?;
        users::note_sign_in(&mut tx, user.id, now).await?;
        sessions::forget_ended(&mut tx, session::unused_since(now), now).await?;
        sessions::start(&mut tx, &token.hash(), user.id, now, session::last_end(now)).await?;
        audit::record(&mut tx, &doer, Entry::new(Action::SignedIn, name)).await?;
        tx.commit().await?;
        let person = self.who(&token, now).await?.ok_or(SignInProblem::Wrong)?;
        Ok((token, person))
    }

    pub async fn sign_out(&self, token: &Token, person: &Person, doer: &Doer) -> Result<(), sqlx::Error> {
        let mut tx = self.db.begin().await?;
        sessions::end(&mut tx, &token.hash()).await?;
        audit::record(&mut tx, doer, Entry::new(Action::SignedOut, &person.name)).await?;
        tx.commit().await?;
        // the other windows of the same browser have the same session
        self.tell_changed(person.id);
        Ok(())
    }
}
