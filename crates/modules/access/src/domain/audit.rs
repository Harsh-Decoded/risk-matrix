//! What the audit record knows about a change.

use std::net::IpAddr;

use jiff::Timestamp;
use serde_json::Value;

/// Everything that is written down. The codes stand in the record for years, so one that exists never changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    SignedIn,
    SignInFailed,
    SignInWhileLocked,
    SignInWhileDisabled,
    SignedOut,
    UserAdded,
    UserRenamed,
    RoleChanged,
    PasswordSet,
    ClientsChanged,
    UserDisabled,
    UserEnabled,
    UserUnlocked,
    UserSignedOut,
    LayoutShared,
    SharedLayoutChanged,
    SharedLayoutDeleted,
    Exported,
    LimitsSet,
    LimitsRemoved,
    AdHocFundsSet,
    AlertsAcknowledged,
    ClientSaved,
    BrokerAccountSaved,
    ClientListLoaded,
    IndexLimitsSet,
    IndexLimitsRemoved,
    RuleSet,
    RuleRemoved,
    ScenarioSet,
    ScenarioRemoved,
    StockBanned,
    StockBanRemoved,
    LoadAsked,
    DoubtfulLoadAsked,
    OwnOpeningAsked,
    SpecialSessionSet,
    SpecialSessionRemoved,
}

impl Action {
    pub const ALL: [Self; 38] = [
        Self::SignedIn,
        Self::SignInFailed,
        Self::SignInWhileLocked,
        Self::SignInWhileDisabled,
        Self::SignedOut,
        Self::UserAdded,
        Self::UserRenamed,
        Self::RoleChanged,
        Self::PasswordSet,
        Self::ClientsChanged,
        Self::UserDisabled,
        Self::UserEnabled,
        Self::UserUnlocked,
        Self::UserSignedOut,
        Self::LayoutShared,
        Self::SharedLayoutChanged,
        Self::SharedLayoutDeleted,
        Self::Exported,
        Self::LimitsSet,
        Self::LimitsRemoved,
        Self::AdHocFundsSet,
        Self::AlertsAcknowledged,
        Self::ClientSaved,
        Self::BrokerAccountSaved,
        Self::ClientListLoaded,
        Self::IndexLimitsSet,
        Self::IndexLimitsRemoved,
        Self::RuleSet,
        Self::RuleRemoved,
        Self::ScenarioSet,
        Self::ScenarioRemoved,
        Self::StockBanned,
        Self::StockBanRemoved,
        Self::LoadAsked,
        Self::DoubtfulLoadAsked,
        Self::OwnOpeningAsked,
        Self::SpecialSessionSet,
        Self::SpecialSessionRemoved,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::SignedIn => "session.started",
            Self::SignInFailed => "session.refused",
            Self::SignInWhileLocked => "session.refused_locked",
            Self::SignInWhileDisabled => "session.refused_disabled",
            Self::SignedOut => "session.ended",
            Self::UserAdded => "user.added",
            Self::UserRenamed => "user.renamed",
            Self::RoleChanged => "user.role_changed",
            Self::PasswordSet => "user.password_set",
            Self::ClientsChanged => "user.clients_changed",
            Self::UserDisabled => "user.disabled",
            Self::UserEnabled => "user.enabled",
            Self::UserUnlocked => "user.unlocked",
            Self::UserSignedOut => "user.signed_out",
            Self::LayoutShared => "layout.shared",
            Self::SharedLayoutChanged => "layout.changed",
            Self::SharedLayoutDeleted => "layout.deleted",
            Self::Exported => "table.exported",
            Self::LimitsSet => "limits.set",
            Self::LimitsRemoved => "limits.removed",
            Self::AdHocFundsSet => "funds.ad_hoc_set",
            Self::AlertsAcknowledged => "alerts.acknowledged",
            Self::ClientSaved => "clients.saved",
            Self::BrokerAccountSaved => "clients.account_saved",
            Self::ClientListLoaded => "clients.list_loaded",
            Self::IndexLimitsSet => "index_limits.set",
            Self::IndexLimitsRemoved => "index_limits.removed",
            Self::RuleSet => "rules.set",
            Self::RuleRemoved => "rules.removed",
            Self::ScenarioSet => "scenarios.set",
            Self::ScenarioRemoved => "scenarios.removed",
            Self::StockBanned => "bans.added",
            Self::StockBanRemoved => "bans.removed",
            Self::LoadAsked => "days.load_asked",
            Self::DoubtfulLoadAsked => "days.doubtful_load_asked",
            Self::OwnOpeningAsked => "days.own_opening_asked",
            Self::SpecialSessionSet => "days.session_set",
            Self::SpecialSessionRemoved => "days.session_removed",
        }
    }

    pub fn in_words(self) -> &'static str {
        match self {
            Self::SignedIn => "Signed in",
            Self::SignInFailed => "Sign-in failed",
            Self::SignInWhileLocked => "Sign-in failed, user is locked",
            Self::SignInWhileDisabled => "Sign-in failed, user is disabled",
            Self::SignedOut => "Signed out",
            Self::UserAdded => "User added",
            Self::UserRenamed => "User renamed",
            Self::RoleChanged => "Role changed",
            Self::PasswordSet => "New password set",
            Self::ClientsChanged => "Clients of a user changed",
            Self::UserDisabled => "User disabled",
            Self::UserEnabled => "User enabled",
            Self::UserUnlocked => "User unlocked",
            Self::UserSignedOut => "User signed out by an administrator",
            Self::LayoutShared => "Layout shared",
            Self::SharedLayoutChanged => "Shared layout changed",
            Self::SharedLayoutDeleted => "Shared layout deleted",
            Self::Exported => "Table exported",
            Self::LimitsSet => "Limits set",
            Self::LimitsRemoved => "Limits removed",
            Self::AdHocFundsSet => "Ad hoc funds changed",
            Self::AlertsAcknowledged => "Alerts acknowledged",
            Self::ClientSaved => "Client saved",
            Self::BrokerAccountSaved => "Broker account saved",
            Self::ClientListLoaded => "List of clients loaded",
            Self::IndexLimitsSet => "Limits on index options set",
            Self::IndexLimitsRemoved => "Limits on index options removed",
            Self::RuleSet => "Rule set",
            Self::RuleRemoved => "Rule removed",
            Self::ScenarioSet => "Scenario set",
            Self::ScenarioRemoved => "Scenario removed",
            Self::StockBanned => "Stock banned by the desk",
            Self::StockBanRemoved => "Ban of the desk removed",
            Self::LoadAsked => "Load of a day asked for",
            Self::DoubtfulLoadAsked => "Load asked for with doubtful files",
            Self::OwnOpeningAsked => "Opening from our own positions asked for",
            Self::SpecialSessionSet => "Special session set",
            Self::SpecialSessionRemoved => "Special session removed",
        }
    }

    /// The words for a code in the record, also for one that this version of the program does not know.
    pub fn words_of(code: &str) -> &str {
        match Self::ALL.into_iter().find(|action| action.code() == code) {
            Some(action) => action.in_words(),
            None => code,
        }
    }
}

