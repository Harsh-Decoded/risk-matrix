//! One sample of every answer, written into the screens. Their type check then compares the samples with the types the
//! screens use, so an answer cannot change without the screens noticing.

use std::path::Path;

use access::{Layout, Recorded, Role, User};
use jiff::Timestamp;
use jiff::civil::{Date, date};
use kernel::{Check, NodeStatus, Segment, State};
use limits::{About, Acknowledgement, Limited, Reason, Severity, Subject, Unit};
use reference::ContractName;
use rpc::live::{
    self, Account, Accounts, Alert, Alerts, Client, Contract, ContractMargin, Funds, Greeks, Margin, Mark, Money,
    Parts, Peak, Position, SegmentMargin, Underlying, UnderlyingMargin, Update, Usage,
};
use serde::Serialize;
use serde_json::json;

use super::{alerts, audit, clients, funds, health, saved, session, users};
use crate::live::Message;
use crate::problem::ProblemBody;

const FOLDER: &str = "../../ui/src/lib/server";
const HEAD: &str =
    "// Made by the tests of crates/web: UPDATE_CONTRACT=1 cargo test -p web contract. Do not change it by hand.
// One sample of every answer of the server. The type check compares them with the types that the screens use.
";

const WORDS_HEAD: &str =
    "// Made by the tests of crates/web: UPDATE_CONTRACT=1 cargo test -p web contract. Do not change it by hand.
// Names that the server and the screens both use.
";

const AT: Timestamp = Timestamp::UNIX_EPOCH;
const DAY: Date = date(2026, 12, 29);

struct Samples {
    text: String,
    types: Vec<&'static str>,
}

impl Samples {
    fn add(&mut self, type_name: &'static str, sample: impl Serialize) {
        let json = serde_json::to_string_pretty(&sample).unwrap();
        let mut name = type_name.to_string();
        name[..1].make_ascii_lowercase();
        self.text += &format!("\nexport const {name} = {json} satisfies {type_name}\n");
        self.types.push(type_name);
    }

    fn file(mut self) -> String {
        self.types.sort_unstable();
        let imports: String = self.types.iter().map(|name| format!("  {name},\n")).collect();
        format!("{HEAD}import type {{\n{imports}}} from './types'\n{}", self.text)
    }
}

