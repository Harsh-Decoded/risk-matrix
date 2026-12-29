//! One sample of every answer, written into the screens. Their type check then compares the samples with the types the
//! screens use, so an answer cannot change without the screens noticing.

use std::path::Path;

use access::{Layout, Recorded, Role, User};
use day_cycle::{FileReport, Job, Outcome, Report, Request, Run, RunResult, SegmentReport, Standing, Wish};
use jiff::Timestamp;
use jiff::civil::{Date, date};
use kernel::{Check, NodeStatus, Segment, State};
use limits::{About, Acknowledgement, Counted, Figure, INDEX_FIGURES, Limited, Part, Reason, Severity, Subject, Unit};
use margin::{KeptMargin, PeakOf, Sample, SampleKind, SampledMargin};
use reference::{ContractName, DayState, Identity};
use rpc::live::{
    self, Account, Accounts, Alert, Alerts, Client, Contract, ContractMargin, Funds, Greeks, Margin, MarginFile,
    MarginFiles, Mark, Money, Parts, Peak, Position, SegmentMargin, Underlying, UnderlyingMargin, Update, Usage,
};
use rpc::margins::{Delivery, LotMargin, LotSide};
use rpc::prices::{self, ListedQuote, Quote};
use rust_decimal::dec;
use serde::Serialize;
use serde_json::json;

use super::{
    alerts, audit, bans, calendar, client_history, client_list, clients, company_actions, contracts, day_load, funds,
    health, holders, index_options, margins, opening, order_systems, quotes, results, saved, scenarios, session,
    trades, underlyings, users,
};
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
    client_list_samples(&mut out);
    let line = [("client", "C001"), ("segment", "NSEFO"), ("loss_percent", "5"), ("warn_percent", "80")];
    let line = line.map(|(field, text)| (field.to_string(), text.to_string())).into();
    out.add("DeskLines", super::entered::Lines { lines: vec![line] });
    let scenario = [("name", "Large fall"), ("price", "-10"), ("volatility", "0"), ("counts", "yes")];
    let scenario = super::entered::fields(scenario.map(|(field, text)| (field, Some(text.to_string()))));
    out.add(
        "ScenarioGains",
        scenarios::ScenarioGains {
            day: "2026-12-29".into(),
            scenarios: vec![scenario],
            contracts: vec![
                scenarios::ContractGains { contract: 1, gains: Some(vec![-8.5]) },
                scenarios::ContractGains { contract: 2, gains: None },
            ],
        },
    );
    live_samples(&mut out);
    let funds = funds::ClientFunds {
        code: "C001".into(),
        name: "A client".into(),
        ledger: Some("100000".into()),
        ad_hoc: Some("5000.5".into()),
        by_hand: Some("5000.5".into()),
    };
    out.add("ClientFundsList", funds::Funds { day: Some(DAY), list_of: Some(DAY), clients: vec![funds] });
    out.add("DayAlerts", alerts::Alerts { day: Some(DAY), alerts: vec![day_alert()] });
    out.add("WaitingAlerts", alerts::WaitingAlerts { breaches: 2, warnings: 5 });
    out.add("Acknowledged", alerts::Acknowledged { acknowledged: 2, already: 1 });
    out.add("DayTrades", day_trades());
    out.add("OrderSystems", order_systems());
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
    exchange_samples(&mut out);
    margin_samples(&mut out);
    day_samples(&mut out);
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

fn a_future() -> ContractName {
    let identity = Identity::Future { symbol: "INDEX".into(), expiry: DAY };
    ContractName { segment: Segment::NseFo, underlying: "INDEX".into(), identity }
}

fn day_trades() -> trades::Trades {
    let trade = ::trades::ListedTrade {
        id: 5,
        change: 9,
        counts: true,
        source: "One".into(),
        contract: 1,
        trade_id: "T1".into(),
        trade_number: Some("71".into()),
        side: ::trades::Side::Buy,
        quantity: 65,
        price: dec!(100.5),
        at: Some(AT),
    };
    trades::Trades {
        day: Some(DAY),
        list: "a1".into(),
        is_start: true,
        last: 9,
        has_more: false,
        contracts: vec![trades::TradedContract::new(1, &a_future(), Some(dec!(1)))],
        trades: vec![trades::Trade::new(trade, None)],
        gone: vec![4],
    }
}

