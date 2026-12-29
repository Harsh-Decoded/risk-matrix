//! Reference module: which days a segment trades on, which contracts exist, what they closed at, and who the clients
//! are.
//!
//! The functions that store take a connection with an open transaction, so that the caller can store its own record of
//! a file in the same step.

mod adapters;
mod domain;

pub use adapters::*;
pub use domain::by_hand::{Fault, fault};
pub use domain::calendar::{Calendar, Closure, Holiday, SpecialSession};
pub use domain::client::{BrokerAccount, Client, ClientStatus, Pan, TradeId};
pub use domain::closing::{ClosingLine, ClosingPrices, IndexLine};
pub use domain::company_action::{CompanyAction, Meaning, Ratio, Rights};
pub use domain::contract::{ContractLine, Identity, RUPEE, Side, Terms, UnderlyingKind, UnderlyingName, quoted_in};
pub use domain::contract_changes::{ContractChanges, Now};
pub use domain::entered_sessions::{SessionChange, SessionLine};
pub use domain::finder::Finder;
pub use domain::funds::{ClientFunds, Funds, FundsLine};
pub use domain::hours::{Hours, first_trades};
pub use domain::overnight::Change;
pub use domain::owners::Owners;
pub use domain::search::{ContractSearch, Only};
pub use domain::snapshot::{Contract, DayState, SegmentDay, Snapshot, in_words};
pub use domain::underlyings::Underlying;