fn samples() -> String {
    let mut out = Samples { text: String::new(), types: Vec::new() };
    out.add(
        "ProblemBody",
        ProblemBody { code: "unusable", message: "Text".into(), field: Some("username"), trace: "0af7".into() },
    );
    let person = access::Person {
        id: 1,
        name: "first.user".into(),
        display_name: "First User".into(),
        role: Role::Admin,
        clients: Vec::new(),
    };
    out.add("SignedInUser", session::SignedInUser::from(&person));
    let user = User {
        id: 1,
        name: "first.user".into(),
        display_name: "First User".into(),
        role: Role::Trader,
        is_disabled: false,
        locked_until: Some(Timestamp::MAX),
        signed_in_at: Some(AT),
        created_at: AT,
        clients: 2,
        sessions: 1,
        version: 3,
    };
    out.add("Users", users::Users { users: vec![users::UserLine::new(user, AT)] });
    out.add("RoleLines", users::role_lines());
    out.add("Added", users::Added { id: 2 });
    out.add("Changed", users::Changed { version: 4 });
    let given = |name| users::GivenClient { code: "C001".into(), name };
    out.add("ClientsOfUser", users::ClientsOfUser { clients: vec![given(Some("A client".into())), given(None)] });
    let named = clients::ClientName { code: "C001".into(), name: "A client".into() };
    out.add("ClientNames", clients::ClientNames { clients: vec![named] });
    let account = clients::ClientName { code: "B01".into(), name: "An account".into() };
    out.add("BrokerAccountNames", clients::BrokerAccountNames { accounts: vec![account] });
    let line = [("client", "C001"), ("segment", "NSEFO"), ("loss_percent", "5"), ("warn_percent", "80")];
    let line = line.map(|(field, text)| (field.to_string(), text.to_string())).into();
    out.add("Limits", super::limits::Limits { lines: vec![line] });
    let funds = funds::ClientFunds {
        code: "C001".into(),
        name: "A client".into(),
        ledger: Some("100000".into()),
        ad_hoc: Some("5000.5".into()),
        by_hand: Some("5000.5".into()),
    };
    out.add("ClientFundsList", funds::Funds { day: Some(DAY), list_of: Some(DAY), clients: vec![funds] });
    out.add("DayAlerts", alerts::Alerts { day: Some(DAY), alerts: vec![day_alert()] });
    out.add("Acknowledged", alerts::Acknowledged { acknowledged: 2, already: 1 });
    let entry = Recorded {
        id: 7,
        at: AT,
        user: Some("first.user".into()),
        address: Some("192.0.2.1".into()),
        action: "user.role_changed".into(),
        subject: "second.user".into(),
        before: Some(json!({ "role": "Trader" })),
        after: Some(json!({ "role": "Operations" })),
        trace_id: Some("0af7".into()),
    };
    out.add("AuditEntries", audit::Entries { entries: vec![entry.into()], has_more: false });
    let action = audit::ActionChoice { code: "user.added".into(), name: "User added".into() };
    out.add("AuditChoices", audit::AuditChoices { users: vec!["first.user".into()], actions: vec![action] });
    let preferences = [("grid.density".to_string(), json!("compact"))].into();
    out.add("Preferences", saved::Preferences { preferences });
    let layout = Layout {
        id: 3,
        table: "layout-sets".into(),
        name: "Desk".into(),
        owner_id: 1,
        owner: "First User".into(),
        is_shared: true,
        is_for_everyone: true,
        body: json!({ "version": 1 }),
        updated_at: AT,
        updated_by: "first.user".into(),
    };
    out.add("Layouts", saved::Layouts { layouts: vec![saved::LayoutLine::new(layout, 1)], first: Some(3) });
    let status = NodeStatus {
        role: "core".into(),
        version: "1".into(),
        started_at: AT,
        checks: vec![Check::new("Database", State::Ok, "connected")],
    };
    let programs = vec![
        health::ProgramLine::new("core", Ok(status)),
        health::ProgramLine::new("intake", Err("is not running".into())),
    ];
    out.add("Health", health::Health { at: AT, programs });
    out.add("LiveMessages", live_messages());
    out.file()
}

fn day_alert() -> alerts::AlertLine {
    let alert = limits::Alert {
        number: 9,
        subject: Subject { who: "C001".into(), reason: Reason::Limit(Limited::Loss), about: About::Contract(1) },
        severity: Severity::Breach,
        message: "Text".into(),
        raised_at: AT,
        breached_at: Some(AT),
        ended_at: Some(AT),
    };
    let seen = Acknowledgement { at: AT, by: "first.user".into(), comment: "Called".into() };
    let contract = ContractName {
        segment: Segment::NseFo,
        underlying: "INDEX".into(),
        contract: "INDEX 29 Dec 2026 future".into(),
    };
    let names = alerts::Names {
        clients: [("C001".into(), "A client".into())].into(),
        contracts: [(1, contract)].into(),
        ..Default::default()
    };
    alerts::AlertLine::new(limits::StoredAlert { alert, acknowledged: Some(seen) }, &names)
}

