//! The module against a real PostgreSQL. `scripts/check.sh` starts one and runs these too.

use std::collections::HashMap;

use jiff::civil::{Date, date};
use kernel::Segment::{BseCash, Mcx, NseCash, NseFo};
use kernel::{Exchange, Segment, State};
use reference::*;
use rust_decimal::{Decimal, dec};
use sqlx::PgPool;

const THURSDAY: Date = date(2026, 12, 24);
const FRIDAY: Date = date(2026, 12, 25);
const MONDAY: Date = date(2026, 12, 28);
const TUESDAY: Date = date(2026, 12, 29);
const ISIN: &str = "INE002A01018";

fn terms(token: i64, lot_size: i64) -> Terms {
    Terms {
        token,
        name: Some("A Company".into()),
        lot_size,
        multiplier: Decimal::ONE,
        tick_size: Some(dec!(0.05)),
        units: Decimal::ONE,
        asset_code: None,
    }
}

fn share(symbol: &str, series: Option<&str>, isin: &str, token: i64) -> ContractLine {
    ContractLine {
        identity: Identity::Cash { symbol: symbol.into(), series: series.map(String::from) },
        terms: terms(token, 1),
        underlying: UnderlyingName::Share { isin: Some(isin.into()), symbol: symbol.into() },
    }
}

fn future(symbol: &str, token: i64, lot_size: i64) -> ContractLine {
    ContractLine {
        identity: Identity::Future { symbol: symbol.into(), expiry: TUESDAY },
        terms: terms(token, lot_size),
        underlying: UnderlyingName::Other { kind: UnderlyingKind::Index, symbol: symbol.into() },
    }
}

fn option(token: i64, strike: Decimal, side: Side) -> ContractLine {
    ContractLine {
        identity: Identity::Option { symbol: "NIFTY".into(), expiry: date(2027, 1, 5), strike, side },
        ..future("NIFTY", token, 65)
    }
}

fn close(line: &ContractLine, on: Date, close: Option<Decimal>) -> ClosingLine {
    ClosingLine {
        date: on,
        identity: line.identity.clone(),
        token: line.terms.token,
        isin: line.isin().map(String::from),
        prices: ClosingPrices { close, open_interest: Some(5), ..ClosingPrices::default() },
    }
}

async fn load(pool: &PgPool, segment: Segment, day: Date, lines: &[ContractLine]) -> ContractsStored {
    let mut tx = pool.begin().await.unwrap();
    let stored = store_contracts(&mut tx, segment, day, lines).await.unwrap();
    finish_day(&mut tx, day, &[(segment, DayState::Ready)]).await.unwrap();
    tx.commit().await.unwrap();
    stored
}

async fn read(pool: &PgPool, today: Date) -> Snapshot {
    read_snapshot(&mut pool.acquire().await.unwrap(), today).await.unwrap()
}

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

