//! Days that end, from made-up files to closed rows in a real PostgreSQL. `scripts/check.sh` starts one and runs these too.

mod made_up;

use day_cycle::{Report, SegmentClosing, close_days, load_day};
use jiff::civil::{Date, date};
use kernel::Segment::{self, BseCash, Mcx, NseCash, NseFo};
use made_up::{Files, OPENING};
use positions::{Closing, Gains, Layout, client_days, closed_positions, closed_segments};
use rust_decimal::{Decimal, dec};
use sqlx::PgPool;

const MONDAY: Date = date(2026, 12, 28);
const TUESDAY: Date = date(2026, 12, 29);

async fn load(pool: &PgPool, files: &Files, day: Date) -> Report {
    let (layout, kept) = (Layout::read(OPENING).unwrap(), files.0.join("kept"));
    load_day(&mut pool.acquire().await.unwrap(), &files.places(&kept, Some(&layout)), day, false).await.unwrap()
}

async fn close(pool: &PgPool, today: Date) -> Vec<SegmentClosing> {
    close_days(&mut pool.acquire().await.unwrap(), today).await.unwrap()
}

fn of(all: &[SegmentClosing], day: Date, segment: Segment) -> Option<Closing> {
    all.iter().find(|c| (c.day, c.segment) == (day, segment)).map(|c| c.closing)
}

/// What a client gained on Monday in one segment.
async fn gains(pool: &PgPool, client: &str, segment: Segment) -> Option<Gains> {
    let days = client_days(&mut pool.acquire().await.unwrap(), (MONDAY, MONDAY), Some(&[client.into()])).await.unwrap();
    days.into_iter().find(|d| d.segment == segment).map(|d| d.result.gains)
}

/// Monday with one share and one future. Its closing prices are in Tuesday's folder.
async fn monday(pool: &PgPool) -> Files {
    let files = Files::new();
    files.holidays("25-Dec-2026");
    files.clients();
    files.whole_day(MONDAY, date(2026, 12, 24));
    // MCX trades on the holiday of the others
    files.closing(MONDAY, ("MCX", "CO"), date(2026, 12, 25), &["7,,GOLD,,2026-12-31,0,,149000,148000,,149000,5"]);
    files.put(MONDAY, "open_28122026.csv", "C1,ACME,EQ,,,,10,1000,,\nC2,GOLD,,31-12-2026,,,1,1490000,,\n");
    load(pool, &files, MONDAY).await;
    files
}

