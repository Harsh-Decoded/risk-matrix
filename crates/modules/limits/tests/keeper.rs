//! The keeper with live positions against a real PostgreSQL. `scripts/check.sh` starts one and runs these too.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use jiff::civil::{Date, date};
use jiff::{SignedDuration, Timestamp};
use kernel::Segment::NseFo;
use kernel::{Check, State, ist};
use limits::{
    Acknowledgement, Alert, Area, BanStanding, DeltaLine, IndexLimitLine, IndexLook, IndexSide, Keeper, LimitLine,
    Limited, MarketLine, Member, Reason, ReportedTrade, ReportedTrades, RuleLine, Scope, Severity, Sources,
    acknowledge, read_alerts, read_index_limits, read_limits, read_rules, remove_index_limits, remove_limits,
    remove_own_ban, remove_rule, save_index_limits, save_limits, save_own_ban, save_rule, store_ban_list,
    store_delta_open_interest, store_limits, store_open_interest, store_rules, store_volatility,
};
use margin::{
    Choices, ClientMargin, DayFile, FileKind, Margin, Margins, Parts, SegmentMargin, StoredFile, UnderlyingMargin,
    day_files,
};
use market_data::{Mark, Market, News};
use positions::{Opened, OpenedBy, OpeningLine, store_opening};
use reference::{
    Client, ClientFunds, ClientStatus, ClosingLine, ClosingPrices, ContractLine, DayState, FundsLine, Identity, Pan,
    Side, Terms, TradeId, UnderlyingKind, UnderlyingName, finish_day, read_snapshot, set_ad_hoc_funds, store_clients,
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
    newest_market: watch::Sender<Option<Arc<Market>>>,
    positions: positions::Keeper,
    newest_margins: watch::Sender<Option<Arc<Margins>>>,
    newest_trades: watch::Sender<Option<Arc<ReportedTrades>>>,
    limits: Keeper,
    /// Where the margin files are.
    folder: PathBuf,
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
        let folder = temp_folder();
        let market = market(&db, DAY).await;
        let (newest_market, prices) = watch::channel(None);
        let (newest_trades, own_trades) = watch::channel(None);
        let margin_files = folder.clone();
        let sources = Sources { positions: positions.positions(), market: prices, margins, own_trades, margin_files };
        let limits = Keeper::new(db.clone(), sources);
        let now = ist::at(DAY, 10, 0);
        let traded = 0;
        let mut desk =
            Self { db, market, newest_market, positions, newest_margins, newest_trades, limits, folder, now, traded };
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
        self.newest_market.send_replace(Some(Arc::clone(&self.market)));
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
        let sources = Sources {
            positions: self.positions.positions(),
            market: self.newest_market.subscribe(),
            margins: self.newest_margins.subscribe(),
            own_trades: self.newest_trades.subscribe(),
            margin_files: self.folder.clone(),
        };
        self.limits = Keeper::new(self.db.clone(), sources);
    }

    /// The files about banned stocks are read next to the other work, so this goes on until they are there.
    async fn until_bans(&mut self, is_there: impl Fn(&BanStanding) -> bool) -> Vec<Check> {
        for _ in 0..500 {
            let checks = self.step().await;
            let standing = self.limits.standing().borrow().clone();
            if standing.and_then(|s| s.bans.clone()).is_some_and(|b| is_there(&b)) {
                return checks;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the bans are never there");
    }
}

fn temp_folder() -> PathBuf {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("limits-test-{}-{number}", std::process::id()))
}

fn limit(limited: Limited, amount: Decimal) -> LimitLine {
    LimitLine { scope: Scope::Everyone, segment: None, amounts: vec![(limited, amount)], warn_percent: dec!(80) }
}

fn contract(token: i64, identity: Identity) -> ContractLine {
    let terms = Terms {
        token,
        name: None,
        lot_size: 1,
        multiplier: Decimal::ONE,
        tick_size: None,
        units: Decimal::ONE,
        asset_code: None,
    };
    let underlying = UnderlyingName::Other { kind: UnderlyingKind::Index, symbol: "INDEX".into() };
    ContractLine { identity, terms, underlying }
}

