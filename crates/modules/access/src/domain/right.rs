//! What a user may do. The rights of a role are fixed here, so that everybody can read in one place who may do what.

use std::fmt;
use std::str::FromStr;

/// One thing that needs permission. A right exists when a request asks for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Right {
    /// Positions of the clients given to the user.
    SeeOwnPositions,
    /// Everything about every client.
    SeeAllClients,
    /// Limits, funds that are added by hand, and stocks that the desk bans.
    SetLimits,
    AcknowledgeAlerts,
    /// The client list and the broker accounts.
    ManageClients,
    /// The files of the day, and the special trading sessions.
    LoadDays,
    SeeHealth,
    SeeAudit,
    ManageUsers,
    /// Give a saved layout to everybody.
    ShareLayouts,
}

impl Right {
    pub const ALL: [Self; 10] = [
        Self::SeeOwnPositions,
        Self::SeeAllClients,
        Self::SetLimits,
        Self::AcknowledgeAlerts,
        Self::ManageClients,
        Self::LoadDays,
        Self::SeeHealth,
        Self::SeeAudit,
        Self::ManageUsers,
        Self::ShareLayouts,
    ];

    /// The name the screens know it by.
    pub fn code(self) -> &'static str {
        match self {
            Self::SeeOwnPositions => "positions.read.own",
            Self::SeeAllClients => "positions.read.all",
            Self::SetLimits => "limits.write",
            Self::AcknowledgeAlerts => "alerts.acknowledge",
            Self::ManageClients => "clients.manage",
            Self::LoadDays => "days.load",
            Self::SeeHealth => "health.read",
            Self::SeeAudit => "audit.read",
            Self::ManageUsers => "users.manage",
            Self::ShareLayouts => "layouts.publish",
        }
    }

    pub fn in_words(self) -> &'static str {
        match self {
            Self::SeeOwnPositions => "See the positions and alerts of the own clients",
            Self::SeeAllClients => "See positions, limits and alerts of all clients",
            Self::SetLimits => "Set limits, ad hoc funds and bans",
            Self::AcknowledgeAlerts => "Acknowledge alerts",
            Self::ManageClients => "Change the client list and the broker accounts",
            Self::LoadDays => "Load the files of a day and list special trading sessions",
            Self::SeeHealth => "See the state of the system",
            Self::SeeAudit => "Read the audit log",
            Self::ManageUsers => "Manage users and their roles",
            Self::ShareLayouts => "Share saved layouts with everybody",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Admin,
    RiskManager,
    Operations,
    Trader,
}

impl Role {
    pub const ALL: [Self; 4] = [Self::Admin, Self::RiskManager, Self::Operations, Self::Trader];

    pub fn code(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::RiskManager => "risk_manager",
            Self::Operations => "operations",
            Self::Trader => "trader",
        }
    }

    pub fn in_words(self) -> &'static str {
        match self {
            Self::Admin => "Administrator",
            Self::RiskManager => "Risk manager",
            Self::Operations => "Operations",
            Self::Trader => "Trader",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Admin => "Everything, including users",
            Self::RiskManager => "All clients, limits, alerts, and the audit log",
            Self::Operations => "All clients, files of the day, order systems, client list",
            Self::Trader => "Only the clients given to this user, nothing to change",
        }
    }

    pub fn may(self, right: Right) -> bool {
        match self {
            Self::Admin => true,
            Self::RiskManager => !matches!(right, Right::ManageUsers),
            Self::Operations => {
                use Right::{LoadDays, ManageClients, SeeAllClients, SeeHealth, SeeOwnPositions};
                matches!(right, SeeOwnPositions | SeeAllClients | ManageClients | LoadDays | SeeHealth)
            }
            Self::Trader => matches!(right, Right::SeeOwnPositions),
        }
    }

    pub fn rights(self) -> Vec<Right> {
        Right::ALL.into_iter().filter(|right| self.may(*right)).collect()
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.in_words())
    }
}

#[derive(Debug, PartialEq, thiserror::Error)]
#[error("there is no role {0:?}")]
pub struct UnknownRole(String);

impl FromStr for Role {
    type Err = UnknownRole;

    fn from_str(code: &str) -> Result<Self, UnknownRole> {
        Self::ALL.into_iter().find(|role| role.code() == code).ok_or_else(|| UnknownRole(code.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r2_a_trader_sees_only_the_own_clients_and_changes_nothing() {
        assert_eq!(Role::Trader.rights(), [Right::SeeOwnPositions]);
        for role in [Role::Admin, Role::RiskManager, Role::Operations] {
            assert!(role.may(Right::SeeAllClients), "{role}");
        }
    }

    #[test]
    fn only_administrators_manage_users() {
        assert_eq!(Role::ALL.map(|role| role.may(Right::ManageUsers)), [true, false, false, false]);
        assert_eq!(Role::Admin.rights(), Right::ALL);
    }

    #[test]
    fn everybody_but_a_trader_looks_after_the_client_list() {
        assert_eq!(Role::ALL.map(|role| role.may(Right::ManageClients)), [true, true, true, false]);
    }

    #[test]
    fn a_role_is_read_back_from_its_code() {
        for role in Role::ALL {
            assert_eq!(role.code().parse(), Ok(role));
        }
        assert!("root".parse::<Role>().is_err());
    }
}
