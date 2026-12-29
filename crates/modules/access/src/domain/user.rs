//! Users, and what an administrator may not do to the own user.

use jiff::Timestamp;

use super::attempts;
use super::right::{Right, Role};

/// A user as the page of users shows them.
#[derive(Clone, Debug, PartialEq)]
pub struct User {
    pub id: i32,
    pub name: String,
    pub display_name: String,
    pub role: Role,
    pub is_disabled: bool,
    pub locked_until: Option<Timestamp>,
    pub signed_in_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub clients: i64,
    pub sessions: i64,
    pub version: i32,
}

impl User {
    pub fn is_locked(&self, now: Timestamp) -> bool {
        attempts::is_locked(self.locked_until, now)
    }
}

/// Who asks: the user of a session, with everything a request needs to know.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub id: i32,
    pub name: String,
    pub display_name: String,
    pub role: Role,
    /// Codes of the clients given to the user, sorted.
    pub clients: Vec<String>,
}

impl Person {
    pub fn may(&self, right: Right) -> bool {
        self.role.may(right)
    }

    pub fn may_see(&self, client: &str) -> bool {
        self.may(Right::SeeAllClients) || self.clients.binary_search_by(|own| own.as_str().cmp(client)).is_ok()
    }
}

/// What an administrator changes about a user.
#[derive(Clone, Debug, PartialEq)]
pub enum UserChange {
    DisplayName(String),
    Role(Role),
    Password(String),
    Clients(Vec<String>),
    Disable,
    Enable,
    Unlock,
    SignOut,
}

impl UserChange {
    /// New rights apply at once, and who should not be in any more is out at once.
    pub fn ends_sessions(&self) -> bool {
        matches!(self, Self::Role(_) | Self::Password(_) | Self::Disable | Self::SignOut)
    }

    /// Why somebody may not do this to the own user. It would lock out the last administrator.
    pub fn refused_on_self(&self) -> Option<&'static str> {
        match self {
            Self::Role(role) if *role != Role::Admin => Some("You cannot take the administrator role from yourself."),
            Self::Disable => Some("You cannot disable yourself."),
            Self::SignOut => Some("Use Sign out in the menu to end your own session."),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(role: Role, clients: &[&str]) -> Person {
        let clients = clients.iter().map(|code| code.to_string()).collect();
        Person { id: 1, name: "user".into(), display_name: "User".into(), role, clients }
    }

    #[test]
    fn r2_a_trader_sees_the_clients_given_to_them_and_no_others() {
        let trader = person(Role::Trader, &["C001", "C003"]);
        assert!(trader.may_see("C001") && trader.may_see("C003"));
        assert!(!trader.may_see("C002") && !trader.may_see("C00") && !trader.may_see(""));
        assert!(person(Role::Operations, &[]).may_see("C002"));
    }

    #[test]
    fn r4_administrators_cannot_shut_themselves_out() {
        for refused in [UserChange::Role(Role::Trader), UserChange::Disable, UserChange::SignOut] {
            assert!(refused.refused_on_self().is_some(), "{refused:?}");
        }
        for fine in [UserChange::Role(Role::Admin), UserChange::Password(String::new()), UserChange::Unlock] {
            assert_eq!(fine.refused_on_self(), None);
        }
    }

    #[test]
    fn s8_what_changes_rights_or_the_password_ends_the_sessions() {
        let ends = [
            UserChange::Role(Role::Trader),
            UserChange::Password(String::new()),
            UserChange::Disable,
            UserChange::SignOut,
        ];
        assert!(ends.iter().all(UserChange::ends_sessions));
        let stays = [UserChange::DisplayName(String::new()), UserChange::Enable, UserChange::Unlock];
        assert!(!stays.iter().any(UserChange::ends_sessions));
    }
}