/// The future of the day, which settled at what it cost the day before.
async fn contracts(db: &PgPool, day: Date) {
    let contract = contract(FUTURE, Identity::Future { symbol: "INDEX".into(), expiry: date(2027, 1, 28) });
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
    open_with(db, day, clients, 100).await;
}

async fn open_with(db: &PgPool, day: Date, clients: &[&str], quantity: i64) {
    let contract = market(db, day).await.day().days[&NseFo].contracts()[0].id;
    let lines = clients.iter().map(|c| OpeningLine { client: c.to_string(), contract, quantity, cost: dec!(9000) });
    let opened = Opened { lines: lines.collect(), ..Opened::default() };
    store_opening(&mut db.acquire().await.unwrap(), day, OpenedBy::Broker, &opened).await.unwrap();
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

/// A SPAN file with the future of the day, whose index stands at 1000.
async fn span_file(desk: &Desk, made_on: Date) {
    let losses = "<a>1</a>".repeat(16);
    let text = format!(
        "<spanFile><date>{}</date><phyPf><pfId>9</pfId><phy><cId>9</cId><p>1000</p></phy></phyPf>\
         <futPf><pfId>1</pfId><pfCode>INDEX</pfCode><fut><cId>4</cId><pe>20270128</pe><p>1005</p><cvf>1</cvf>\
         <undC><pfId>9</pfId><cId>9</cId></undC><ra>{losses}<d>1</d></ra></fut></futPf>\
         <ccDef><cc>INDEX</cc><pfLink><pfCode>INDEX</pfCode><pfType>FUT</pfType></pfLink></ccDef></spanFile>",
        made_on.strftime("%Y%m%d")
    );
    let file = DayFile { kind: FileKind::Span(NseFo), edition: 4 };
    let stored = StoredFile { file, made_on, name: "made up".into(), hash: made_on.to_string() };
    day_files::store(&mut desk.db.acquire().await.unwrap(), &desk.folder, &stored, text.as_bytes()).await.unwrap();
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r16_r22_a_banned_stock_is_watched_from_day_to_day(db: PgPool) {
    let next = date(2026, 12, 30);
    let mut desk = Desk::new(db, &[("A", Some(dec!(1000)))]).await;
    let names = |standing: &BanStanding| standing.banned.iter().map(|b| b.symbol.to_string()).collect::<Vec<_>>();
    let checks = desk.until_bans(|_| true).await;
    let line = checks.iter().find(|c| c.name == "Banned stocks").unwrap();
    assert_eq!((line.state, line.detail.ends_with("no list of the exchange is loaded")), (State::Warning, true));

    // the list comes while the program runs
    let banned = ["INDEX".to_string()];
    store_ban_list(&mut desk.db.acquire().await.unwrap(), DAY, &banned).await.unwrap();
    desk.until_bans(|b| names(b) == banned).await;
    assert_eq!(short(&desk.stored(DAY).await), [("A", Reason::Banned, Severity::Warning, false)]);
    let bases = async |desk: &Desk| {
        let sql = "SELECT quantities FROM limits.ban_base ORDER BY trading_day";
        sqlx::query_scalar::<_, Vec<i64>>(sql).fetch_all(&desk.db).await.unwrap()
    };
    assert_eq!(bases(&desk).await, [vec![100]]);

    // the client ended the day with more
    span_file(&desk, DAY).await;
    contracts(&desk.db, next).await;
    open_with(&desk.db, next, &["A"], 150).await;
    store_ban_list(&mut desk.db.acquire().await.unwrap(), next, &banned).await.unwrap();
    (desk.market, desk.now) = (market(&desk.db, next).await, ist::at(next, 9, 0));
    let checks = desk.until_bans(|b| names(b) == banned).await;
    assert!(checks.iter().filter(|c| c.name.contains("Ban")).all(|c| c.state == State::Ok), "{checks:?}");
    let mut alerts = desk.stored(next).await;
    alerts.sort_by(|a, b| a.subject.cmp(&b.subject));
    let both = [("A", Reason::Banned, Severity::Breach, false), ("A", Reason::AddedInBan, Severity::Breach, false)];
    assert_eq!(short(&alerts), both);
    let message = "INDEX is in the ban period: 150 bought in futures, 50 more than the 100 allowed, \
                   at the end of 29 Dec 2026; worth ₹50,000, likely penalty ₹5,000";
    assert_eq!(alerts[1].message, message);
    assert_eq!(bases(&desk).await, [vec![100], vec![100]]);

    // the exchange takes the stock off its list
    store_ban_list(&mut desk.db.acquire().await.unwrap(), next, &[]).await.unwrap();
    desk.until_bans(|b| b.banned.is_empty()).await;
    desk.after(30).await;
    let ended = desk.stored(next).await.into_iter().find(|a| a.subject.reason == Reason::Banned).unwrap();
    assert!(ended.ended_at.is_some());
    assert_eq!(bases(&desk).await, [vec![100]]);
    std::fs::remove_dir_all(&desk.folder).unwrap();
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r16_the_desk_bans_a_stock_and_takes_the_ban_back_while_the_program_runs(db: PgPool) {
    let mut desk = Desk::new(db, &[("A", Some(dec!(1000)))]).await;
    let mut db = desk.db.acquire().await.unwrap();
    assert!(save_own_ban(&mut db, "INDEX").await.unwrap());
    assert!(!save_own_ban(&mut db, "INDEX").await.unwrap());
    desk.until_bans(|b| b.banned.len() == 1).await;
    assert_eq!(short(&desk.stored(DAY).await), [("A", Reason::Banned, Severity::Warning, false)]);
    assert!(remove_own_ban(&mut db, "INDEX").await.unwrap());
    assert!(!remove_own_ban(&mut db, "INDEX").await.unwrap());
    // a program that starts now has never known the ban
    desk.restart();
    desk.until_bans(|b| b.banned.is_empty()).await;
    desk.after(30).await;
    assert_eq!(short(&desk.stored(DAY).await), [("A", Reason::Banned, Severity::Warning, true)]);
    let bases = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM limits.ban_base").fetch_one(&desk.db);
    assert_eq!(bases.await.unwrap(), 0);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r25_r27_options_on_an_index_are_watched_through_the_day(db: PgPool) {
    let mut desk = Desk::new(db, &[("A", Some(dec!(1000)))]).await;
    let mut db = desk.db.acquire().await.unwrap();
    // a call that moves like the index itself, worth 5,100 crore of it
    let (expiry, strike, side) = (date(2027, 1, 28), dec!(1), Side::Call);
    let call = contract(20, Identity::Option { symbol: "INDEX".into(), expiry, strike, side });
    store_contracts(&mut db, NseFo, DAY, &[call]).await.unwrap();
    store_volatility(&mut db, date(2026, 12, 28), &[("INDEX".into(), 0.12)]).await.unwrap();
    open_with(&desk.db, DAY, &["A"], 2_040_000).await;
    desk.market = market(&desk.db, DAY).await;
    let is_unsure = |checks: &[Check]| checks.iter().any(|c| c.name == "Checks of index options");
    desk.now = ist::at(DAY, 9, 30);
    assert!(is_unsure(&desk.step().await), "the index has no value yet");
    let newest = async |desk: &mut Desk, hour, minute, value| {
        desk.now = ist::at(DAY, hour, minute);
        desk.market.take(NseFo, &News::Index { symbol: "INDEX".into(), value }, desk.now);
        assert!(!is_unsure(&desk.step().await));
        let of_index = desk.stored(DAY).await.into_iter().filter(|a| a.subject.reason.area() == Area::IndexOptions);
        of_index.map(|a| a.message).next_back()
    };
    assert_eq!(newest(&mut desk, 9, 31, dec!(15000)).await, None);
    // coming close is one thing, and going over it starts the 15 minutes
    assert!(newest(&mut desk, 9, 40, dec!(20000)).await.unwrap().contains("81.6 % of the"));
    assert!(newest(&mut desk, 10, 0, dec!(25000)).await.unwrap().contains("still over at 10:15"));
    let look = async |desk: &mut Desk, hour, minute| {
        desk.now = ist::at(DAY, hour, minute);
        let news = News::Index { symbol: "INDEX".into(), value: dec!(25000) };
        desk.market.take(NseFo, &news, desk.now);
        let checks = desk.step().await;
        let found = |a: &Alert| match a.subject.reason {
            Reason::IndexOptions(side, look) => Some((side, look, a.severity, a.ended_at.is_some())),
            _ => None,
        };
        (desk.stored(DAY).await.iter().filter_map(found).collect::<Vec<_>>(), checks)
    };
    let net = |severity, has_ended| (IndexSide::Net, IndexLook::DuringTheDay, severity, has_ended);
    let (alerts, checks) = look(&mut desk, 10, 0).await;
    assert_eq!(alerts, [net(Severity::Warning, false)]);
    let line = checks.iter().find(|c| c.name == "Index options").unwrap();
    assert_eq!((line.state, line.detail.as_str()), (State::Ok, "1 holder"));
    let standing = desk.limits.standing().borrow().clone().unwrap();
    let position = &standing.index_options[0];
    assert_eq!((&*position.who, &*position.symbol, position.price), ("A", "INDEX", Some(dec!(25000))));
    assert_eq!(position.sides[0].value, dec!(51000000000));
    assert_eq!(look(&mut desk, 10, 15).await.0, [net(Severity::Breach, false)]);

    // the desk's own limit counts from the next look on, and no longer when it is taken back
    let crores = [None, Some(dec!(3000)), None, None];
    let own = IndexLimitLine { scope: Scope::Client("A".into()), index: Some("INDEX".into()), crores };
    save_index_limits(&mut db, &IndexLimitLine { crores: [Some(dec!(1)), None, None, None], ..own.clone() })
        .await
        .unwrap();
    save_index_limits(&mut db, &own).await.unwrap();
    assert_eq!(read_index_limits(&mut db).await.unwrap(), std::slice::from_ref(&own));
    let long = |severity, has_ended| (IndexSide::Long, IndexLook::DuringTheDay, severity, has_ended);
    let expected = [net(Severity::Breach, false), long(Severity::Warning, false)];
    assert_eq!(look(&mut desk, 10, 16).await.0, expected);
    assert!(remove_index_limits(&mut db, &own.scope, own.index.as_deref()).await.unwrap());
    assert!(!remove_index_limits(&mut db, &own.scope, own.index.as_deref()).await.unwrap());
    // within again, and named until a second look could no longer find it over the limit
    assert_eq!(look(&mut desk, 10, 17).await.0, expected);
    for minute in [40, 41] {
        look(&mut desk, 10, minute).await;
    }
    let ended = long(Severity::Warning, true);
    assert_eq!(look(&mut desk, 10, 42).await.0, [net(Severity::Breach, false), ended]);

    // what is open stays open over a restart and after the last look
    desk.restart();
    let end = |severity| (IndexSide::Net, IndexLook::EndOfDay, severity, false);
    let expected = [net(Severity::Breach, false), ended, end(Severity::Warning)];
    assert_eq!(look(&mut desk, 14, 50).await.0, expected);
    let expected = [net(Severity::Breach, false), ended, end(Severity::Breach)];
    assert_eq!(look(&mut desk, 16, 0).await.0, expected);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r24_the_delta_open_interest_of_the_exchange_is_limited(db: PgPool) {
    let mut desk = Desk::new(db, &[("A", Some(dec!(1000)))]).await;
    let mut db = desk.db.acquire().await.unwrap();
    store_limits(&mut db, &[limit(Limited::DeltaOpenInterest, dec!(1000))]).await.unwrap();
    let state = |checks: &[Check]| checks.iter().find(|c| c.name == "Delta open interest").map(|c| c.state);
    assert_eq!(state(&desk.after(1).await), Some(State::Warning), "there is no list");
    let line = |quantity| DeltaLine { trade_id: "A".into(), symbol: "INDEX".into(), quantity };
    let before = date(2026, 12, 28);
    store_delta_open_interest(&mut db, before, Member::Trading, &[line(dec!(900.5))]).await.unwrap();
    assert_eq!(state(&desk.after(1).await), Some(State::Ok));
    let delta = Reason::Limit(Limited::DeltaOpenInterest);
    assert_eq!(short(&desk.stored(DAY).await), [("A", delta, Severity::Warning, false)]);
    // the clearing member's figure counts before the trading member's
    store_delta_open_interest(&mut db, before, Member::Clearing, &[line(dec!(-1200.7))]).await.unwrap();
    desk.after(1).await;
    let alerts = desk.stored(DAY).await;
    assert_eq!(short(&alerts), [("A", delta, Severity::Breach, false)]);
    assert_eq!(alerts[0].message, "INDEX: 1,200 open in futures by the exchange's count, limit 1000");
}

fn rule(name: &'static str, figure: &'static str, condition: &'static str) -> RuleLine {
    let field = |field: &str| match field {
        "name" => Some(name),
        "figure" => Some(figure),
        "condition" => Some(condition),
        _ => None,
    };
    RuleLine::read(field).unwrap()
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r28_a_rule_of_the_desk_has_alerts_like_a_limit(db: PgPool) {
    let mut desk = Desk::new(db, &[("A", Some(dec!(1000000)))]).await;
    let mut db = desk.db.acquire().await.unwrap();
    let detail = |checks: &[Check], name: &str| {
        checks.iter().find(|c| c.name == name).map(|c| (c.state, c.detail.clone())).unwrap_or((State::Ok, "".into()))
    };
    store_rules(&mut db, &[rule("Exposure", "gross_exposure", "> 9500"), rule("Loss", "mtm", "< 0")]).await.unwrap();
    // the price is 100, and the day began at 90
    assert_eq!(detail(&desk.after(1).await, "Rules"), (State::Ok, "2 rules".into()));
    let ids: Vec<(i64, String)> = read_rules(&mut db).await.unwrap().into_iter().map(|r| (r.id, r.line.name)).collect();
    let raised = desk.stored(DAY).await;
    assert_eq!(short(&raised), [("A", Reason::Rule(ids[0].0), Severity::Warning, false)]);
    assert_eq!(raised[0].message, "Exposure: gross exposure ₹10,000 (rule: > ₹9,500)");

    // the alert goes on when the list is loaded again, and neither the letters of the name nor the condition matter
    let louder = RuleLine { severity: Severity::Breach, ..rule("EXPOSURE", "gross_exposure", "> 9600") };
    store_rules(&mut db, &[louder]).await.unwrap();
    desk.after(1).await;
    let louder = desk.stored(DAY).await;
    assert_eq!(short(&louder), [("A", Reason::Rule(ids[0].0), Severity::Breach, false)]);
    assert_eq!(louder[0].raised_at, raised[0].raised_at);
    assert_eq!(read_rules(&mut db).await.unwrap().len(), 1, "the other one was not in the new list");

    // without the rule there is nothing to be alerted of
    assert!(remove_rule(&mut db, "exposure").await.unwrap());
    assert!(!remove_rule(&mut db, "exposure").await.unwrap());
    desk.after(1).await;
    desk.after(30).await;
    assert_eq!(short(&desk.stored(DAY).await), [("A", Reason::Rule(ids[0].0), Severity::Breach, true)]);

    // the market-wide limits come with the files of the day, also after the rule
    save_rule(&mut db, &rule("Stock", "underlying_open_interest_percent", ">= 1")).await.unwrap();
    assert_eq!(detail(&desk.after(1).await, "Market-wide limits").0, State::Warning, "there are none");
    let market = MarketLine { symbol: "INDEX".into(), quantity: 0, market_wide_limit: 5000 };
    store_open_interest(&mut db, date(2026, 12, 28), &[market]).await.unwrap();
    assert_eq!(detail(&desk.after(1).await, "Market-wide limits").0, State::Ok);
    let message = desk.stored(DAY).await.pop().unwrap().message;
    assert_eq!(message, "Stock: open interest of the market-wide limit in INDEX 2 % (rule: >= 1 %)");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r31_trades_with_both_sides_ours_have_alerts_that_last_for_the_day(db: PgPool) {
    let mut desk = Desk::new(db, &[("A", Some(dec!(1000))), ("B", Some(dec!(1000)))]).await;
    let contract = desk.market.day().days[&NseFo].contracts()[0].id;
    let trade = |number: &str, buyer: &str, seller: &str| ReportedTrade {
        contract,
        number: number.into(),
        buyer: buyer.into(),
        seller: seller.into(),
    };
    let publish = |desk: &Desk, trades: &[ReportedTrade]| {
        desk.newest_trades.send_replace(Some(Arc::new(ReportedTrades { day: DAY, trades: trades.to_vec() })));
    };
    publish(&desk, &[trade("7", "A", "A"), trade("8", "A", "X9")]);
    desk.after(1).await;
    let (own, cross) = (Reason::SelfTrade, Reason::CrossTrade);
    let raised = desk.stored(DAY).await;
    let expected = [
        ("A", own, Severity::Warning, false),
        ("A", cross, Severity::Warning, false),
        ("X9", cross, Severity::Warning, false),
    ];
    assert_eq!(short(&raised), expected);
    let message = "NSE F&O INDEX 28 Jan 2027 future: on both sides of a trade once, last in trade 7";
    assert_eq!(raised[0].message, message);

    // after a restart they are not over before the trades are read again
    desk.newest_trades.send_replace(None);
    desk.restart();
    desk.after(100).await;
    desk.after(100).await;
    assert_eq!(desk.stored(DAY).await, raised);
    // nothing new was traded, and the past stays as it was
    publish(&desk, &[trade("7", "A", "A"), trade("8", "A", "X9")]);
    desk.after(100).await;
    desk.after(100).await;
    assert_eq!(desk.stored(DAY).await, raised);

    // a trade that is no longer in its file never happened
    publish(&desk, &[trade("7", "A", "A"), trade("9", "A", "A")]);
    desk.after(1).await;
    desk.after(30).await;
    let after = desk.stored(DAY).await;
    let is_over: Vec<bool> = after.iter().map(|a| a.ended_at.is_some()).collect();
    assert_eq!(is_over, [false, true, true]);
    assert!(after[0].message.ends_with("2 times, last in trade 9"), "{}", after[0].message);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r32_a_client_who_was_closed_and_somebody_unknown_have_a_warning(db: PgPool) {
    let mut desk = Desk::new(db, &[("A", Some(dec!(1000000)))]).await;
    open(&desk.db, DAY, &["A", "X9"]).await;
    let closed = Client {
        code: "A".into(),
        name: "A".into(),
        status: ClientStatus::Closed,
        pan: Some(Pan::new("ABCDE1234A").unwrap()),
        broker_account: None,
        trade_ids: vec![TradeId::everywhere("A")],
    };
    store_clients(&mut desk.db.acquire().await.unwrap(), None, Some(&[closed])).await.unwrap();
    desk.market = market(&desk.db, DAY).await;
    desk.price(dec!(100)).await;
    let mut alerts = desk.stored(DAY).await;
    alerts.retain(|a| a.subject.reason != Reason::FundsMissing);
    alerts.sort_by(|a, b| a.subject.cmp(&b.subject));
    let warning = Severity::Warning;
    let expected = [("A", Reason::ClosedClient, warning, false), ("X9", Reason::UnknownClient, warning, false)];
    assert_eq!(short(&alerts), expected);
}