fn order_systems() -> order_systems::OrderSystems {
    let file = ::trades::FileState {
        name: "one.txt".into(),
        lines: 5,
        read_at: AT,
        trades: 1,
        repeats: 1,
        without_time: 1,
        last_trade_at: Some(AT),
        waiting: 1,
        left_out: 1,
    };
    let source = ::trades::SourceState {
        name: "One".into(),
        segment: Some(Segment::NseFo),
        problem: Some("Text".into()),
        file: Some(file),
    };
    let line = ::trades::LineLeftOut {
        source: "One".into(),
        file_name: "one.txt".into(),
        line: 4,
        reason: "Text".into(),
        is_waiting: true,
        text: "Text".into(),
    };
    let different = ::trades::Disagreement {
        contract_id: 1,
        trade_number: "71".into(),
        source: "One".into(),
        trade_id: "T1".into(),
        quantity: 65,
        price: dec!(100.5),
        other_source: "Two".into(),
        other_line: 7,
        other_trade_id: "T2".into(),
        other_quantity: 60,
        other_price: dec!(100.5),
    };
    let opening = positions::LeftOut { line: 3, client: "C001".into(), contract: "OLD".into(), reason: "Text".into() };
    order_systems::OrderSystems {
        day: Some(DAY),
        sources: vec![order_systems::Source::new(source)],
        left_out: vec![order_systems::LeftOut::new(line)],
        different: vec![order_systems::Different::new(different, Some("INDEX 29 Dec 2026 future".into()))],
        opening: vec![order_systems::OpeningLine::new(opening)],
    }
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
    let names = alerts::Names {
        clients: [("C001".into(), "A client".into())].into(),
        contracts: [(1, a_future())].into(),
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
        bans: None,
        index_options: None,
        margin_files: Some(MarginFiles {
            all: vec![MarginFile { segment: "NSEFO".into(), name: "one.spn".into(), old: true }],
        }),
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
        Message::Book(book.into()),
        Message::Alerts(Alerts { open: vec![alert] }),
        Message::Problem { message: Some("The calculation program is not running".into()) },
        Message::Alive,
        Message::SignedOut,
    ]
}

fn live_samples(out: &mut Samples) {
    let holder = |who: &str, is_account| holders::Holder { who: who.into(), is_account, name: Some("A name".into()) };
    let of_ban = live::BanHolder {
        who: "C001".into(),
        allowed: 100.0,
        now: -50.5,
        over: 50.5,
        changed_side: true,
        value: Some(5_050_050),
        penalty: Some(500_000),
        estimated: 1,
        unknown: 1,
    };
    let within = live::BanHolder { value: None, penalty: None, ..of_ban.clone() };
    let holders = vec![
        bans::BanHolder::new(of_ban, holder("C001", false)),
        bans::BanHolder::new(within, holders::Holder { name: None, ..holder("B01", true) }),
    ];
    let stocks = vec![bans::BannedStock { symbol: "ONE".into(), is_own: false, holders }];
    let near = vec![bans::NearBan { symbol: "TWO".into(), share: 91.5 }];
    out.add("Bans", bans::Bans { is_known: true, stocks, near, own: vec!["ONE".into()] });
    let usage = |severity: &str| live::IndexUsage {
        side: "net".into(),
        value: 100,
        limit: 200,
        value_at_the_end: 0,
        limit_at_the_end: 150,
        severity: severity.into(),
    };
    let of_index = live::IndexPosition {
        who: "C001".into(),
        symbol: "NIFTY".into(),
        price: Some(240_000_000),
        long: 100.5,
        short: 0.0,
        is_estimate: false,
        sides: ["net", "long", "short"].map(|side| live::IndexUsage { side: side.into(), ..usage("breach") }).into(),
    };
    let without_price = live::IndexPosition { price: None, sides: vec![usage("")], ..of_index.clone() };
    let positions = [of_index, without_price].map(|of| index_options::Position::new(of, holder("C001", false))).into();
    out.add("IndexOptions", index_options::IndexOptions { is_known: true, positions });
    let index = underlyings::Underlying { symbol: "NIFTY".into(), kind: "index", segments: vec!["NSEFO"] };
    out.add("Underlyings", underlyings::Underlyings { underlyings: vec![index] });
}

