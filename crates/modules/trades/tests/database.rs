//! Followers with real files against a real PostgreSQL. `scripts/check.sh` starts one and runs these too.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use jiff::civil::{Date, date};
use jiff::{SignedDuration, Timestamp};
use kernel::Segment::NseFo;
use kernel::{Segment, State, ist};
use reference::{
    ContractLine, DayState, Finder, Identity, Terms, UnderlyingKind, UnderlyingName, finish_day, read_snapshot,
    store_contracts,
};
use rust_decimal::{Decimal, dec};
use sqlx::PgPool;
use trades::*;

const DAY: Date = date(2026, 12, 29);

fn future(symbol: &str, token: i64) -> ContractLine {
    ContractLine {
        identity: Identity::Future { symbol: symbol.into(), expiry: DAY },
        terms: Terms {
            token,
            name: None,
            lot_size: 1,
            multiplier: Decimal::ONE,
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        },
        underlying: UnderlyingName::Other { kind: UnderlyingKind::Index, symbol: symbol.into() },
    }
}

/// The desk with its shares and its loaded day.
struct Desk {
    db: PgPool,
    shares: PathBuf,
    finder: Arc<Finder>,
    now: Timestamp,
}

const SETTINGS: &str = "
    [One]
    segment = NSEFO
    file = one/%Y%m%d.txt
    fields = 7
    trade number = 1
    trade id = 2
    side = 3
    buy = B
    sell = S
    quantity = 4
    price = 5
    token = 6
    time = 7 as %H:%M:%S

    [Two]
    segment = NSEFO
    file = two/%Y%m%d.txt
    fields = 7
    trade number = 1
    trade id = 2
    side = 3
    buy = B
    sell = S
    quantity = 4
    price = 5
    token = 6
    time = 7 as %H:%M:%S";

impl Desk {
    async fn new(db: PgPool) -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let name = format!("trades-desk-{}-{}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed));
        let shares = std::env::temp_dir().join(name);
        for folder in ["one", "two"] {
            fs::create_dir_all(shares.join(folder)).unwrap();
        }
        let finder = Self::load(&db, DAY, &[future("NIFTY", 10), future("BANKNIFTY", 20)]).await;
        Self { db, shares, finder, now: ist::at(DAY, 10, 0) }
    }

    async fn load(db: &PgPool, day: Date, lines: &[ContractLine]) -> Arc<Finder> {
        let mut tx = db.begin().await.unwrap();
        store_contracts(&mut tx, NseFo, day, lines).await.unwrap();
        finish_day(&mut tx, day, &[(NseFo, DayState::Ready)]).await.unwrap();
        tx.commit().await.unwrap();
        let snapshot = read_snapshot(&mut db.acquire().await.unwrap(), day).await.unwrap();
        Arc::new(Finder::new(Arc::new(snapshot)))
    }

    fn file(&self, folder: &str) -> PathBuf {
        self.shares.join(folder).join("20261229.txt")
    }

    fn write(&self, folder: &str, lines: &[&str]) {
        fs::write(self.file(folder), lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
    }

    fn follower(&self, settings: &str, at: usize) -> Follower {
        Follower::new(sources(settings).unwrap().swap_remove(at), self.shares.clone(), self.db.clone())
    }

    fn one(&self) -> Follower {
        self.follower(SETTINGS, 0)
    }

    fn two(&self) -> Follower {
        self.follower(SETTINGS, 1)
    }

    async fn step(&self, follower: &mut Follower) -> (State, String) {
        let check = follower.step(Some(&self.finder), self.now).await.check;
        (check.state, check.detail)
    }

    /// Trade ID, quantity below zero for a sale, and what became of it.
    async fn changes(&self, after: i64) -> Vec<(String, i64, Standing)> {
        let changes = changes(&mut self.db.acquire().await.unwrap(), DAY, after).await.unwrap();
        let signed = |c: &TradeChange| if c.side == Side::Buy { c.quantity } else { -c.quantity };
        changes.iter().map(|c| (c.trade_id.clone(), signed(c), c.standing)).collect()
    }

    async fn missing(&self) -> Vec<String> {
        gaps(&mut self.db.acquire().await.unwrap(), DAY).await.unwrap().sources
    }

    async fn last_change(&self) -> i64 {
        last_change(&mut self.db.acquire().await.unwrap()).await.unwrap()
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.shares);
    }
}