/// Who did it and from where.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doer {
    pub user: Option<String>,
    pub address: Option<IpAddr>,
    pub trace_id: Option<String>,
}

pub struct Entry {
    pub action: Action,
    pub subject: String,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

impl Entry {
    pub fn new(action: Action, subject: impl Into<String>) -> Self {
        Self { action, subject: subject.into(), before: None, after: None }
    }

    pub fn change(self, before: Value, after: Value) -> Self {
        Self { before: Some(before), after: Some(after), ..self }
    }

    pub fn now_is(self, after: Value) -> Self {
        Self { after: Some(after), ..self }
    }

    pub fn was(self, before: Value) -> Self {
        Self { before: Some(before), ..self }
    }
}

/// An entry as it is read back.
#[derive(Clone, Debug, PartialEq)]
pub struct Recorded {
    pub id: i64,
    pub at: Timestamp,
    pub user: Option<String>,
    pub address: Option<String>,
    pub action: String,
    pub subject: String,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub trace_id: Option<String>,
}

/// Which entries somebody wants to read, newest first. Empty means all.
#[derive(Clone, Debug, Default)]
pub struct Wanted {
    pub user: Option<String>,
    /// The code of an action, or its first part with a dot, such as `user.`, for all of that kind.
    pub action: Option<String>,
    pub from: Option<Timestamp>,
    pub until: Option<Timestamp>,
    /// Only entries older than this one.
    pub before_id: Option<i64>,
    pub limit: i64,
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_action_has_its_own_code_and_its_own_words() {
        assert_eq!(Action::ALL.map(Action::code).iter().collect::<HashSet<_>>().len(), Action::ALL.len());
        assert_eq!(Action::ALL.map(Action::in_words).iter().collect::<HashSet<_>>().len(), Action::ALL.len());
        assert!(Action::ALL.iter().all(|action| action.code().split_once('.').is_some()));
    }

    #[test]
    fn an_action_of_an_older_version_can_still_be_read() {
        assert_eq!(Action::words_of("user.added"), "User added");
        assert_eq!(Action::words_of("limit.imported"), "limit.imported");
    }
}
