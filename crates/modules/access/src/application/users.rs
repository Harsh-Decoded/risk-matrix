//! What administrators do: add users and change them.

use jiff::Timestamp;
use serde_json::json;
use sqlx::PgConnection;

use super::{Access, Problem};
use crate::adapters::{audit, sessions, users};
use crate::domain::audit::{Action, Doer, Entry};
use crate::domain::right::Role;
use crate::domain::user::{Person, User, UserChange};
use crate::domain::{rules, session};

pub struct NewUser {
    pub name: String,
    pub display_name: String,
    pub role: Role,
    pub password: String,
}

impl Access {
    pub async fn users(&self, now: Timestamp) -> Result<Vec<User>, sqlx::Error> {
        users::all(&mut *self.db.acquire().await?, session::unused_since(now), now).await
    }

    pub async fn clients_of(&self, user: i32) -> Result<Vec<String>, sqlx::Error> {
        users::clients(&mut *self.db.acquire().await?, user).await
    }

    pub async fn add_user(&self, new: NewUser, doer: &Doer) -> Result<i32, Problem> {
        let name = rules::user_name(&new.name)?;
        let display_name = rules::display_name(&new.display_name)?;
        rules::password(&new.password)?;
        let password_hash = self.hash(new.password).await?;
        let row =
            users::NewRow { name: &name, display_name: &display_name, role: new.role, password_hash: &password_hash };
        let mut tx = self.db.begin().await?;
        let id = users::add(&mut tx, row).await?;
        let id = id.ok_or_else(|| rules::refused("username", format!("There is already a user {name}.")))?;
        let after = json!({ "name": display_name, "role": new.role.in_words() });
        audit::record(&mut tx, doer, Entry::new(Action::UserAdded, name).now_is(after)).await?;
        tx.commit().await?;
        Ok(id)
    }

    /// For the command on the server: makes an administrator, or lets an existing user in again as one.
    pub async fn make_admin(&self, name: &str, password: String, now: Timestamp) -> Result<(), Problem> {
        let name = rules::user_name(name)?;
        let on_the_server = Doer::default();
        let Some(user) = self.users(now).await?.into_iter().find(|user| user.name == name) else {
            let new = NewUser { display_name: name.clone(), name, role: Role::Admin, password };
            return self.add_user(new, &on_the_server).await.map(|_| ());
        };
        let mut version = user.version;
        for change in [UserChange::Password(password), UserChange::Role(Role::Admin), UserChange::Enable] {
            version = self.change_user(None, user.id, version, change, &on_the_server, now).await?;
        }
        Ok(())
    }

    /// `by` is the person who asks, and `seen` the version of the user they had on their screen. The answer is the new
    /// version.
    pub async fn change_user(
        &self,
        by: Option<&Person>,
        id: i32,
        seen: i32,
        change: UserChange,
        doer: &Doer,
        now: Timestamp,
    ) -> Result<i32, Problem> {
        if by.is_some_and(|person| person.id == id)
            && let Some(why) = change.refused_on_self()
        {
            return Err(Problem::NotAllowed(why));
        }
        let change = checked(change)?;
        let password_hash = match &change {
            UserChange::Password(password) => Some(self.hash(password.clone()).await?),
            _ => None,
        };
        let mut tx = self.db.begin().await?;
        let user = users::hold(&mut tx, id, session::unused_since(now), now).await?;
        let user = user.ok_or(Problem::NotThere("This user"))?;
        if user.version != seen {
            return Err(Problem::ChangedMeanwhile);
        }
        let Some(entry) = apply(&mut tx, &user, &change, password_hash.as_deref(), now).await? else {
            return Ok(user.version);
        };
        if change.ends_sessions() {
            sessions::end_all_of(&mut tx, id).await?;
        }
        audit::record(&mut tx, doer, entry).await?;
        let version = users::version(&mut tx, id).await?;
        tx.commit().await?;
        self.tell_changed(id);
        Ok(version)
    }
}

fn checked(change: UserChange) -> Result<UserChange, Problem> {
    Ok(match change {
        UserChange::DisplayName(typed) => UserChange::DisplayName(rules::display_name(&typed)?),
        UserChange::Clients(typed) => UserChange::Clients(rules::client_codes(&typed)?),
        UserChange::Password(typed) => {
            rules::password(&typed)?;
            UserChange::Password(typed)
        }
        other => other,
    })
}

/// Makes the change and gives its entry for the audit record, or `None` if the user is like that already.
async fn apply(
    db: &mut PgConnection,
    user: &User,
    change: &UserChange,
    password_hash: Option<&str>,
    now: Timestamp,
) -> Result<Option<Entry>, sqlx::Error> {
    let entry = |action| Entry::new(action, &user.name);
    let entry = match change {
        UserChange::DisplayName(name) if *name != user.display_name => {
            users::rename(db, user.id, name).await?;
            entry(Action::UserRenamed).change(json!({ "name": user.display_name }), json!({ "name": name }))
        }
        UserChange::Role(role) if *role != user.role => {
            users::set_role(db, user.id, *role).await?;
            let words = |role: Role| json!({ "role": role.in_words() });
            entry(Action::RoleChanged).change(words(user.role), words(*role))
        }
        UserChange::Password(_) => {
            users::set_password(db, user.id, password_hash.unwrap_or_default()).await?;
            entry(Action::PasswordSet)
        }
        UserChange::Clients(codes) => {
            let before = users::clients(db, user.id).await?;
            if before == *codes {
                return Ok(None);
            }
            users::set_clients(db, user.id, codes).await?;
            entry(Action::ClientsChanged).change(json!({ "clients": before }), json!({ "clients": codes }))
        }
        UserChange::Disable if !user.is_disabled => {
            users::set_disabled(db, user.id, true).await?;
            entry(Action::UserDisabled)
        }
        UserChange::Enable if user.is_disabled => {
            users::set_disabled(db, user.id, false).await?;
            entry(Action::UserEnabled)
        }
        UserChange::Unlock if user.is_locked(now) => {
            users::unlock(db, user.id).await?;
            entry(Action::UserUnlocked)
        }
        UserChange::SignOut if user.sessions > 0 => entry(Action::UserSignedOut),
        _ => return Ok(None),
    };
    Ok(Some(entry))
}
