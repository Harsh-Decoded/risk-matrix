//! The keeper with live positions against a real PostgreSQL. `scripts/check.sh` starts one and runs these too.

use std::path::Path;
use std::sync::Arc;

use jiff::civil::{Date, date};
use jiff::{SignedDuration, Timestamp};
use kernel::Segment::NseFo;
use kernel::{Check, State, ist};
use limits::{
    Acknowledgement, Alert, Keeper, LimitLine, Limited, Reason, Scope, Severity, acknowledge, read_alerts, read_limits,
    remove_limits, save_limits, store_limits,
};
use margin::{Choices, ClientMargin, Margin, Margins, Parts, SegmentMargin, UnderlyingMargin};
use market_data::{Mark, Market, News};
use positions::{Opened, OpeningLine, store_opening};
use reference::{
    Client, ClientFunds, ClientStatus, ClosingLine, ClosingPrices, ContractLine, DayState, FundsLine, Identity, Pan,
    Terms, TradeId, UnderlyingKind, UnderlyingName, finish_day, read_snapshot, set_ad_hoc_funds, store_clients,
    store_closing_prices, store_contracts, store_funds,
};
use rust_decimal::{Decimal, dec};
use sqlx::PgPool;
use tokio::sync::watch;

const DAY: Date = date(2026, 12, 29);
const FUTURE: i64 = 10;

/// A day with one future, clients with funds and limits, and prices.
struct Desk {
    db: PgPool,
    market: Arc<Market>,
    positions: positions::Keeper,
    newest_margins: watch::Sender<Option<Arc<Margins>>>,
    limits: Keeper,
    now: Timestamp,
    traded: i64,
}

impl Desk {
    /// Every client holds 100 futures that cost 90 each, and may lose 10 % of the funds.
    async fn new(db: PgPool, clients: &[(&str, Option<Decimal>)]) -> Self {
        contracts(&db, DAY).await;
        let list = clients.iter().map(|(code, _)| Client {
            code: code.to_string(),
            name: code.to_string(),
            status: ClientStatus::Open,
            pan: Some(Pan::new(&format!("ABCDE1234{code}")).unwrap()),
            broker_account: None,
            trade_ids: vec![TradeId::everywhere(code)],
        });
        let funds = clients.iter().filter_map(|(code, funds)| {
            Some(FundsLine { client: code.to_string(), funds: ClientFunds { ledger: (*funds)?, ad_hoc: dec!(0) } })
        });
        let mut tx = db.begin().await.unwrap();
        store_clients(&mut tx, None, Some(&list.collect::<Vec<_>>())).await.unwrap();
        store_funds(&mut tx, DAY, &funds.collect::<Vec<_>>()).await.unwrap();
        store_limits(&mut tx, &[limit(Limited::Loss, dec!(10))]).await.unwrap();
        tx.commit().await.unwrap();
        let codes: Vec<&str> = clients.iter().map(|(code, _)| *code).collect();
        open(&db, DAY, &codes).await;
        let positions = positions::Keeper::new(db.clone());
        let (newest_margins, margins) = watch::channel(None);
        let limits = Keeper::new(db.clone(), positions.positions(), margins);
        let market = market(&db, DAY).await;
        let mut desk = Self { db, market, positions, newest_margins, limits, now: ist::at(DAY, 10, 0), traded: 0 };
        desk.price(dec!(100)).await;
        desk
    }

    /// The price the future trades at, and what the checks say about it.
    async fn price(&mut self, price: Decimal) -> Vec<Check> {
        self.traded += 1;
        let news = News::Trade { token: FUTURE, price, mark: Mark::Quantity(self.traded) };
        self.market.take(NseFo, &news, self.now);
        self.step().await
    }

    async fn step(&mut self) -> Vec<Check> {
        self.positions.step(Some(&self.market), self.now).await;
        self.limits.step(self.now).await
    }

    async fn after(&mut self, seconds: i64) -> Vec<Check> {
        self.now += SignedDuration::from_secs(seconds);
        self.step().await
    }

    async fn stored(&self, day: Date) -> Vec<Alert> {
        read_alerts(&mut self.db.acquire().await.unwrap(), day).await.unwrap().into_iter().map(|a| a.alert).collect()
    }

    fn restart(&mut self) {
        self.positions = positions::Keeper::new(self.db.clone());
        self.limits = Keeper::new(self.db.clone(), self.positions.positions(), self.newest_margins.subscribe());
    }
}

