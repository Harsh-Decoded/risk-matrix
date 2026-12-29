//! The keeper with real files of trades against a real PostgreSQL. `scripts/check.sh` starts one and runs these too.

use std::fmt::Write;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use jiff::Timestamp;
use jiff::civil::{Date, date};
use kernel::Segment::NseFo;
use kernel::{Check, State, ist};
use market_data::{Mark, Market, News};
use positions::{Keeper, Opened, OpenedBy, OpeningLine, TotalOf, store_opening};
use reference::{
    ContractLine, DayState, Finder, Identity, Terms, UnderlyingKind, UnderlyingName, finish_day, read_snapshot,
    store_contracts,
};
use rust_decimal::{Decimal, dec};
use sqlx::PgPool;
use trades::{Follower, sources};

const DAY: Date = date(2026, 12, 29);
const FUTURE: i64 = 10;

const SETTINGS: &str = "
    [One]
    segment = NSEFO
    file = one/%Y%m%d.txt
    fields = 6
    trade number = 1
    trade id = 2
    side = 3
    buy = B
    sell = S
    quantity = 4
    price = 5
    token = 6";

/// A day with one future, a folder for the file of an order system, and prices.
struct Desk {
    db: PgPool,
    shares: PathBuf,
    follower: Follower,
    market: Arc<Market>,
    now: Timestamp,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.shares);
    }
}

impl Desk {
    async fn new(db: PgPool) -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let name = format!("keeper-{}-{}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed));
        let shares = std::env::temp_dir().join(name);
        fs::create_dir_all(shares.join("one")).unwrap();
        let contract = ContractLine {
            identity: Identity::Future { symbol: "NIFTY".into(), expiry: DAY },
            terms: Terms {
                token: FUTURE,
                name: None,
                lot_size: 1,
                multiplier: Decimal::ONE,
                tick_size: None,
                units: Decimal::ONE,
                asset_code: None,
            },
            underlying: UnderlyingName::Other { kind: UnderlyingKind::Index, symbol: "NIFTY".into() },
        };
        let mut tx = db.begin().await.unwrap();
        store_contracts(&mut tx, NseFo, DAY, &[contract]).await.unwrap();
        finish_day(&mut tx, DAY, &[(NseFo, DayState::Ready)]).await.unwrap();
        tx.commit().await.unwrap();
        let snapshot = Arc::new(read_snapshot(&mut db.acquire().await.unwrap(), DAY).await.unwrap());
        let follower = Follower::new(sources(SETTINGS).unwrap().remove(0), shares.clone(), db.clone());
        let market = Arc::new(Market::new(snapshot));
        let desk = Self { db, shares, follower, market, now: ist::at(DAY, 10, 0) };
        desk.price(dec!(100), 1);
        desk
    }

    fn price(&self, price: Decimal, total: u64) {
        let mark = Mark::Quantity(total.try_into().unwrap());
        self.market.take(NseFo, &News::Trade { token: FUTURE, price, mark }, self.now);
    }

    /// Positions of 90 each.
    async fn open(&self, positions: &[(&str, i64)]) {
        let contract = self.market.day().days[&NseFo].contracts()[0].id;
        let line = |(client, quantity): &(&str, i64)| OpeningLine {
            client: client.to_string(),
            contract,
            quantity: *quantity,
            cost: Decimal::from(quantity * 90),
        };
        let opened = Opened { lines: positions.iter().map(line).collect(), ..Opened::default() };
        store_opening(&mut self.db.acquire().await.unwrap(), DAY, OpenedBy::Broker, &opened).await.unwrap();
    }

    async fn trades(&mut self, lines: &str) {
        fs::write(self.shares.join("one/20261229.txt"), lines).unwrap();
        let finder = Arc::new(Finder::new(Arc::clone(self.market.day())));
        while self.follower.step(Some(&finder), self.now).await.more {}
    }

    async fn step(&self, keeper: &mut Keeper) -> Vec<Check> {
        keeper.step(Some(&self.market), self.now).await
    }
}

fn day_mtm(keeper: &Keeper, client: &str) -> Decimal {
    let of = TotalOf::Client(client.into());
    keeper.positions().read(|live| live.total(&of).unwrap().money.day_mtm).unwrap()
}