/// Every message with everything that can be in it.
fn live_messages() -> Vec<Message> {
    let parts = Parts { total: 1, span: 1, exposure: 1, additional: 1, tender: 1, cash: 1, delivery: 1 };
    let peak = Peak { margin: 1, at: 1, complete: true };
    let segment: String = "NSEFO".into();
    let margin = Margin {
        complete: false,
        missing: vec!["Some positions are missing".into()],
        total: Some(parts),
        tomorrow: 1,
        peak: Some(peak),
        segments: vec![SegmentMargin { segment: segment.clone(), parts: Some(parts), peak: Some(peak) }],
        underlyings: vec![UnderlyingMargin { segment: segment.clone(), underlying: 7, margin: 1, saved: Some(1) }],
        alone: vec![ContractMargin { contract: 1, margin: Some(1) }],
    };
    let limit = Usage {
        limited: "margin_used".into(),
        about: "XYZ".into(),
        figure: Some(1.5),
        limit: 2.0,
        share: Some(75.0),
        severity: "warning".into(),
    };
    let state = live::State {
        name: "A client".into(),
        broker_account: "A1".into(),
        pending: false,
        complete: true,
        booked: 1,
        funds: Some(Funds { ledger: 1, ad_hoc: 1 }),
        margin: Some(margin),
        limits: vec![limit],
    };
    let position = Position {
        contract: 1,
        carried: 1,
        average: Some(1),
        money: Some(Money::default()),
        greeks: Some(Greeks::default()),
        ..Position::default()
    };
    let contract = Contract {
        id: 1,
        segment,
        underlying: 7,
        kind: "option".into(),
        series: String::new(),
        expiry: "2026-12-29".into(),
        strike: 1_000_000,
        side: "CE".into(),
        lot_size: 10,
        multiplier: 1.0,
        previous: Some(1),
    };
    let mark = Mark {
        contract: 1,
        price: Some(1),
        price_from: "last trade".into(),
        volatility: Some(12.5),
        volatility_from: "own price".into(),
    };
    let account =
        Account { code: "A1".into(), margin: 1, complete: true, saved_by_netting: 1, saved_by_cross_margin: 1 };
    let book = Update {
        whole: true,
        day: "2026-12-29".into(),
        at: 1,
        missing_sources: vec!["One".into()],
        contracts: vec![contract],
        underlyings: vec![Underlying { id: 7, symbol: "XYZ".into(), price: Some(1) }],
        marks: vec![mark],
        clients: vec![Client { code: "C001".into(), positions: vec![position], gone: vec![2], state: Some(state) }],
        accounts: Some(Accounts { all: vec![account] }),
        alerts: None,
    };
    let alert = Alert {
        number: 1,
        who: "C001".into(),
        severity: "breach".into(),
        reason: "margin_used".into(),
        about: "XYZ".into(),
        message: "Text".into(),
        raised_at: 1,
        breached_at: Some(1),
    };
    vec![
        Message::Book(book),
        Message::Alerts(Alerts { open: vec![alert] }),
        Message::Problem { message: Some("The calculation program is not running".into()) },
        Message::Alive,
        Message::SignedOut,
    ]
}

/// Names that the screens show and the server uses too: they stand in one place, here.
fn words() -> String {
    let segments: Vec<_> = Segment::ALL.iter().map(|s| json!({ "code": s.code(), "name": s.label() })).collect();
    let limits: Vec<_> = Limited::ALL
        .iter()
        .map(|l| {
            json!({
                "code": l.code(),
                "field": l.field(),
                "name": l.name(),
                "unit": match l.unit() {
                    Unit::PercentOfFunds => "percent",
                    Unit::Rupees => "rupees",
                    Unit::Quantity => "quantity",
                },
                "isForSegments": l.is_for_segments(),
            })
        })
        .collect();
    let list = |all: &[serde_json::Value]| serde_json::to_string_pretty(all).unwrap();
    format!(
        "{WORDS_HEAD}\n/** The parts of the exchanges. */\nexport const SEGMENTS = {} as const\n\n/** The figures that can have \
         a limit. */\nexport const LIMITS = {} as const\n",
        list(&segments),
        list(&limits)
    )
}

#[test]
fn the_contract_with_the_screens_is_up_to_date() {
    for (file, wanted) in [("samples.gen.ts", samples()), ("words.gen.ts", words())] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(FOLDER).join(file);
        if std::env::var_os("UPDATE_CONTRACT").is_some() {
            std::fs::write(&path, &wanted).unwrap();
        }
        let found = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(found == wanted, "{file} is old: run UPDATE_CONTRACT=1 cargo test -p web contract");
    }
}