fn limit(limited: Limited, amount: Decimal) -> LimitLine {
    LimitLine { scope: Scope::Everyone, segment: None, amounts: vec![(limited, amount)], warn_percent: dec!(80) }
}

/// The future of the day, which settled at what it cost the day before.
async fn contracts(db: &PgPool, day: Date) {
    let contract = ContractLine {
        identity: Identity::Future { symbol: "INDEX".into(), expiry: date(2027, 1, 28) },
        terms: Terms {
            token: FUTURE,
            name: None,
            lot_size: 1,
            multiplier: Decimal::ONE,
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        },
        underlying: UnderlyingName::Other { kind: UnderlyingKind::Index, symbol: "INDEX".into() },
    };
    let mut tx = db.begin().await.unwrap();
    let before = ClosingLine {
        date: day.yesterday().unwrap(),
        identity: contract.identity.clone(),
        token: FUTURE,
        isin: None,
        prices: ClosingPrices { settlement: Some(dec!(90)), ..ClosingPrices::default() },
    };
    store_contracts(&mut tx, NseFo, day, &[contract]).await.unwrap();
    store_closing_prices(&mut tx, NseFo, before.date, std::slice::from_ref(&before)).await.unwrap();
    finish_day(&mut tx, day, &[(NseFo, DayState::Ready)]).await.unwrap();
    tx.commit().await.unwrap();
}

async fn market(db: &PgPool, day: Date) -> Arc<Market> {
    Arc::new(Market::new(Arc::new(read_snapshot(&mut db.acquire().await.unwrap(), day).await.unwrap())))
}

async fn open(db: &PgPool, day: Date, clients: &[&str]) {
    let contract = market(db, day).await.day().days[&NseFo].contracts()[0].id;
    let lines =
        clients.iter().map(|c| OpeningLine { client: c.to_string(), contract, quantity: 100, cost: dec!(9000) });
    let opened = Opened { lines: lines.collect(), ..Opened::default() };
    store_opening(&mut db.acquire().await.unwrap(), day, &opened).await.unwrap();
}

fn short(alerts: &[Alert]) -> Vec<(&str, Reason, Severity, bool)> {
    alerts.iter().map(|a| (&*a.subject.who, a.subject.reason, a.severity, a.ended_at.is_some())).collect()
}