fn net(keeper: &Keeper, client: &str) -> i64 {
    let book = keeper.positions().book().borrow().clone().unwrap();
    book.client(client).unwrap().holdings[0].net()
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e5_there_are_no_positions_before_the_opening_file_of_the_day(db: PgPool) {
    let mut desk = Desk::new(db).await;
    let mut keeper = Keeper::new(desk.db.clone());
    assert_eq!(keeper.step(None, desk.now).await[0].state, State::Waiting);
    desk.trades("1,T1,B,5,100,10\n").await;
    let checks = desk.step(&mut keeper).await;
    assert_eq!(checks[0].detail, "the opening file of 29 Dec 2026 is not loaded, so there are no positions");
    assert!(checks[0].state == State::Warning && keeper.positions().read(|_| ()).is_none());
    assert!(keeper.positions().book().borrow().is_none());

    desk.open(&[("C1", 10)]).await;
    let checks = desk.step(&mut keeper).await;
    assert_eq!(checks[0].detail, "29 Dec 2026: positions 2, clients 2, trades 1");
    assert_eq!(checks[1].detail, "C1, T1: no client in the list has them");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a3_a_new_trade_and_a_new_price_are_in_the_figures_after_the_next_step(db: PgPool) {
    let mut desk = Desk::new(db).await;
    desk.open(&[("C1", 10)]).await;
    let mut keeper = Keeper::new(desk.db.clone());
    desk.step(&mut keeper).await;
    let mut book = keeper.positions().book();
    book.mark_unchanged();
    // what was carried in has no price of the day before, so its gain starts from the 90 it cost
    assert_eq!((net(&keeper, "C1"), day_mtm(&keeper, "C1")), (10, dec!(100)));

    desk.trades("1,C1,S,4,101,10\n").await;
    desk.step(&mut keeper).await;
    assert!(book.has_changed().unwrap());
    assert_eq!((net(&keeper, "C1"), day_mtm(&keeper, "C1")), (6, dec!(104)));
    book.mark_unchanged();

    desk.price(dec!(102), 2);
    desk.step(&mut keeper).await;
    assert_eq!(day_mtm(&keeper, "C1"), dec!(116));
    assert!(!book.has_changed().unwrap(), "a price does not change who holds what");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn t7_a_line_that_waits_for_its_contract_marks_the_client_at_once(db: PgPool) {
    let mut desk = Desk::new(db).await;
    desk.open(&[("C1", 10)]).await;
    let mut keeper = Keeper::new(desk.db.clone());
    desk.step(&mut keeper).await;
    desk.trades("1,C1,S,4,101,999\n").await;
    let checks = desk.step(&mut keeper).await;
    assert!(checks.iter().any(|c| c.detail == "C1: some of their lines have no contract that is known"), "{checks:?}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e1_a_source_without_a_file_makes_every_position_uncertain_until_it_is_there(db: PgPool) {
    let mut desk = Desk::new(db).await;
    desk.open(&[("C1", 10)]).await;
    let mut keeper = Keeper::new(desk.db.clone());
    let mut book = keeper.positions().book();
    desk.step(&mut keeper).await;
    assert!(book.borrow_and_update().as_ref().unwrap().missing_sources.is_empty());

    let finder = Arc::new(Finder::new(Arc::clone(desk.market.day())));
    desk.follower.step(Some(&finder), desk.now).await;
    let checks = desk.step(&mut keeper).await;
    let missing = checks.iter().find(|c| c.name == "Missing trades").unwrap();
    assert_eq!(missing.state, State::Warning);
    assert!(missing.detail.starts_with("One: "), "{missing:?}");
    assert!(book.has_changed().unwrap());
    assert_eq!(book.borrow_and_update().as_ref().unwrap().missing_sources, ["One"]);

    desk.trades("").await;
    let checks = desk.step(&mut keeper).await;
    assert!(checks.iter().all(|c| c.name != "Missing trades"), "{checks:?}");
    assert!(book.borrow_and_update().as_ref().unwrap().missing_sources.is_empty());
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn o5_a_corrected_opening_file_takes_the_place_of_the_earlier_one(db: PgPool) {
    let mut desk = Desk::new(db).await;
    desk.open(&[("C1", 10), ("C2", 1)]).await;
    desk.trades("1,C1,S,4,101,10\n").await;
    let mut keeper = Keeper::new(desk.db.clone());
    desk.step(&mut keeper).await;
    let restated = |keeper: &Keeper| keeper.positions().book().borrow().as_ref().unwrap().clients[0].restated;
    let before = restated(&keeper);
    desk.open(&[("C1", 20)]).await;
    desk.step(&mut keeper).await;
    assert_eq!(net(&keeper, "C1"), 16);
    assert_ne!(restated(&keeper), before);
    assert_eq!(keeper.positions().book().borrow().as_ref().unwrap().clients.len(), 1);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e8_without_the_database_the_figures_follow_the_prices(db: PgPool) {
    let desk = Desk::new(db).await;
    desk.open(&[("C1", 10)]).await;
    let own = PgPool::connect_with((*desk.db.connect_options()).clone()).await.unwrap();
    let mut keeper = Keeper::new(own.clone());
    desk.step(&mut keeper).await;
    own.close().await;
    desk.price(dec!(103), 2);
    let checks = desk.step(&mut keeper).await;
    let last = checks.last().unwrap();
    assert!(last.state == State::Warning && last.detail.contains("the database cannot be read"), "{checks:?}");
    assert_eq!(day_mtm(&keeper, "C1"), dec!(130));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a5_after_a_restart_all_figures_are_back_within_30_seconds_and_the_same(db: PgPool) {
    const CLIENTS: usize = 500;
    let mut desk = Desk::new(db).await;
    let codes: Vec<String> = (0..CLIENTS).map(|c| format!("C{c}")).collect();
    let opening: Vec<_> = codes.iter().zip(1..).map(|(c, quantity)| (c.as_str(), quantity)).collect();
    desk.open(&opening).await;
    let mut keeper = Keeper::new(desk.db.clone());
    desk.step(&mut keeper).await;
    let mut lines = String::new();
    for number in 1..=50_000_usize {
        let side = if number.is_multiple_of(3) { "S" } else { "B" };
        writeln!(lines, "{number},C{},{side},{},{}.05,10", number % CLIENTS, number % 7 + 1, 95 + number % 10).unwrap();
        if number == 20_000 {
            desk.trades(&lines).await;
            desk.step(&mut keeper).await;
        }
    }
    desk.trades(&lines).await;
    desk.step(&mut keeper).await;

    let started = Instant::now();
    let mut again = Keeper::new(desk.db.clone());
    let checks = desk.step(&mut again).await;
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
    assert_eq!(checks[0].detail, "29 Dec 2026: positions 500, clients 500, trades 50000");
    let figures = |keeper: &Keeper| {
        let all = |live: &positions::Live| {
            let of = |c: &String| live.totals_of(c).into_iter().map(|(of, t)| (of.clone(), *t)).collect::<Vec<_>>();
            codes.iter().flat_map(of).collect::<Vec<_>>()
        };
        keeper.positions().read(all).unwrap()
    };
    assert_eq!(figures(&again), figures(&keeper));
}