fn stored(new: usize, changed: usize, ended: usize) -> ContractsStored {
    ContractsStored { new, changed, ended }
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_contract_whose_token_or_lot_changes_overnight_keeps_its_number(pool: PgPool) {
    let first = [future("NIFTY", 100, 75), option(101, dec!(25000), Side::Call)];
    assert_eq!(load(&pool, NseFo, MONDAY, &first).await, stored(2, 0, 0));
    let monday = read(&pool, MONDAY).await;
    let id = |s: &Snapshot, token| s.days[&NseFo].by_token(token).unwrap().id;
    let (future_id, option_id) = (id(&monday, 100), id(&monday, 101));

    // the future takes the option's token of the day before
    let second = [future("NIFTY", 101, 65), option(200, dec!(25000), Side::Call)];
    assert_eq!(load(&pool, NseFo, TUESDAY, &second).await, stored(0, 2, 0));
    let tuesday = read(&pool, TUESDAY).await;
    assert_eq!((id(&tuesday, 101), id(&tuesday, 200)), (future_id, option_id));
    assert_eq!(tuesday.days[&NseFo].by_token(101).unwrap().terms.lot_size, 65);

    // the old values stay, with the last day they applied
    let old: (i64, i64, String) = sqlx::query_as(
        "SELECT token, lot_size, last_day::text FROM reference.contract_version
         WHERE contract_id = $1 AND first_day = '2026-12-28'",
    )
    .bind(future_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(old, (100, 75, "2026-12-28".into()));
    assert_eq!(read(&pool, MONDAY).await.days[&NseFo].by_token(100).unwrap().id, future_id);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_contract_that_leaves_the_file_is_ended_and_not_deleted(pool: PgPool) {
    let (call, put) = (option(1, dec!(25000), Side::Call), option(2, dec!(25000), Side::Put));
    load(&pool, NseFo, THURSDAY, &[call.clone(), put.clone()]).await;
    assert_eq!(load(&pool, NseFo, MONDAY, std::slice::from_ref(&call)).await, stored(0, 0, 1));
    assert_eq!(read(&pool, MONDAY).await.days[&NseFo].contracts().len(), 1);
    assert_eq!(count(&pool, "SELECT count(*) FROM reference.contract").await, 2);
    // and it is the same contract when it comes back
    assert_eq!(load(&pool, NseFo, TUESDAY, &[call, put]).await, stored(0, 1, 0));
    assert_eq!(count(&pool, "SELECT count(*) FROM reference.contract").await, 2);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_corrected_file_changes_only_what_it_corrects(pool: PgPool) {
    let kept =
        [option(1, dec!(25000), Side::Call), option(2, dec!(25000), Side::Put), option(3, dec!(25100), Side::Put)];
    load(&pool, NseFo, MONDAY, &kept).await;
    let before = read(&pool, MONDAY).await;
    // a wrong lot size, a contract that is missing, and one that does not exist
    load(
        &pool,
        NseFo,
        TUESDAY,
        &[kept[0].clone(), ContractLine { terms: terms(2, 1), ..kept[1].clone() }, option(4, dec!(1), Side::Put)],
    )
    .await;
    load(&pool, NseFo, TUESDAY, &kept).await;

    let after = read(&pool, TUESDAY).await;
    let sorted = |s: &Snapshot| {
        let mut all = s.days[&NseFo].contracts().to_vec();
        all.sort_by_key(|c| c.id);
        all
    };
    assert_eq!(sorted(&before), sorted(&after));
    let versions = "SELECT count(*) FROM reference.contract_version";
    assert_eq!(count(&pool, versions).await, 3, "as if the wrong file had never been loaded");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_day_before_the_latest_one_cannot_be_loaded_again(pool: PgPool) {
    let lines = [future("NIFTY", 1, 65)];
    load(&pool, NseFo, MONDAY, &lines).await;
    load(&pool, NseFo, TUESDAY, &lines).await;
    let mut tx = pool.begin().await.unwrap();
    let refused = store_contracts(&mut tx, NseFo, MONDAY, &lines).await.unwrap_err();
    assert!(refused.to_string().starts_with("29 Dec 2026 is loaded already"), "{refused}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn one_underlying_joins_the_contracts_of_a_share_on_all_exchanges(pool: PgPool) {
    load(&pool, NseCash, MONDAY, &[share("RELIANCE", Some("EQ"), ISIN, 2885), share("RELIANCE", Some("BL"), ISIN, 9)])
        .await;
    load(&pool, BseCash, MONDAY, &[share("RELIND", None, ISIN, 500325)]).await;
    let stock_future = ContractLine {
        underlying: UnderlyingName::ShareByToken { token: Some(2885), symbol: "RELIANCE".into() },
        ..future("RELIANCE", 7, 500)
    };
    load(&pool, NseFo, MONDAY, &[stock_future]).await;
    let s = read(&pool, MONDAY).await;
    let ids: Vec<i64> =
        [NseCash, BseCash, NseFo].iter().flat_map(|g| s.days[g].contracts()).map(|c| c.underlying_id).collect();
    assert_eq!(ids.len(), 4);
    assert!(ids.iter().all(|id| *id == ids[0]));
    let underlying = &s.underlyings[&ids[0]];
    assert_eq!((underlying.symbol.as_str(), underlying.isin.as_deref()), ("RELIANCE", Some(ISIN)));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_renamed_share_keeps_its_number_and_its_old_closing_price(pool: PgPool) {
    let old = share("OLDNAME", Some("EQ"), ISIN, 10);
    load(&pool, NseCash, MONDAY, std::slice::from_ref(&old)).await;
    let id = read(&pool, MONDAY).await.days[&NseCash].by_token(10).unwrap().id;
    load(&pool, NseCash, TUESDAY, &[share("NEWNAME", Some("EQ"), ISIN, 10)]).await;
    // Monday's closing prices come after Tuesday's contracts and still have the old name
    let mut tx = pool.begin().await.unwrap();
    let lines =
        [close(&old, MONDAY, Some(dec!(12.5))), close(&share("X", Some("EQ"), "INE000A01001", 77), MONDAY, None)];
    let closes = store_closing_prices(&mut tx, NseCash, MONDAY, &lines).await.unwrap();
    assert_eq!(closes, ClosesStored { stored: 1, unknown: 1 });
    tx.commit().await.unwrap();

    let s = read(&pool, TUESDAY).await;
    let contract = s.days[&NseCash].by_token(10).unwrap();
    assert_eq!((contract.id, contract.identity.symbol()), (id, "NEWNAME"));
    assert_eq!(contract.closing.as_ref().unwrap().close, Some(dec!(12.5)));
    assert_eq!(s.underlyings[&contract.underlying_id].symbol, "NEWNAME");
    let mut db = pool.acquire().await.unwrap();
    assert_eq!(closing_prices(&mut db, NseCash, MONDAY).await.unwrap(), HashMap::from([(id, dec!(12.5))]));
    assert!(closing_prices(&mut db, NseFo, MONDAY).await.unwrap().is_empty());
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_price_that_is_missing_stays_missing(pool: PgPool) {
    let line = option(1, dec!(25000), Side::Call);
    load(&pool, NseFo, TUESDAY, &[line.clone(), option(2, dec!(25000), Side::Put)]).await;
    let mut tx = pool.begin().await.unwrap();
    store_closing_prices(&mut tx, NseFo, MONDAY, &[close(&line, MONDAY, None)]).await.unwrap();
    tx.commit().await.unwrap();
    let s = read(&pool, TUESDAY).await;
    let day = &s.days[&NseFo];
    let closing = day.by_token(1).unwrap().closing.as_ref().unwrap();
    assert_eq!((closing.close, closing.settlement, closing.open_interest), (None, None, Some(5)));
    let mut db = pool.acquire().await.unwrap();
    assert!(closing_prices(&mut db, NseFo, MONDAY).await.unwrap().is_empty());
    assert!(day.by_token(2).unwrap().closing.is_none(), "a contract that is not in the file has no closing at all");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_load_that_stops_halfway_leaves_the_day_before_complete(pool: PgPool) {
    load(&pool, NseFo, MONDAY, &[future("NIFTY", 1, 65), option(2, dec!(25000), Side::Call)]).await;
    let version = read(&pool, TUESDAY).await.version;
    let mut tx = pool.begin().await.unwrap();
    store_contracts(&mut tx, NseFo, TUESDAY, &[future("NIFTY", 5, 65)]).await.unwrap();
    let meanwhile = read(&pool, TUESDAY).await;
    assert_eq!((meanwhile.version, meanwhile.days[&NseFo].date), (version, MONDAY));
    drop(tx);
    let after = read(&pool, TUESDAY).await;
    assert_eq!((after.days[&NseFo].date, after.days[&NseFo].contracts().len()), (MONDAY, 2));
    load(&pool, NseFo, TUESDAY, &[future("NIFTY", 5, 65)]).await;
    assert!(read(&pool, TUESDAY).await.version > version);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_new_holiday_list_replaces_its_year_and_closes_a_day_that_was_loaded(pool: PgPool) {
    let holiday = |date, closure, occasion: &str| Holiday { segment: Mcx, date, closure, occasion: occasion.into() };
    let mut tx = pool.begin().await.unwrap();
    let old = [holiday(date(2025, 12, 25), Closure::Full, "Christmas"), holiday(MONDAY, Closure::Full, "wrong")];
    store_holidays(&mut tx, &old).await.unwrap();
    store_holidays(&mut tx, &[holiday(TUESDAY, Closure::Full, "new"), holiday(THURSDAY, Closure::Evening, "half")])
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let calendar = read(&pool, TUESDAY).await.calendar;
    assert_eq!((calendar.closed(Mcx, MONDAY), calendar.closed(Mcx, TUESDAY)), (None, Some("new")));
    assert_eq!(calendar.closed(Mcx, THURSDAY), None);
    assert_eq!(calendar.closed(Mcx, date(2025, 12, 25)), Some("Christmas"));

    load(&pool, Mcx, MONDAY, &[future("GOLD", 1, 1)]).await;
    load(&pool, Mcx, TUESDAY, &[future("GOLD", 2, 1)]).await;
    let mut tx = pool.begin().await.unwrap();
    close_day(&mut tx, Mcx, TUESDAY).await.unwrap();
    tx.commit().await.unwrap();
    let s = read(&pool, TUESDAY).await;
    assert_eq!((s.days[&Mcx].date, s.days[&Mcx].contracts()[0].terms.token), (MONDAY, 1));
    assert_eq!(s.checks(TUESDAY).iter().find(|c| c.name == "MCX day").unwrap().state, State::Ok);
}

fn client(code: &str, pan: Option<&str>, account: Option<&str>, ids: &[&str]) -> Client {
    Client {
        code: code.into(),
        name: format!("Client {code}"),
        status: ClientStatus::Open,
        pan: pan.map(|p| Pan::new(p).unwrap()),
        broker_account: account.map(String::from),
        trade_ids: ids.iter().map(|i| TradeId::everywhere(i)).collect(),
    }
}

#[sqlx::test(migrations = "../../../migrations")]
async fn a_special_session_is_a_trading_day_until_it_is_removed(pool: PgPool) {
    const SUNDAY: Date = date(2026, 11, 8);
    let session = |segment, close: i8| SpecialSession {
        segment,
        date: SUNDAY,
        open: jiff::civil::time(18, 0, 0, 0),
        close: jiff::civil::time(close, 0, 0, 0),
        occasion: "Diwali".into(),
    };
    let mut db = pool.acquire().await.unwrap();
    store_special_sessions(&mut db, &[session(NseCash, 19), session(Mcx, 20)]).await.unwrap();
    save_special_session(&mut db, &session(NseCash, 21)).await.unwrap();
    let all = special_sessions(&mut db).await.unwrap();
    assert_eq!(all, [session(Mcx, 20), session(NseCash, 21)], "other hours, and no second session");

    let known = calendar(&mut db).await.unwrap();
    assert!(known.closed(NseCash, SUNDAY).is_none() && known.closed(NseFo, SUNDAY).is_some());
    assert!(remove_special_session(&mut db, NseCash, SUNDAY).await.unwrap());
    assert!(!remove_special_session(&mut db, NseCash, SUNDAY).await.unwrap(), "it is gone already");
    assert!(calendar(&mut db).await.unwrap().closed(NseCash, SUNDAY).is_some());

    store_special_sessions(&mut db, &[]).await.unwrap();
    assert_eq!(special_sessions(&mut db).await.unwrap(), [], "a list replaces the one before");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn client_lists_are_stored_together_or_not_at_all(pool: PgPool) {
    let pan = Pan::new("FGHIJ5678K").unwrap();
    let house = BrokerAccount { code: "B1".into(), name: "House".into(), pan, has_cross_margin: true };
    let (one, two) = ("ABCDE1234F", "KLMNO1234P");
    let first = [
        client("C1", Some(one), None, &["T1", "T2"]),
        client("C2", Some(two), None, &["T3"]),
        client("C3", None, Some("B1"), &["T4"]),
    ];
    let mut tx = pool.begin().await.unwrap();
    store_clients(&mut tx, Some(std::slice::from_ref(&house)), Some(&first)).await.unwrap();
    tx.commit().await.unwrap();
    let day = read(&pool, MONDAY).await;
    assert_eq!((day.clients.as_slice(), day.broker_accounts), (&first[..], vec![house]));

    // two clients exchange their PANs, a trade ID moves, and one client is not in the list
    let mut second = [client("C1", Some(two), None, &["T1", "T3"]), client("C2", Some(one), None, &["T2"])];
    // and one more is shared, in different segments
    second[1].trade_ids.insert(0, TradeId { id: "T1".into(), segment: Some(Mcx) });
    let mut tx = pool.begin().await.unwrap();
    let result = store_clients(&mut tx, None, Some(&second)).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(result.not_listed, ["C3"]);
    let now = read(&pool, MONDAY).await.clients;
    assert_eq!(now, [second[0].clone(), second[1].clone(), first[2].clone()]);

    // a clash with the client that is not in the list
    let mut tx = pool.begin().await.unwrap();
    let refused =
        store_clients(&mut tx, None, Some(&[client("C1", Some("PQRST1234U"), None, &["T4"])])).await.unwrap_err();
    assert_eq!(refused.to_string(), "clients C3 and C1 both have the trade ID T4");
    let clash = [client("C8", Some(one), None, &["T8"]), client("C9", Some(one), None, &["T9"])];
    let refused = store_clients(&mut tx, None, Some(&clash)).await.unwrap_err().to_string();
    assert!(refused.contains("client C2 and client C8 both have the PAN ending in …234F"), "{refused}");
    assert!(!refused.contains(one));
    drop(tx);
    assert_eq!(read(&pool, MONDAY).await.clients, now);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn index_closing_values_are_replaced(pool: PgPool) {
    let line = |name: &str, close| IndexLine { date: MONDAY, name: name.into(), close };
    let mut tx = pool.begin().await.unwrap();
    store_index_closes(&mut tx, Exchange::Nse, MONDAY, &[line("Nifty 50", dec!(1)), line("Gone", dec!(2))])
        .await
        .unwrap();
    store_index_closes(&mut tx, Exchange::Mcx, MONDAY, &[line("MCXBULLDEX", dec!(3))]).await.unwrap();
    store_index_closes(&mut tx, Exchange::Nse, MONDAY, &[line("Nifty 50", dec!(26000.5))]).await.unwrap();
    tx.commit().await.unwrap();
    let all: Vec<(String, Decimal)> =
        sqlx::query_as("SELECT name, close FROM reference.index_close ORDER BY name").fetch_all(&pool).await.unwrap();
    assert_eq!(all, [("MCXBULLDEX".into(), dec!(3)), ("Nifty 50".into(), dec!(26000.5))]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn o4_expired_contracts_are_found_with_the_prices_of_their_last_day(pool: PgPool) {
    let next_day = date(2026, 12, 30);
    let expiring = future("NIFTY", 100, 65);
    let staying = option(101, dec!(25000), Side::Call);
    load(&pool, NseFo, TUESDAY, &[expiring.clone(), staying.clone()]).await;
    load(&pool, NseFo, next_day, &[staying]).await;
    let mut db = pool.acquire().await.unwrap();
    let mut line = close(&expiring, TUESDAY, None);
    line.prices.settlement = Some(dec!(25012.5));
    store_closing_prices(&mut db, NseFo, TUESDAY, &[line]).await.unwrap();

    let names = [((NseFo, "NIFTY 50".to_string()), "NIFTY".to_string())].into();
    let expired = Finder::new(read_expired(&mut db, MONDAY, next_day, names).await.unwrap().into());
    let wanted = Identity::Future { symbol: "NIFTY 50".into(), expiry: TUESDAY };
    let found = expired.by_identity(NseFo, &wanted).unwrap();
    assert_eq!(found.closing.as_ref().unwrap().settlement, Some(dec!(25012.5)));
    assert_eq!(expired.day().days[&NseFo].contracts().len(), 1);
    assert!(read_expired(&mut db, next_day, next_day, [].into()).await.unwrap().days[&NseFo].contracts().is_empty());
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn contracts_have_a_name_after_they_have_left_the_file_too(pool: PgPool) {
    load(&pool, NseFo, THURSDAY, &[future("NIFTY", 7, 65), option(8, dec!(26000), Side::Call)]).await;
    load(&pool, NseFo, MONDAY, &[future("NIFTY", 7, 65)]).await;
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM reference.contract").fetch_all(&pool).await.unwrap();
    let mut db = pool.acquire().await.unwrap();
    let names = contract_names(&mut db, &ids).await.unwrap();
    let mut texts: Vec<_> = names.values().map(|n| (n.segment, &*n.underlying, n.identity.to_string())).collect();
    texts.sort_unstable();
    let expected = ["NIFTY 05 Jan 2027 26000 call", "NIFTY 29 Dec 2026 future"];
    assert_eq!(texts, expected.map(|contract| (NseFo, "NIFTY", contract.to_string())));
    let ones: Vec<Decimal> = multipliers(&mut db, &ids, MONDAY).await.unwrap().into_values().collect();
    assert_eq!(ones, [Decimal::ONE; 2]);
    assert_eq!(multipliers(&mut db, &ids, date(2026, 12, 1)).await.unwrap(), HashMap::new(), "not known on that day");
    assert_eq!(contract_names(&mut db, &[-1]).await.unwrap(), HashMap::new());
    assert_eq!(newest_day(&mut db, MONDAY).await.unwrap(), Some(MONDAY));
    assert_eq!(newest_day(&mut db, date(2026, 12, 27)).await.unwrap(), Some(THURSDAY), "a later day is not here yet");
    assert_eq!(loaded_so_far(&mut db).await.unwrap(), HashMap::from([(NseFo, (THURSDAY, MONDAY))]));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn what_has_futures_or_options_is_listed_until_the_last_one_ends(pool: PgPool) {
    load(&pool, NseFo, THURSDAY, &[future("NIFTY", 7, 65), option(8, dec!(26000), Side::Call)]).await;
    load(&pool, NseFo, MONDAY, &[future("NIFTY", 7, 65)]).await;
    load(&pool, NseCash, MONDAY, &[share("ONE", None, ISIN, 500)]).await;
    let mut db = pool.acquire().await.unwrap();
    let mut traded = async |day| traded_underlyings(&mut db, day).await.unwrap();
    let nifty = TradedUnderlying { symbol: "NIFTY".into(), kind: UnderlyingKind::Index, segments: vec![NseFo] };
    assert_eq!(traded(MONDAY).await, [nifty], "a share by itself is not in the list");
    assert_eq!(traded(date(2027, 1, 6)).await, []);
    let wanted = ["NIFTY", "ONE", "GONE"].map(String::from);
    let mut known = underlyings_among(&mut db, &wanted).await.unwrap();
    known.sort_unstable();
    assert_eq!(known, ["NIFTY", "ONE"]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn contracts_of_a_day_are_found_by_what_somebody_types(pool: PgPool) {
    let call = option(8, dec!(26000), Side::Call);
    let put = option(9, dec!(26000), Side::Put);
    let shares = [share("NIFTYBEES", Some("EQ"), "INF204KB14I2", 7), share("ONE", None, ISIN, 500)];
    load(&pool, NseFo, THURSDAY, &[future("NIFTY", 7, 65), future("NIFTYNXT50", 10, 25)]).await;
    load(&pool, NseFo, MONDAY, &[call.clone(), put, future("NIFTY", 7, 75)]).await;
    load(&pool, NseCash, MONDAY, &shares).await;
    let mut db = pool.acquire().await.unwrap();
    store_closing_prices(&mut db, NseFo, FRIDAY, &[close(&call, FRIDAY, Some(dec!(120.5)))]).await.unwrap();

    assert_eq!(loaded_days(&mut db, 9).await.unwrap(), [MONDAY, THURSDAY]);
    assert_eq!(contract_counts(&mut db, MONDAY).await.unwrap(), [(NseCash, 2), (NseFo, 3)].into());
    assert_eq!(contract_counts(&mut db, THURSDAY).await.unwrap(), [(NseFo, 2)].into());

    let mut find = async |day: Date, segments: &[Segment], words: &str| {
        let search = ContractSearch::read(words);
        find_contracts(&mut db, &Calendar::default(), day, segments, &search, 3).await.unwrap()
    };
    let names = |found: &Found| -> Vec<String> {
        found.contracts.iter().map(|f| f.contract.identity.to_string()).collect::<Vec<_>>()
    };
    let nifty = find(MONDAY, &Segment::ALL, "nifty").await;
    assert_eq!(nifty.total, 4, "all are counted, and three are listed");
    let first = ["NIFTY 29 Dec 2026 future", "NIFTY 05 Jan 2027 26000 call", "NIFTY 05 Jan 2027 26000 put"];
    assert_eq!(names(&nifty), first, "the symbol itself comes before longer ones");
    assert_eq!((nifty.contracts[0].contract.terms.lot_size, nifty.contracts[1].contract.terms.token), (75, 8));
    assert_eq!(nifty.contracts[1].contract.closing.as_ref().unwrap().close, Some(dec!(120.5)));

    let before = find(THURSDAY, &[NseFo], "nifty 29dec").await;
    assert_eq!(names(&before), ["NIFTY 29 Dec 2026 future", "NIFTYNXT50 29 Dec 2026 future"]);
    assert_eq!(before.contracts[0].contract.terms.lot_size, 65, "as it was on that day");
    assert_eq!(names(&find(MONDAY, &[NseFo], "nifty jan pe 26000").await), first[2..]);
    assert_eq!(names(&find(MONDAY, &[NseCash], "").await), ["NIFTYBEES EQ", "ONE"]);
    assert_eq!(names(&find(MONDAY, &Segment::ALL, "500").await), ["ONE"], "by its token");
    let one = find(MONDAY, &Segment::ALL, &ISIN[..6]).await;
    assert_eq!((one.total, one.contracts[0].isin.as_deref()), (1, Some(ISIN)));
    assert_eq!(names(&find(MONDAY, &Segment::ALL, "one comp").await), ["ONE"], "by a part of its name");
    assert_eq!(find(MONDAY, &Segment::ALL, "one 100%").await.total, 0);
}