fn client_list_samples(out: &mut Samples) {
    let client = |pan: Option<&str>, account: Option<&str>| client_list::ClientFields {
        code: "C001".into(),
        name: "A client".into(),
        status: "open".into(),
        pan: pan.map(String::from),
        broker_account: account.map(String::from),
        trade_ids: "T1 MCX:T2".into(),
    };
    let account = client_list::AccountFields {
        code: "B01".into(),
        name: "An account".into(),
        pan: "…234F".into(),
        cross_margin: true,
    };
    let clients = vec![client(Some("…234F"), None), client(None, Some("B01"))];
    out.add("ClientList", client_list::ClientList { clients, accounts: vec![account] });
    let refused = client_list::RefusedLines { reason: "The PAN is not valid.".into(), lines: 2, first_line: 3 };
    out.add(
        "ListResult",
        client_list::ListResult {
            new: vec!["C001".into()],
            changed: vec!["C002".into()],
            unchanged: 3,
            not_listed: 4,
            refused: vec![refused],
            problems: vec!["Text.".into()],
        },
    );
    let unknown = |last_trade_at| client_list::Unknown {
        id: "T9".into(),
        segments: ["NSEFO"].into(),
        trades: 2,
        last_trade_at,
        sources: ["One".to_string()].into(),
        positions: 1,
    };
    out.add("UnknownTraders", client_list::UnknownTraders { unknown: vec![unknown(Some(AT)), unknown(None)] });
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
    let index_limits: Vec<_> = INDEX_FIGURES
        .iter()
        .map(|f| json!({ "field": f.field, "name": f.name, "most": f.most.normalize().to_string() }))
        .collect();
    let figures: Vec<_> = Figure::all()
        .map(|f| {
            json!({
                "code": f.code(),
                "name": f.name(),
                "meaning": f.stands_for(),
                "unit": match f.measure.counted() {
                    Counted::Percent => "percent",
                    Counted::Rupees => "rupees",
                    Counted::Number => "quantity",
                },
                "isOfUnderlyings": matches!(f.part, Part::Underlying | Part::Position),
            })
        })
        .collect();
    let list = |all: &[serde_json::Value]| serde_json::to_string_pretty(all).unwrap();
    format!(
        "{WORDS_HEAD}\n/** The parts of the exchanges. */\nexport const SEGMENTS = {} as const\n\n/** The figures that can have \
         a limit. */\nexport const LIMITS = {} as const\n\n/** The limits on index options, with what the exchanges allow in \
         crore. */\nexport const INDEX_LIMITS = {} as const\n\n/** The figures that a rule of the desk can look at. */\n\
         export const FIGURES = {} as const\n",
        list(&segments),
        list(&limits),
        list(&index_limits),
        list(&figures)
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

fn exchange_samples(out: &mut Samples) {
    let segments = vec![contracts::SegmentContracts { segment: "NSEFO", contracts: 2 }];
    let loaded = contracts::ContractDay { days: vec![DAY], day: Some(DAY), segments };
    out.add("ContractDay", loaded);
    let share = contracts::ContractFields {
        id: 1,
        segment: "NSECM",
        contract: "ONE EQ".into(),
        kind: "Share",
        symbol: "ONE".into(),
        series: Some("EQ".into()),
        underlying: "ONE".into(),
        isin: Some("INE000A01010".into()),
        name: Some("A company".into()),
        token: 7,
        expiry: None,
        strike: None,
        side: None,
        lot_size: 1,
        multiplier: "1".into(),
        tick_size: Some("0.05".into()),
        close: Some("100.5".into()),
        settlement: None,
        open_interest: None,
    };
    let call = contracts::ContractFields {
        id: 2,
        segment: "NSEFO",
        contract: "ONE 29 Dec 2026 100 call".into(),
        kind: "Option",
        series: None,
        isin: None,
        name: None,
        expiry: Some(DAY),
        strike: Some("100".into()),
        side: Some("Call"),
        tick_size: None,
        close: None,
        settlement: Some("2.5".into()),
        open_interest: Some(1000),
        ..share.clone()
    };
    let known = LotSide { total: "150".into(), span: "100".into(), exposure: "50".into(), ..LotSide::default() };
    let unknown = LotSide { missing: "the contract has no price".into(), ..LotSide::default() };
    let of_call = LotMargin { contract: 2, value: Some("1000".into()), bought: Some(known), sold: Some(unknown) };
    let lots = vec![margins::LotLine::new(share.clone(), None), margins::LotLine::new(call.clone(), Some(of_call))];
    out.add("LotMargins", margins::LotMargins { day: Some(DAY), found: 2, contracts: lots });
    let greeks = prices::Greeks {
        volatility: 0.125,
        volatility_from: "last trade".into(),
        underlying_traded_today: true,
        delta: 0.5,
        gamma: 0.0004,
        theta: -2.5,
        vega: 4.0,
        theoretical: "101.25".into(),
    };
    let traded = Quote { last: Some("100.5".into()), traded_today: true, greeks: Some(greeks), ..Quote::default() };
    let unknown = Quote { no_greeks: Some("the underlying has no price".into()), ..Quote::default() };
    let quote = |quote: Quote| ListedQuote {
        contract: 1,
        previous: quote.last.clone(),
        traded_at: quote.last.is_some().then_some(1_798_536_600_000),
        underlying: quote.last.clone(),
        quote: Some(quote),
    };
    let lines = [quote(traded), quote(unknown)].map(quotes::QuoteLine::from);
    out.add("Quotes", quotes::Quotes { quotes: lines.into() });
    out.add("Contracts", contracts::Contracts { found: 2, contracts: vec![share, call] });
    let holiday = |closure| calendar::Holiday { date: DAY, segment: "MCX", occasion: "A holiday".into(), closure };
    out.add("Calendar", calendar::Calendar { holidays: ["full", "morning", "evening"].map(holiday).into() });
}

fn day_samples(out: &mut Samples) {
    let notes = || vec!["its contracts are missing".to_string()];
    let segment = |state| SegmentReport { segment: Segment::NseFo, state, notes: notes() };
    let states = [DayState::Closed, DayState::NotReady, DayState::ReadyWithGaps, DayState::Ready];
    let file = |outcome| FileReport { what: "Funds".into(), file_name: None, outcome, notes: vec![], changes: vec![] };
    let outcomes = [Outcome::Unchanged, Outcome::Refused, Outcome::Missing, Outcome::Waiting];
    let loaded = FileReport { file_name: Some("one.csv".into()), ..file(Outcome::Loaded { lines: 5, loaded: 4 }) };
    let report = Report {
        day: DAY,
        segments: states.map(segment).into(),
        files: [loaded].into_iter().chain(outcomes.map(file)).collect(),
        unused: vec!["two.csv".into()],
        warnings: vec!["A warning".into()],
    };
    let wish = Wish::OpenFromOwn;
    let request = Request { id: 1, day: DAY, wish, asked: AT, started: Some(AT), ended: None, answer: None };
    out.add(
        "DayLoad",
        day_load::DayLoad {
            days: vec![DAY],
            day: DAY,
            can_load: true,
            standing: Some(Standing { report, since: AT }.into()),
            request: Some(request.into()),
        },
    );
    opening_samples(out);
    let result = results::DayResult { day: DAY, mtm: Some("-125.5".into()), missing: vec!["MCX"], is_complete: true };
    let open = results::DayResult { day: DAY, mtm: None, missing: vec!["NSEFO", "MCX"], is_complete: false };
    out.add("MonthResults", results::MonthResults { days: vec![result, open] });
    history_samples(out);
    company_action_samples(out);
    let run = |result| {
        let day = (result == RunResult::Fine).then_some(DAY);
        Run { job: Job::Load, day, started: AT, ended: AT, result, summary: "loaded: Funds".into() }.into()
    };
    out.add("Runs", day_load::Runs { runs: RunResult::ALL.map(run).into() });
}

fn company_action_samples(out: &mut Samples) {
    use reference::{ActionOf, Change, CompanyAction};
    let action = |purpose: &str| {
        let action =
            CompanyAction { ex_date: DAY, symbol: "ACME".into(), purpose: purpose.into(), face_value: Some(dec!(10)) };
        ActionOf { underlying: 7, action }.into()
    };
    let names = [(5, a_future())].into();
    let change = |became, lowered| {
        let of = Change { contract: 5, became, lot_before: 50, lot_after: 100, lowered };
        company_actions::ContractChange::new(DAY, of, &names)
    };
    let actions = company_actions::CompanyActions {
        first: DAY,
        last: DAY,
        reach: Some(DAY),
        actions: ["Bonus 1:1", "Dividend - Rs 5 Per Share", "Demerger"].map(action).into(),
        changes: vec![change(5, dec!(0)), change(6, dec!(2.5))],
    };
    out.add("CompanyActions", actions);
}

fn client_history_samples(out: &mut Samples) {
    use reports::{HistoryLine, Results, Short, ShortDays};
    let results = Results {
        day: dec!(120),
        trades: dec!(-5.5),
        month: dec!(900),
        year: dec!(1200),
        day_is_complete: true,
        month_is_complete: false,
        year_is_complete: false,
    };
    let known = HistoryLine {
        day: DAY,
        client: "C001".into(),
        results: Some(results),
        peak: Some(margin::Highest { margin: dec!(1500), is_complete: false }),
        funds: Some(dec!(1000)),
        funds_are_old: true,
        short: Short::By(dec!(350)),
        short_days: ShortDays { in_a_row: 2, in_month: 3, unknown_in_month: 1 },
    };
    let unknown = HistoryLine { results: None, peak: None, funds: None, short: Short::Unknown, ..known.clone() };
    let holiday = HistoryLine { short: Short::NotLookedAt, ..known.clone() };
    let history = client_history::ClientHistory {
        first: Some(DAY),
        last: Some(DAY),
        since: Some(DAY),
        days: vec![results::DayResult { day: DAY, mtm: Some("120".into()), missing: Vec::new(), is_complete: true }],
        lines: vec![known.into(), unknown.into(), holiday.into()],
    };
    out.add("ClientHistory", history);
}

fn history_samples(out: &mut Samples) {
    use positions::{ClientDay, ClosedClient, ClosedPosition, Gains};
    let day = || results::DayResult { day: DAY, mtm: Some("120".into()), missing: vec!["MCX"], is_complete: false };
    let gains = Gains { day: dec!(120), trades: dec!(-5.5), month: dec!(900) };
    let result = ClosedClient { client: "C001".into(), gains, is_complete: false };
    let history = results::DayHistory {
        first: Some(DAY),
        last: Some(DAY),
        days: vec![day()],
        results: vec![ClientDay { day: DAY, segment: Segment::NseFo, result }.into()],
    };
    out.add("DayHistory", history);
    client_history_samples(out);
    let name = a_future();
    let position = |known: bool| {
        let (price, gains) = (known.then_some(dec!(24000.5)), known.then_some(gains));
        let client = "C001".into();
        let of =
            ClosedPosition { client, contract: 5, quantity: 50, bought: 75, sold: 25, paid: dec!(1000), price, gains };
        results::HeldPosition::new(Segment::NseFo, of, known.then_some(&name))
    };
    let positions = vec![position(true), position(false)];
    out.add("HeldAtClose", results::HeldAtClose { day: Some(DAY), result: Some(day()), positions });
}

fn opening_samples(out: &mut Samples) {
    use positions::{Becomes, Compared, Difference, OpenedBy, Settlement, Side};
    let segment = |segment: Segment| opening::SegmentDay { segment: segment.code(), day: DAY };
    let name = a_future();
    let difference = |difference| {
        let (ours, broker) = (Side { quantity: 50, cost: dec!(1000.5) }, Side { quantity: 75, cost: dec!(1500) });
        let compared = Compared { client: "C001".into(), contract: 5, ours, broker, difference };
        opening::OpeningDifference::new(compared, (difference != Difference::OnlyBroker).then_some(&name))
    };
    let kinds = [Difference::OnlyOurs, Difference::OnlyBroker, Difference::Quantity, Difference::Cost];
    let check = opening::OpeningCheck {
        day: DAY,
        opened_by: Some(opening::opener_code(OpenedBy::Broker)),
        can_open_from_own: false,
        closed: vec![segment(Segment::NseFo)],
        not_closed: vec![segment(Segment::Mcx)],
        left_out: 2,
        compared: Some(900),
        differences: kinds.map(difference).into(),
    };
    out.add("OpeningCheck", check);
    let becomes = [
        Becomes::Cash(dec!(24000.5)),
        Becomes::Nothing,
        Becomes::Delivery { contract: 5, quantity: -50, price: dec!(100) },
        Becomes::Unknown("the final price is missing"),
    ];
    let names = [(5, a_future())].into();
    let line = |becomes| {
        let ended = Settlement { client: "C001".into(), segment: Segment::NseFo, contract: 5, quantity: -50, becomes };
        opening::EndingLine::new(ended, &names)
    };
    let lines = becomes.map(line).into();
    out.add("Endings", opening::Endings { days: vec![DAY], day: Some(DAY), not_closed: vec!["MCX"], lines });
}

fn margin_samples(out: &mut Samples) {
    out.add("MarginSteps", margins::MarginSteps { text: "C001: margin 150.00\n".into() });
    let without_price = Delivery {
        client: "C001".into(),
        segment: "NSEFO".into(),
        underlying: "ONE".into(),
        expiry: "2026-12-29".into(),
        trading_days_left: 3,
        step: "20".into(),
        ..Delivery::default()
    };
    let [shares, charged, price, rate, margin] = ["-100", "100", "250.5", "20", "1002"].map(|t| Some(t.to_string()));
    let known = Delivery { shares, charged, price, rate, margin, ..without_price.clone() };
    let deliveries = [(known, Some("A client".into())), (without_price, None)];
    let deliveries = deliveries.map(|(delivery, name)| margins::DeliveryLine::new(delivery, name)).into();
    out.add("Deliveries", margins::Deliveries { deliveries });
    let sample = |number, kind| Sample { number, kind, at: AT, taken_at: Some(AT) };
    let moments = [sample(1, SampleKind::Random), sample(2, SampleKind::Close)];
    let peak =
        margin::Peak { margin: dec!(1000.5), at: AT, is_complete: true, file: Some("one.spn".into()), file_hash: None };
    let taken = SampledMargin { number: 1, margin: dec!(900), is_complete: false };
    let unknown = SampledMargin { margin: dec!(0), ..taken.clone() };
    let holder =
        |name: Option<&str>| holders::Holder { who: "C001".into(), is_account: false, name: name.map(Into::into) };
    let line = |holder, kept, funds| margins::KeptLine::new(holder, kept, &moments, funds, PeakOf::Everything);
    let clients = vec![
        line(holder(Some("A client")), KeptMargin { peak: Some(peak.clone()), samples: vec![taken] }, Some(dec!(700))),
        line(
            holder(None),
            KeptMargin {
                peak: Some(margin::Peak { margin: dec!(0), is_complete: false, file: None, ..peak }),
                samples: vec![unknown],
            },
            None,
        ),
        line(holder(None), KeptMargin::default(), None),
    ];
    let moment = |is_close| margins::Moment { at: AT, is_close, is_missed: !is_close };
    let moments = vec![moment(false), moment(true)];
    out.add("KeptMargins", margins::KeptMargins { days: vec![DAY], day: Some(DAY), moments, clients });
}