const LOSS: Reason = Reason::Limit(Limited::Loss);

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a2_clients_with_funds_of_zero_below_zero_and_missing_have_their_alerts(db: PgPool) {
    let clients = [
        ("A", Some(dec!(100000))),
        ("B", Some(dec!(0))),
        ("C", Some(dec!(-5000))),
        ("D", None),
        ("E", Some(dec!(0.01))),
    ];
    let mut desk = Desk::new(db, &clients).await;
    // the day starts at 90, so 100 is a gain
    assert_eq!(short(&desk.stored(DAY).await), [("D", Reason::FundsMissing, Severity::Warning, false)]);
    desk.price(dec!(89)).await;
    let mut alerts = desk.stored(DAY).await;
    alerts.sort_by(|a, b| a.subject.cmp(&b.subject));
    let expected = [
        ("B", LOSS, Severity::Breach, false),
        ("C", LOSS, Severity::Breach, false),
        ("D", Reason::FundsMissing, Severity::Warning, false),
        ("E", LOSS, Severity::Breach, false),
    ];
    assert_eq!(short(&alerts), expected);
    assert_eq!(alerts[1].message, "loss of ₹100 with funds of -₹5,000");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a4_a_restart_neither_loses_an_open_alert_nor_raises_it_again(db: PgPool) {
    let mut desk = Desk::new(db, &[("A", Some(dec!(1000)))]).await;
    desk.price(dec!(88)).await;
    let raised = desk.stored(DAY).await;
    assert_eq!(short(&raised), [("A", LOSS, Severity::Breach, false)]);
    desk.restart();
    desk.after(100).await;
    desk.after(100).await;
    assert_eq!(desk.stored(DAY).await, raised);
    // what came to an end stays in the record
    desk.price(dec!(95)).await;
    desk.after(30).await;
    let ended = desk.stored(DAY).await;
    assert_eq!((short(&ended), ended[0].raised_at), (vec![("A", LOSS, Severity::Breach, true)], raised[0].raised_at));
    desk.price(dec!(88)).await;
    assert_eq!(
        short(&desk.stored(DAY).await),
        [("A", LOSS, Severity::Breach, true), ("A", LOSS, Severity::Breach, false)]
    );
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r14_a_new_day_ends_the_alerts_of_the_day_before(db: PgPool) {
    let next = date(2026, 12, 30);
    let mut desk = Desk::new(db, &[("A", Some(dec!(1000)))]).await;
    desk.price(dec!(88)).await;
    contracts(&desk.db, next).await;
    open(&desk.db, next, &["A"]).await;
    (desk.market, desk.now) = (market(&desk.db, next).await, ist::at(next, 9, 0));
    desk.step().await;
    assert_eq!(short(&desk.stored(DAY).await), [("A", LOSS, Severity::Breach, true)]);
    desk.price(dec!(88)).await;
    let today = desk.stored(next).await;
    assert_eq!((short(&today), today[0].raised_at), (vec![("A", LOSS, Severity::Breach, false)], desk.now));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e6_alerts_are_found_without_the_database_and_written_when_it_is_back(db: PgPool) {
    let mut desk = Desk::new(db, &[("A", Some(dec!(1000)))]).await;
    let sql = |text: &'static str| sqlx::query(text).execute(&desk.db);
    sql("ALTER TABLE limits.alert RENAME TO away").await.unwrap();
    let checks = desk.price(dec!(88)).await;
    let line = |name: &str| checks.iter().find(|c| c.name == name).map(|c| (c.state, c.detail.clone()));
    assert_eq!(line("Alerts"), Some((State::Ok, "1 breaches and 0 warnings are open".into())));
    assert_eq!(line("Alerts to store").unwrap().0, State::Warning);
    let sql = |text: &'static str| sqlx::query(text).execute(&desk.db);
    sql("ALTER TABLE limits.away RENAME TO alert").await.unwrap();
    let raised_at = desk.now;
    let checks = desk.after(5).await;
    assert!(checks.iter().all(|c| c.name != "Alerts to store"));
    let stored = desk.stored(DAY).await;
    assert_eq!((short(&stored), stored[0].raised_at), (vec![("A", LOSS, Severity::Breach, false)], raised_at));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn limits_and_funds_that_the_desk_changes_are_in_use_at_the_next_look(db: PgPool) {
    let mut desk = Desk::new(db, &[("A", Some(dec!(1000)))]).await;
    assert!(desk.stored(DAY).await.is_empty());
    let own = LimitLine { scope: Scope::Client("A".into()), ..limit(Limited::GrossExposure, dec!(5000)) };
    let mut db = desk.db.acquire().await.unwrap();
    save_limits(&mut db, &own).await.unwrap();
    // a line takes the place of the earlier one for the same
    let own = LimitLine { amounts: vec![(Limited::GrossExposure, dec!(6000))], ..own };
    save_limits(&mut db, &own).await.unwrap();
    assert_eq!(read_limits(&mut db).await.unwrap(), [own.clone(), limit(Limited::Loss, dec!(10))]);
    desk.after(1).await;
    let gross = Reason::Limit(Limited::GrossExposure);
    let alerts = desk.stored(DAY).await;
    assert_eq!(short(&alerts), [("A", gross, Severity::Breach, false)]);
    assert_eq!(alerts[0].message, "gross exposure ₹10,000, limit ₹6,000");

    assert!(remove_limits(&mut db, &own.scope, None).await.unwrap());
    assert!(!remove_limits(&mut db, &own.scope, None).await.unwrap());
    desk.after(1).await;
    desk.after(30).await;
    assert_eq!(short(&desk.stored(DAY).await), [("A", gross, Severity::Breach, true)]);

    // a loss of 100 is all of the funds, until the broker adds some for the day
    set_ad_hoc_funds(&mut db, DAY, "A", Some(dec!(-900))).await.unwrap();
    desk.price(dec!(89)).await;
    assert_eq!(short(&desk.stored(DAY).await)[1], ("A", LOSS, Severity::Breach, false));
    set_ad_hoc_funds(&mut db, DAY, "A", Some(dec!(9000))).await.unwrap();
    desk.after(1).await;
    desk.after(30).await;
    assert_eq!(short(&desk.stored(DAY).await)[1], ("A", LOSS, Severity::Breach, true));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn an_acknowledged_alert_keeps_who_saw_it_while_it_goes_on(db: PgPool) {
    let mut desk = Desk::new(db, &[("A", Some(dec!(1000)))]).await;
    desk.price(dec!(89.1)).await;
    let number = desk.stored(DAY).await[0].number;
    let mut db = desk.db.acquire().await.unwrap();
    let seen = Acknowledgement { at: desk.now, by: "somebody".into(), comment: "called the client".into() };
    assert!(acknowledge(&mut db, number, &seen).await.unwrap());
    assert!(!acknowledge(&mut db, number + 1, &seen).await.unwrap());
    let stored = read_alerts(&mut db, DAY).await.unwrap();
    assert_eq!((stored[0].alert.severity, stored[0].is_unseen()), (Severity::Warning, false));
    desk.now += SignedDuration::from_secs(5);
    desk.price(dec!(80)).await;
    let stored = read_alerts(&mut db, DAY).await.unwrap();
    assert_eq!((stored[0].alert.severity, stored[0].is_unseen()), (Severity::Breach, true));
    assert_eq!(stored[0].acknowledged.as_ref(), Some(&seen));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn everybody_can_read_how_much_of_each_limit_is_used(db: PgPool) {
    let mut desk = Desk::new(db, &[("A", Some(dec!(1000))), ("B", Some(dec!(100000)))]).await;
    let standing = desk.limits.standing();
    let read = || standing.borrow().clone().unwrap();
    desk.price(dec!(89)).await;
    let first = read();
    assert_eq!((first.day, first.alerts.len()), (DAY, 1));
    let loss = &first.usage["A"][0];
    assert_eq!((loss.limited, loss.figure, loss.share()), (Limited::Loss, Some(dec!(10)), Some(dec!(100))));
    desk.after(1).await;
    assert!(Arc::ptr_eq(&first.usage["B"], &read().usage["B"]));
    desk.price(dec!(79)).await;
    assert_eq!(read().usage["A"][0].share(), Some(dec!(1100)));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_margin_is_checked_when_it_changes_although_no_position_does(db: PgPool) {
    let mut desk = Desk::new(db, &[("A", Some(dec!(1000))), ("B", Some(dec!(0)))]).await;
    let mut db = desk.db.acquire().await.unwrap();
    store_limits(&mut db, &[limit(Limited::MarginUsed, dec!(80))]).await.unwrap();
    drop(db);
    let unsure = |checks: &[Check]| checks.iter().any(|c| c.name == "Checks of limits" && c.state == State::Warning);
    assert!(unsure(&desk.after(1).await), "there are no margins yet");
    assert!(desk.stored(DAY).await.is_empty());

    let day = Arc::clone(desk.market.day());
    let bases = Arc::new(Choices::default().load(Path::new(""), Arc::clone(&day)));
    let margins = |of: [i64; 2], at| {
        let one = |amount: i64| {
            let parts = Parts { span: amount.into(), ..Parts::default() };
            let underlyings = vec![UnderlyingMargin { parts, ..UnderlyingMargin::default() }];
            let now = Margin { segments: vec![SegmentMargin { segment: NseFo, underlyings }], missing: vec![] };
            Arc::new(ClientMargin { now, has_all_positions: true, ..ClientMargin::default() })
        };
        Some(Arc::new(Margins {
            day: Arc::clone(&day),
            bases: Arc::clone(&bases),
            at,
            missing_sources: vec![],
            clients: [("A".into(), one(of[0])), ("B".into(), one(of[1]))].into(),
            accounts: Default::default(),
            peaks: Default::default(),
        }))
    };
    desk.newest_margins.send_replace(margins([700, 0], desk.now));
    assert!(!unsure(&desk.after(1).await));
    let margin = Reason::Limit(Limited::MarginUsed);
    assert_eq!(short(&desk.stored(DAY).await), [("A", margin, Severity::Warning, false)]);
    desk.newest_margins.send_replace(margins([810, 5], desk.now));
    desk.after(1).await;
    let breaches = [("A", margin, Severity::Breach, false), ("B", margin, Severity::Breach, false)];
    assert_eq!(short(&desk.stored(DAY).await), breaches);
    // margins that nobody calculates any more say nothing about an alert
    desk.newest_margins.send_replace(margins([0, 0], desk.now));
    assert!(unsure(&desk.after(60).await));
    desk.after(60).await;
    assert_eq!(short(&desk.stored(DAY).await), breaches);
}