fn is(trade_id: &str, quantity: i64, standing: Standing) -> (String, i64, Standing) {
    (trade_id.into(), quantity, standing)
}

const A: &str = "1,A,B,50,100.5,10,09:15:01";
const B: &str = "2,B,S,30,100.5,10,09:15:02";
const C: &str = "3,C,B,10,200,20,";

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn t1_lines_become_trades_and_the_rest_is_listed(db: PgPool) {
    let desk = Desk::new(db).await;
    desk.write("one", &[A, B, C, "4,D,B,x,1,10,"]);
    let (state, detail) = desk.step(&mut desk.one()).await;
    assert_eq!(state, State::Warning);
    assert_eq!(detail, "one/20261229.txt: 3 trades, the last at 09:15:02; 1 have no time; 1 lines are left out");
    let counts = Standing::Counts;
    assert_eq!(desk.changes(0).await, [is("A", 50, counts), is("B", -30, counts), is("C", 10, counts)]);
    let listed = left_out(&mut desk.db.acquire().await.unwrap(), DAY, None).await.unwrap();
    let line = LineLeftOut {
        source: "One".into(),
        file_name: "one/20261229.txt".into(),
        line: 4,
        reason: "the quantity is not a number above zero".into(),
        is_waiting: false,
        text: "4,D,B,x,1,10,".into(),
    };
    assert_eq!(listed, [line]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e10_after_a_restart_reading_goes_on_where_it_stopped(db: PgPool) {
    let desk = Desk::new(db).await;
    desk.write("one", &[A]);
    desk.step(&mut desk.one()).await;
    let before = desk.last_change().await;
    desk.write("one", &[A, B]);
    let mut again = desk.one();
    desk.step(&mut again).await;
    assert_eq!(desk.changes(before).await, [is("B", -30, Standing::Counts)]);
    let before = desk.last_change().await;
    desk.step(&mut again).await;
    desk.step(&mut desk.one()).await;
    assert_eq!(desk.last_change().await, before, "nothing new, nothing changed");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn t8_a_step_that_breaks_off_leaves_nothing_behind(db: PgPool) {
    let desk = Desk::new(db).await;
    let mut one = desk.one();
    desk.write("one", &[A, "wrong"]);
    // the lines left out are saved after the trades
    sqlx::query("ALTER TABLE trades.left_out ADD CONSTRAINT broken CHECK (false)").execute(&desk.db).await.unwrap();
    let (state, detail) = desk.step(&mut one).await;
    assert_eq!(state, State::Warning);
    assert!(detail.starts_with("the database does not take the trades: "), "{detail}");
    assert!(desk.changes(0).await.is_empty());
    sqlx::query("ALTER TABLE trades.left_out DROP CONSTRAINT broken").execute(&desk.db).await.unwrap();
    desk.step(&mut one).await;
    assert_eq!(desk.changes(0).await, [is("A", 50, Standing::Counts)]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn t8_two_programs_that_read_one_file_do_not_count_it_twice(db: PgPool) {
    let desk = Desk::new(db).await;
    let (mut first, mut second) = (desk.one(), desk.one());
    desk.write("one", &[]);
    desk.step(&mut first).await;
    desk.step(&mut second).await;
    let without_number = &A[1..];
    desk.write("one", &[without_number]);
    desk.step(&mut first).await;
    let (state, _) = desk.step(&mut second).await;
    assert_eq!(state, State::Warning);
    assert_eq!(desk.step(&mut second).await.0, State::Ok);
    assert_eq!(desk.changes(0).await, [is("A", 50, Standing::Counts)]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn t5_a_file_written_again_replaces_what_is_no_longer_in_it(db: PgPool) {
    let mut desk = Desk::new(db).await;
    let mut one = desk.one();
    desk.write("one", &[A, B, "wrong"]);
    desk.step(&mut one).await;
    let before = desk.last_change().await;

    // half of it is there: the trades stay until the system is done
    desk.write("one", &[B]);
    assert_eq!(
        desk.step(&mut one).await,
        (
            State::Warning,
            "one/20261229.txt is written again; until then 2 trades, the last at 09:15:02; 1 lines are left out".into()
        )
    );
    assert_eq!(desk.last_change().await, before);
    desk.now += SignedDuration::from_secs(5);
    desk.step(&mut one).await;
    assert_eq!(desk.changes(before).await, [is("A", 50, Standing::Replaced)], "B only has another line now");

    let before = desk.last_change().await;
    desk.write("one", &[C, A, B]);
    assert!(one.step(Some(&desk.finder), desk.now).await.more);
    assert_eq!(desk.changes(before).await, [is("C", 10, Standing::Counts), is("A", 50, Standing::Counts)]);
    assert_eq!(desk.step(&mut one).await.0, State::Ok);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn t3_a_trade_from_two_sources_counts_once(db: PgPool) {
    let desk = Desk::new(db).await;
    let (mut one, mut two) = (desk.one(), desk.two());
    desk.write("one", &[A, B]);
    desk.write("two", &["1,A,B,60,100.5,10,09:15:01", B, C]);
    desk.step(&mut one).await;
    let (_, detail) = desk.step(&mut two).await;
    assert_eq!(
        detail,
        "two/20261229.txt: 3 trades, the last at 09:15:02; 2 of them count from another file; 1 have no time"
    );
    let found = disagreements(&mut desk.db.acquire().await.unwrap(), DAY).await.unwrap();
    assert_eq!(found.len(), 1, "E4: only the trade with two quantities");
    assert_eq!((found[0].source.as_str(), found[0].quantity), ("One", 50));
    assert_eq!((found[0].other_source.as_str(), found[0].other_quantity, found[0].other_line), ("Two", 60, 1));

    // the source that counts drops the trade
    let before = desk.last_change().await;
    desk.write("one", &[B, "9,Z,B,1,1,20,09:20:00", "8,Z,B,1,1,20,09:20:00"]);
    desk.step(&mut one).await;
    let (counts, replaced) = (Standing::Counts, Standing::Replaced);
    assert_eq!(
        desk.changes(before).await,
        [is("A", 50, replaced), is("A", 60, counts), is("Z", 1, counts), is("Z", 1, counts)]
    );
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn t7_a_line_with_an_unknown_contract_becomes_a_trade_after_the_next_load(db: PgPool) {
    let mut desk = Desk::new(db).await;
    let mut one = desk.one();
    desk.write("one", &["5,NEW,B,5,10,30,09:16:00", "6,NEW,B,5,10,31,09:16:00"]);
    let (state, detail) = desk.step(&mut one).await;
    assert_eq!(
        (state, detail.as_str()),
        (State::Warning, "one/20261229.txt: no trade yet; 2 lines wait for their contract")
    );
    let mut db = desk.db.acquire().await.unwrap();
    let new = || WaitingLine { segment: Some(NseFo), trade_id: "NEW".into() };
    assert_eq!(gaps(&mut db, DAY).await.unwrap().waiting, [new(), new()]);
    desk.finder =
        Desk::load(&desk.db, DAY, &[future("NIFTY", 10), future("BANKNIFTY", 20), future("FINNIFTY", 30)]).await;
    desk.step(&mut one).await;
    assert_eq!(desk.changes(0).await, [is("NEW", 5, Standing::Counts)]);
    assert_eq!(gaps(&mut db, DAY).await.unwrap().waiting, [new()]);
    let listed = left_out(&mut db, DAY, None).await.unwrap();
    assert_eq!((listed.len(), listed[0].line), (1, 2));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e1_a_file_that_is_not_there_is_named_and_tried_again(db: PgPool) {
    let mut desk = Desk::new(db).await;
    let mut one = desk.one();
    let missing = "one/20261229.txt is not there";
    desk.now = ist::at(DAY, 8, 0);
    assert_eq!(desk.step(&mut one).await, (State::Waiting, missing.into()), "before the market opens");
    desk.now = ist::at(DAY, 10, 0);
    assert_eq!(desk.step(&mut one).await, (State::Warning, missing.into()));
    desk.write("one", &[A]);
    assert_eq!(desk.step(&mut one).await.0, State::Ok);
    fs::remove_file(desk.file("one")).unwrap();
    let (state, detail) = desk.step(&mut one).await;
    assert_eq!((state, detail), (State::Warning, format!("{missing}; 1 trades, the last at 09:15:01")));
    desk.now = ist::at(DAY, 16, 0);
    assert_eq!(desk.step(&mut one).await.0, State::Waiting, "after the close nothing more is expected");
    let nothing = one.step(None, desk.now).await.check;
    assert_eq!((nothing.state, nothing.detail.as_str()), (State::Waiting, "no trading day of NSE F&O is loaded yet"));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e1_core_learns_which_source_is_missing_once_the_market_is_open(db: PgPool) {
    let mut desk = Desk::new(db).await;
    let (mut one, mut two) = (desk.one(), desk.two());
    let mut now = desk.last_change().await;
    for (hour, folder, missing) in
        [(8, "", &["", ""][..0]), (10, "one", &["Two"]), (16, "", &["Two"]), (17, "two", &[])]
    {
        desk.now = ist::at(DAY, hour, 0);
        if !folder.is_empty() {
            desk.write(folder, &[]);
        }
        desk.step(&mut one).await;
        desk.step(&mut two).await;
        assert_eq!(desk.missing().await, missing, "at {hour}");
        let before = std::mem::replace(&mut now, desk.last_change().await);
        assert_eq!(now > before, hour != 16, "core looks only when something is new, at {hour}");
        desk.step(&mut two).await;
        assert_eq!(desk.last_change().await, now, "the same is not said twice");
    }
    fs::remove_file(desk.file("one")).unwrap();
    desk.now = ist::at(DAY, 11, 0);
    desk.step(&mut one).await;
    assert_eq!(desk.missing().await, ["One"]);
    forget_other_files(&desk.db, &sources(SETTINGS).unwrap()[1..], &desk.finder).await.unwrap();
    assert!(desk.missing().await.is_empty(), "nobody waits for a source that is not set up any more");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r13_what_was_missing_from_a_day_stays_known_when_the_next_one_has_begun(db: PgPool) {
    let mut desk = Desk::new(db).await;
    let (mut one, mut two) = (desk.one(), desk.two());
    desk.write("one", &[A]);
    desk.step(&mut one).await;
    desk.step(&mut two).await;
    let mut db = desk.db.acquire().await.unwrap();
    let version = version_of(&mut db, DAY, NseFo).await.unwrap();
    assert_eq!(gaps_of(&mut db, DAY, NseFo).await.unwrap().sources, ["Two"]);
    assert!(gaps_of(&mut db, DAY, Segment::Mcx).await.unwrap().sources.is_empty(), "each segment by itself");

    desk.now = ist::at(DAY.tomorrow().unwrap(), 8, 0);
    desk.step(&mut one).await;
    desk.step(&mut two).await;
    assert_eq!(gaps_of(&mut db, DAY, NseFo).await.unwrap().sources, ["Two"]);
    assert_eq!(version_of(&mut db, DAY, NseFo).await.unwrap(), version, "nothing of the day has changed");
    assert_ne!(version_of(&mut db, DAY, Segment::Mcx).await.unwrap(), version);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r12_a_trade_that_comes_or_changes_after_its_day_is_read(db: PgPool) {
    let desk = Desk::new(db).await;
    desk.write("one", &[A]);
    desk.step(&mut desk.one()).await;
    let later = ist::at(date(2026, 12, 31), 8, 0);
    let asked = AtomicU32::new(0);
    let version = desk.finder.day().version;
    let mut late = LateReader::new(desk.one()).unwrap();
    let contracts = async || {
        asked.fetch_add(1, Ordering::Relaxed);
        Ok::<_, String>(Arc::clone(&desk.finder))
    };
    assert_eq!(late.read(DAY, version, contracts, later).await, Ok(false));
    assert_eq!(asked.load(Ordering::Relaxed), 0, "nobody reads the contracts of a day for nothing");

    // the program stood still while B came
    let before = desk.last_change().await;
    desk.write("one", &[A, B]);
    assert_eq!(late.read(DAY, version, contracts, later).await, Ok(true));
    assert_eq!(desk.changes(before).await, [is("B", -30, Standing::Counts)]);

    let before = desk.last_change().await;
    desk.write("one", &["1,A,B,70,100.5,10,09:15:01", B]);
    assert_eq!(late.read(DAY, version, contracts, later).await, Ok(true));
    let expected = [is("A", 50, Standing::Replaced), is("A", 70, Standing::Counts)];
    assert_eq!(desk.changes(before).await, expected);
    assert_eq!(late.read(DAY, version, contracts, later).await, Ok(false));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r12_a_file_that_comes_after_its_day_ends_the_doubt_about_the_day(db: PgPool) {
    let mut desk = Desk::new(db).await;
    desk.step(&mut desk.two()).await;
    assert_eq!(desk.missing().await, ["Two"]);
    desk.now = ist::at(DAY.tomorrow().unwrap(), 8, 0);
    let contracts = async || Ok::<_, String>(Arc::clone(&desk.finder));
    let mut late = LateReader::new(desk.two()).unwrap();
    assert_eq!(late.read(DAY, 1, contracts, desk.now).await, Ok(false));
    assert_eq!(desk.missing().await, ["Two"], "it is still not there");
    desk.write("two", &[A]);
    assert_eq!(late.read(DAY, 1, contracts, desk.now).await, Ok(true));
    assert_eq!(desk.missing().await, Vec::<String>::new());
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r12_old_files_that_are_put_away_or_emptied_take_no_trade_with_them(db: PgPool) {
    let desk = Desk::new(db).await;
    desk.write("one", &[A, B]);
    desk.step(&mut desk.one()).await;
    let before = desk.last_change().await;
    let contracts = async || Ok::<_, String>(Arc::clone(&desk.finder));
    let mut late = LateReader::new(desk.one()).unwrap();
    desk.write("one", &[]);
    let problem = late.read(DAY, 1, contracts, desk.now).await.unwrap_err();
    assert!(problem.starts_with("One of 29 Dec 2026: one/20261229.txt "), "{problem}");
    assert!(problem.ends_with("it is empty now, and the trades that were read from it stay"), "{problem}");
    fs::remove_file(desk.file("one")).unwrap();
    assert_eq!(late.read(DAY, 1, contracts, desk.now).await, Ok(false));
    assert_eq!(desk.last_change().await, before);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r12_a_day_that_was_never_loaded_takes_its_trades_only_when_somebody_loads_it(db: PgPool) {
    let earlier = date(2026, 12, 28);
    let of_earlier = Desk::load(&db, earlier, &[future("NIFTY", 10)]).await;
    let desk = Desk::new(db).await;
    fs::write(desk.shares.join("one/20261228.txt"), format!("{A}\n")).unwrap();
    let asked = AtomicU32::new(0);
    let contracts = async || {
        asked.fetch_add(1, Ordering::Relaxed);
        Ok::<_, String>(Arc::clone(&desk.finder))
    };
    let mut late = LateReader::new(desk.one()).unwrap();
    assert_eq!(late.days(&desk.finder)[0], earlier);
    for _ in 0..2 {
        assert_eq!(late.read(earlier, 1, contracts, desk.now).await, Ok(false));
    }
    assert_eq!(asked.load(Ordering::Relaxed), 1);

    let contracts = async || Ok::<_, String>(Arc::clone(&of_earlier));
    assert_eq!(late.read(earlier, 2, contracts, desk.now).await, Ok(true));
    let mut db = desk.db.acquire().await.unwrap();
    assert_eq!(changes(&mut db, earlier, 0).await.unwrap().len(), 1);
}

/// Such as a day on which the server stood still, and that somebody loads afterwards.
#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r12_a_source_that_nobody_followed_on_a_day_counts_as_missing(db: PgPool) {
    let mut db = db.acquire().await.unwrap();
    let seen = async |db: &mut sqlx::PgConnection, name: &str, segment: Segment, day: &str| {
        sqlx::query("INSERT INTO trades.source (name, segment, trading_day) VALUES ($1, $2, $3::date)")
            .bind(name)
            .bind(segment.code())
            .bind(day)
            .execute(db)
            .await
            .unwrap();
    };
    for (name, segment, day) in [
        ("One", NseFo, "2026-12-28"),
        ("One", NseFo, "2026-12-30"),
        ("Taken out since", NseFo, "2026-12-28"),
        ("New since", NseFo, "2026-12-30"),
        ("Used again", NseFo, "2026-11-20"),
        ("Used again", NseFo, "2026-12-30"),
        ("Of MCX", Segment::Mcx, "2026-12-28"),
        ("Of MCX", Segment::Mcx, "2026-12-30"),
    ] {
        seen(&mut db, name, segment, day).await;
    }
    let version = version_of(&mut db, DAY, NseFo).await.unwrap();
    assert_eq!(gaps_of(&mut db, DAY, NseFo).await.unwrap().sources, ["One"]);
    // its file was found and read after all
    seen(&mut db, "One", NseFo, "2026-12-29").await;
    assert_eq!(gaps_of(&mut db, DAY, NseFo).await.unwrap().sources, Vec::<String>::new());
    assert_ne!(version_of(&mut db, DAY, NseFo).await.unwrap(), version);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e3_half_a_line_waits_for_its_end(db: PgPool) {
    let mut desk = Desk::new(db).await;
    let mut one = desk.one();
    fs::write(desk.file("one"), &A[..12]).unwrap();
    assert_eq!(desk.step(&mut one).await.0, State::Ok);
    desk.now += SignedDuration::from_secs(10);
    let (state, detail) = desk.step(&mut one).await;
    assert_eq!(
        (state, detail.as_str()),
        (State::Warning, "one/20261229.txt: no trade yet; the last line has no end yet")
    );
    desk.write("one", &[A]);
    assert_eq!(desk.step(&mut one).await.0, State::Ok);
    assert_eq!(desk.changes(0).await, [is("A", 50, Standing::Counts)]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn corrected_settings_read_the_file_again(db: PgPool) {
    let desk = Desk::new(db).await;
    desk.write("one", &[A]);
    desk.step(&mut desk.one()).await;
    let before = desk.last_change().await;
    let turned = SETTINGS.replace("buy = B\n    sell = S", "buy = S\n    sell = B");
    desk.step(&mut desk.follower(&turned, 0)).await;
    assert_eq!(desk.changes(before).await, [is("A", 50, Standing::Replaced), is("A", -50, Standing::Counts)]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn files_that_no_source_names_any_more_stop_counting(db: PgPool) {
    let desk = Desk::new(db).await;
    desk.write("one", &[A]);
    desk.write("two", &[B]);
    desk.step(&mut desk.one()).await;
    desk.step(&mut desk.two()).await;
    let both = sources(SETTINGS).unwrap();
    assert!(forget_other_files(&desk.db, &both, &desk.finder).await.unwrap().is_empty());
    let before = desk.last_change().await;
    let forgotten = forget_other_files(&desk.db, &both[..1], &desk.finder).await.unwrap();
    assert_eq!(forgotten, ["two/20261229.txt"]);
    assert_eq!(desk.changes(before).await, [is("B", -30, Standing::Replaced)]);
    // the source comes back
    let before = desk.last_change().await;
    desk.step(&mut desk.two()).await;
    assert_eq!(desk.changes(before).await, [is("B", -30, Standing::Counts)]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_file_without_a_date_in_its_name_is_read_on_its_day_only(db: PgPool) {
    let mut desk = Desk::new(db).await;
    let settings = SETTINGS.replace("one/%Y%m%d.txt", "one/today.txt");
    let mut one = desk.follower(&settings, 0);
    fs::write(desk.shares.join("one/today.txt"), format!("{A}\n")).unwrap();
    let written = |moment: Timestamp| {
        let file = fs::File::options().write(true).open(desk.shares.join("one/today.txt")).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(moment.as_second().unsigned_abs())).unwrap();
    };
    written(ist::at(date(2026, 12, 28), 15, 30));
    let (state, detail) = desk.step(&mut one).await;
    assert_eq!((state, detail.as_str()), (State::Warning, "one/today.txt is still the one of 28 Dec 2026"));
    assert_eq!(desk.missing().await, ["One"]);
    written(ist::at(DAY, 9, 16));
    assert_eq!(desk.step(&mut one).await.0, State::Ok);
    desk.now = ist::at(date(2026, 12, 30), 9, 16);
    let (state, detail) = desk.step(&mut one).await;
    assert_eq!((state, detail.as_str()), (State::Waiting, "reads the file of today, and NSE F&O has 29 Dec 2026"));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r31_trades_with_both_sides_ours_are_found_once_and_forgotten_with_their_file(db: PgPool) {
    let mut desk = Desk::new(db).await;
    let (mut one, mut two) = (desk.one(), desk.two());
    let mut own = OwnTrades::new(desk.db.clone());
    let found = |own: &OwnTrades| -> Vec<(String, String, String)> {
        own.found().iter().map(|t| (t.number.clone(), t.buyer.clone(), t.seller.clone())).collect()
    };
    let is = |number: &str, buyer: &str, seller: &str| (number.into(), buyer.into(), seller.into());
    assert!(own.step(DAY).await.unwrap(), "that there are none is news too");
    assert!(!own.step(DAY).await.unwrap());

    // the other side can be in the file of another order system, and a number means nothing in another contract
    let bought = ["1,A,B,50,100,10,", "2,A,B,50,100,10,", "3,A,B,50,100,10,", ",A,B,50,100,10,"];
    desk.write("one", &bought);
    desk.write("two", &["1,C,S,50,100,10,", "2,C,S,50,100,20,", "3,A,S,50,100,10,"]);
    desk.step(&mut one).await;
    assert!(!own.step(DAY).await.unwrap());
    desk.step(&mut two).await;
    assert!(own.step(DAY).await.unwrap());
    assert_eq!(found(&own), [is("1", "A", "C"), is("3", "A", "A")]);
    assert_eq!(own.without_number(), 1);

    // one trade of the exchange can be split over several IDs
    let split = ["1,C,S,50,100,10,", "2,C,S,50,100,20,", "3,A,S,50,100,10,", "1,D,S,50,100,10,"];
    desk.write("two", &split);
    desk.step(&mut two).await;
    assert!(own.step(DAY).await.unwrap());
    assert_eq!(found(&own), [is("1", "A", "C"), is("3", "A", "A"), is("1", "A", "D")]);
    let mut restarted = OwnTrades::new(desk.db.clone());
    assert!(restarted.step(DAY).await.unwrap());
    assert_eq!(found(&restarted), found(&own));

    // the order system takes everything back but one line
    desk.write("two", &["1,D,S,50,100,10,"]);
    desk.step(&mut two).await;
    desk.now += SignedDuration::from_secs(5);
    desk.step(&mut two).await;
    assert!(own.step(DAY).await.unwrap());
    assert_eq!((found(&own), own.without_number()), (vec![is("1", "A", "D")], 1));
    assert!(own.step(DAY.tomorrow().unwrap()).await.unwrap());
    assert_eq!((found(&own), own.without_number()), (vec![], 0));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_full_day_is_read_in_a_few_seconds(db: PgPool) {
    let desk = Desk::new(db).await;
    let line = |n: u32| format!("{n},T{},B,1,{},10,09:15:01\n", n % 500, dec!(100) + Decimal::from(n % 100));
    fs::write(desk.file("one"), (1..=100_000).map(line).collect::<String>()).unwrap();
    let begin = std::time::Instant::now();
    let mut one = desk.one();
    while one.step(Some(&desk.finder), desk.now).await.more {}
    println!("100,000 lines in {:?}", begin.elapsed());
    assert_eq!(desk.changes(0).await.len(), 100_000);
    assert!(begin.elapsed().as_secs() < 20);

    // every tenth one has its other side in another file
    let other = |n: u32| format!("{n},T{},S,1,100,10,09:15:01\n", n % 300);
    fs::write(desk.file("two"), (1..=100_000).step_by(10).map(other).collect::<String>()).unwrap();
    let mut two = desk.two();
    while two.step(Some(&desk.finder), desk.now).await.more {}
    let begin = std::time::Instant::now();
    let mut own = OwnTrades::new(desk.db.clone());
    own.step(DAY).await.unwrap();
    println!("both sides of {} trades found in {:?}", own.found().len(), begin.elapsed());
    assert_eq!(own.found().len(), 10_000);
    assert!(begin.elapsed().as_secs() < 5);
}