/// Of the share. The day starts at 100.50.
fn closes(files: &Files, close: Decimal) {
    let line = format!("2885,INE002A01018,ACME,EQ,,,,{close},99,,{close},");
    files.closing(TUESDAY, ("NSE", "CM"), MONDAY, &[&line]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r8_a_segment_is_closed_as_soon_as_its_prices_are_there_and_does_not_wait_for_the_others(pool: PgPool) {
    let files = monday(&pool).await;
    let before = close(&pool, MONDAY).await;
    assert_eq!(of(&before, MONDAY, NseCash), Some(Closing::WaitsForPrices));

    // in the evening, before anything else of Tuesday is there
    closes(&files, dec!(102));
    load(&pool, &files, TUESDAY).await;
    let now = close(&pool, MONDAY).await;
    let done = Closing::Done { positions: 1, clients: 1, incomplete: 0 };
    assert_eq!(of(&now, MONDAY, NseCash), Some(done));
    assert_eq!(of(&now, MONDAY, Mcx), Some(Closing::WaitsForPrices));
    let mut db = pool.acquire().await.unwrap();
    assert_eq!(closed_segments(&mut db, MONDAY).await.unwrap(), [NseCash]);
    let expected = Gains { day: dec!(15), trades: dec!(0), month: dec!(20) };
    assert_eq!(gains(&pool, "C1", NseCash).await, Some(expected));
    let held = closed_positions(&mut db, MONDAY, None).await.unwrap();
    assert_eq!((held.len(), held[0].1.quantity, held[0].1.price), (1, 10, Some(dec!(102))));

    files.whole_day(TUESDAY, MONDAY);
    closes(&files, dec!(102));
    load(&pool, &files, TUESDAY).await;
    let next = close(&pool, TUESDAY).await;
    assert_eq!(of(&next, MONDAY, Mcx), Some(done));
    assert_eq!(gains(&pool, "C2", Mcx).await.unwrap().day, dec!(100000), "from 149 000 to 150 000, a hundred times");
    assert_eq!(of(&next, MONDAY, BseCash), Some(Closing::Done { positions: 0, clients: 0, incomplete: 0 }));
    assert_eq!(of(&next, TUESDAY, NseCash), Some(Closing::WaitsForPrices));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r9_a_closed_day_that_is_lost_comes_out_the_same_again(pool: PgPool) {
    let files = monday(&pool).await;
    files.whole_day(TUESDAY, MONDAY);
    closes(&files, dec!(102));
    load(&pool, &files, TUESDAY).await;
    let mut db = pool.acquire().await.unwrap();
    let mut closed = Vec::new();
    for _ in 0..2 {
        close(&pool, TUESDAY).await;
        let lines = closed_positions(&mut db, MONDAY, None).await.unwrap();
        let clients = client_days(&mut db, (MONDAY, MONDAY), None).await.unwrap();
        assert_eq!((lines.len(), clients.len()), (2, 2));
        closed.push(format!("{lines:?} {clients:?}"));
        sqlx::query("DELETE FROM positions.closing").execute(&mut *db).await.unwrap();
    }
    assert_eq!(closed[0], closed[1]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r12_a_day_is_closed_again_only_when_something_of_it_has_changed(pool: PgPool) {
    let files = monday(&pool).await;
    files.whole_day(TUESDAY, MONDAY);
    closes(&files, dec!(102));
    load(&pool, &files, TUESDAY).await;
    close(&pool, TUESDAY).await;
    let again = close(&pool, TUESDAY).await;
    assert_eq!(of(&again, MONDAY, NseCash), Some(Closing::Unchanged));

    closes(&files, dec!(103));
    load(&pool, &files, TUESDAY).await;
    let corrected = close(&pool, TUESDAY).await;
    assert!(matches!(of(&corrected, MONDAY, NseCash), Some(Closing::Done { .. })));
    assert_eq!(of(&corrected, MONDAY, Mcx), Some(Closing::Unchanged));
    assert_eq!(gains(&pool, "C1", NseCash).await.unwrap().day, dec!(25));

    files.put(MONDAY, "open_28122026.csv", "C1,ACME,EQ,,,,20,2000,,\nC2,GOLD,,31-12-2026,,,1,1490000,,\n");
    let report = load(&pool, &files, MONDAY).await;
    let other = close(&pool, TUESDAY).await;
    assert!(matches!(of(&other, MONDAY, NseCash), Some(Closing::Done { .. })), "{report}");
    assert_eq!(gains(&pool, "C1", NseCash).await.unwrap().day, dec!(50));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r12_a_correction_reaches_a_closed_day_on_the_third_trading_day_after_it(pool: PgPool) {
    let files = monday(&pool).await;
    closes(&files, dec!(102));
    load(&pool, &files, TUESDAY).await;
    close(&pool, TUESDAY).await;

    closes(&files, dec!(103));
    load(&pool, &files, TUESDAY).await;
    let later = close(&pool, date(2026, 12, 31)).await;
    assert!(matches!(of(&later, MONDAY, NseCash), Some(Closing::Done { .. })), "{later:?}");
    assert_eq!(gains(&pool, "C1", NseCash).await.unwrap().day, dec!(25));

    closes(&files, dec!(104));
    load(&pool, &files, TUESDAY).await;
    // 31 December, 1, 4 and 5 January
    assert_eq!(of(&close(&pool, date(2027, 1, 5)).await, MONDAY, NseCash), None);
    assert_eq!(gains(&pool, "C1", NseCash).await.unwrap().day, dec!(25));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r12_a_day_is_closed_again_when_a_trade_of_it_comes_late(pool: PgPool) {
    let files = monday(&pool).await;
    closes(&files, dec!(102));
    load(&pool, &files, TUESDAY).await;
    close(&pool, TUESDAY).await;
    let late = "
        INSERT INTO trades.source (name, segment, trading_day) VALUES ('One', 'NSECM', '2026-12-28');
        INSERT INTO trades.source_file (id, source, trading_day, file_name, settings_hash, read_bytes, read_lines,
                                        start_hash, end_hash) VALUES (1, 'One', '2026-12-28', 'one.txt', '', 9, 1, '', '');
        INSERT INTO trades.trade (file_id, line, trading_day, contract_id, trade_id, side, quantity, price, standing,
                                  change_number)
            SELECT 1, 1, '2026-12-28', contract_id, 'T1', 'buy', 5, 101, 'counts', 1
            FROM positions.opening_line WHERE client = 'C1'";
    sqlx::raw_sql(late).execute(&pool).await.unwrap();
    let again = close(&pool, TUESDAY).await;
    assert!(matches!(of(&again, MONDAY, NseCash), Some(Closing::Done { .. })), "{again:?}");
    let expected = Gains { day: dec!(20), trades: dec!(5), month: dec!(25) };
    assert_eq!(gains(&pool, "C1", NseCash).await, Some(expected));

    sqlx::raw_sql("UPDATE trades.trade SET price = 100, change_number = 2").execute(&pool).await.unwrap();
    close(&pool, TUESDAY).await;
    assert_eq!(gains(&pool, "C1", NseCash).await.unwrap().trades, dec!(10));
    assert_eq!(of(&close(&pool, TUESDAY).await, MONDAY, NseCash), Some(Closing::Unchanged));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r12_a_day_is_closed_again_when_the_price_that_it_started_from_is_corrected(pool: PgPool) {
    let files = monday(&pool).await;
    files.whole_day(TUESDAY, MONDAY);
    closes(&files, dec!(102));
    load(&pool, &files, TUESDAY).await;
    close(&pool, TUESDAY).await;
    assert_eq!(gains(&pool, "C1", NseCash).await.unwrap().day, dec!(15), "from 100.50");

    let thursday = date(2026, 12, 24);
    files.closing(MONDAY, ("NSE", "CM"), thursday, &["2885,INE002A01018,ACME,EQ,,,,101.5,99,,101.5,"]);
    load(&pool, &files, MONDAY).await;
    let corrected = close(&pool, TUESDAY).await;
    assert!(matches!(of(&corrected, MONDAY, NseCash), Some(Closing::Done { .. })), "{corrected:?}");
    assert_eq!(of(&corrected, MONDAY, Mcx), Some(Closing::Unchanged), "nothing about it is different");
    assert_eq!(gains(&pool, "C1", NseCash).await.unwrap().day, dec!(5));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r12_a_day_is_closed_again_when_the_client_list_names_the_owner_of_a_code(pool: PgPool) {
    let files = monday(&pool).await;
    files.put(MONDAY, "open_28122026.csv", "NEW,ACME,EQ,,,,10,1000,,\n");
    load(&pool, &files, MONDAY).await;
    closes(&files, dec!(102));
    load(&pool, &files, TUESDAY).await;
    let first = close(&pool, TUESDAY).await;
    let in_doubt = Closing::Done { positions: 1, clients: 1, incomplete: 1 };
    assert_eq!(of(&first, MONDAY, NseCash), Some(in_doubt));

    let mut db = pool.acquire().await.unwrap();
    sqlx::query("INSERT INTO reference.client (code, name, status, pan) VALUES ('NEW', 'New', 'open', 'AAAAA0001A')")
        .execute(&mut *db)
        .await
        .unwrap();
    reference::raise_data_version(&mut db).await.unwrap();
    let known = Closing::Done { positions: 1, clients: 1, incomplete: 0 };
    assert_eq!(of(&close(&pool, TUESDAY).await, MONDAY, NseCash), Some(known));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r13_a_share_that_nobody_traded_keeps_its_last_close_also_on_the_next_day(pool: PgPool) {
    let files = monday(&pool).await;
    files.whole_day(TUESDAY, MONDAY);
    // Monday's file has another share only
    files.closing(TUESDAY, ("NSE", "CM"), MONDAY, &["2886,INE000A01010,GONE,EQ,,,,7,7,,7,"]);
    load(&pool, &files, TUESDAY).await;
    let day = reference::read_snapshot(&mut pool.acquire().await.unwrap(), TUESDAY).await.unwrap();
    let share = day.days[&NseCash].by_token(2885).unwrap();
    assert_eq!(share.closing.as_ref().and_then(|c| c.close), Some(dec!(100.5)));
    assert!(day.days[&NseFo].contracts().iter().any(|c| c.closing.is_none()), "a derivative has no such price");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r14_a_day_that_never_got_its_prices_is_still_named_weeks_later(pool: PgPool) {
    let files = monday(&pool).await;
    let weeks_later = date(2027, 1, 20);
    assert_eq!(of(&close(&pool, weeks_later).await, MONDAY, NseCash), Some(Closing::WaitsForPrices));

    closes(&files, dec!(103));
    load(&pool, &files, TUESDAY).await;
    assert!(matches!(of(&close(&pool, weeks_later).await, MONDAY, NseCash), Some(Closing::Done { .. })));
    assert_eq!(of(&close(&pool, weeks_later).await, MONDAY, NseCash), None, "an old day that is closed is left alone");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r14_a_day_that_was_never_loaded_is_named(pool: PgPool) {
    let files = monday(&pool).await;
    let wednesday = date(2026, 12, 30);
    let all = close(&pool, wednesday).await;
    assert_eq!(of(&all, TUESDAY, NseFo), Some(Closing::NeverLoaded));
    assert_eq!(of(&all, wednesday, NseFo), None, "it can still be loaded");
    assert_eq!(of(&all, date(2026, 12, 24), NseFo), None, "the program was not used before Monday");
    files.whole_day(wednesday, TUESDAY);
    load(&pool, &files, wednesday).await;
    assert_eq!(of(&close(&pool, wednesday).await, TUESDAY, Mcx), Some(Closing::NeverLoaded));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r14_without_an_opening_file_a_day_stays_open(pool: PgPool) {
    let files = Files::new();
    files.whole_day(MONDAY, date(2026, 12, 25));
    load(&pool, &files, MONDAY).await;
    files.whole_day(TUESDAY, MONDAY);
    load(&pool, &files, TUESDAY).await;
    let all = close(&pool, TUESDAY).await;
    assert_eq!(of(&all, MONDAY, NseCash), Some(Closing::WaitsForOpening));
    assert_eq!(closed_segments(&mut pool.acquire().await.unwrap(), MONDAY).await.unwrap(), []);
}
