//! Company actions against a real PostgreSQL. `scripts/check.sh` starts one and runs these too.

use jiff::civil::{Date, date};
use kernel::Segment;
use kernel::Segment::{NseCash, NseFo};
use reference::*;
use rust_decimal::{Decimal, dec};
use sqlx::PgPool;

const MONDAY: Date = date(2026, 12, 28);
const TUESDAY: Date = date(2026, 12, 29);
const EXPIRY: Date = date(2027, 1, 28);

fn terms(token: i64, lot_size: i64) -> Terms {
    let (multiplier, units) = (Decimal::ONE, Decimal::ONE);
    Terms { token, name: None, lot_size, multiplier, tick_size: None, units, asset_code: None }
}

fn share(symbol: &str, isin: &str) -> ContractLine {
    ContractLine {
        identity: Identity::Cash { symbol: symbol.into(), series: Some("EQ".into()) },
        terms: terms(7, 1),
        underlying: UnderlyingName::Share { isin: Some(isin.into()), symbol: symbol.into() },
    }
}

/// A future and the calls at these strikes, with tokens from `first`.
fn on_share(symbol: &str, first: i64, lot: i64, strikes: impl IntoIterator<Item = Decimal>) -> Vec<ContractLine> {
    let symbol = symbol.to_string();
    let call = |strike| Identity::Option { symbol: symbol.clone(), expiry: EXPIRY, strike, side: Side::Call };
    let all = [Identity::Future { symbol: symbol.clone(), expiry: EXPIRY }].into_iter();
    let of = |(identity, token): (Identity, i64)| ContractLine {
        identity,
        terms: terms(token, lot),
        underlying: UnderlyingName::ShareByToken { token: Some(7), symbol: symbol.clone() },
    };
    all.chain(strikes.into_iter().map(call)).zip(first..).map(of).collect()
}

fn steps(from: i64, to: i64, step: usize) -> impl Iterator<Item = Decimal> {
    (from..=to).step_by(step).map(Decimal::from)
}

async fn load(pool: &PgPool, day: Date, share: ContractLine, others: &[ContractLine]) -> Vec<Overnight> {
    let mut tx = pool.begin().await.unwrap();
    store_contracts(&mut tx, NseCash, day, &[share]).await.unwrap();
    store_contracts(&mut tx, NseFo, day, others).await.unwrap();
    let found = store_contract_changes(&mut tx, NseFo, day).await.unwrap().shares;
    finish_day(&mut tx, day, &[(NseCash, DayState::Ready), (NseFo, DayState::Ready)]).await.unwrap();
    tx.commit().await.unwrap();
    found
}

async fn close(pool: &PgPool, segment: Segment, day: Date, prices: &[(&ContractLine, Decimal)]) {
    let line = |(line, price): &(&ContractLine, Decimal)| ClosingLine {
        date: day,
        identity: line.identity.clone(),
        token: line.terms.token,
        isin: line.isin().map(String::from),
        prices: ClosingPrices { close: Some(*price), open_interest: Some(200), ..ClosingPrices::default() },
    };
    let lines: Vec<_> = prices.iter().map(line).collect();
    store_closing_prices(&mut pool.acquire().await.unwrap(), segment, day, &lines).await.unwrap();
}

async fn list(pool: &PgPool, ex_date: Date, purpose: &str) {
    let action = CompanyAction { ex_date, symbol: "ACME".into(), purpose: purpose.into(), face_value: Some(dec!(10)) };
    store_company_actions(&mut pool.acquire().await.unwrap(), &[action]).await.unwrap();
}

async fn snapshot(pool: &PgPool, day: Date) -> Snapshot {
    read_snapshot(&mut pool.acquire().await.unwrap(), day).await.unwrap()
}

fn closing(of: &Snapshot, segment: Segment, line: &ContractLine) -> Option<(Decimal, Option<i64>)> {
    let contract = of.days[&segment].contracts().iter().find(|c| c.identity == line.identity).unwrap();
    contract.closing.as_ref().map(|c| (c.close.unwrap(), c.open_interest))
}

const SPLIT: &str = "Face Value Split (Sub-Division) - From Rs 10/- Per Share To Rs 5/- Per Share";

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r22_after_a_split_every_closing_price_is_in_the_terms_of_the_day(pool: PgPool) {
    let (acme, before) = (share("ACME", "INE000A01011"), on_share("ACME", 100, 50, steps(100, 200, 10)));
    let after = on_share("ACME", 200, 100, steps(50, 100, 5));
    list(&pool, TUESDAY, SPLIT).await;
    assert_eq!(load(&pool, MONDAY, acme.clone(), &before).await, []);
    close(&pool, NseCash, MONDAY, &[(&acme, dec!(150))]).await;
    let future_100_200 = [(&before[0], dec!(152)), (&before[1], dec!(51)), (&before[11], dec!(4))];
    close(&pool, NseFo, MONDAY, &future_100_200).await;

    // a split gives the share another ISIN
    let found = load(&pool, TUESDAY, share("ACME", "INE000A01029"), &after).await;
    assert_eq!((found.len(), found[0].symbol.as_str(), found[0].is_on_the_list), (1, "ACME", true));
    assert_eq!(found[0].changes.as_ref().unwrap().len(), 12);

    let day = snapshot(&pool, TUESDAY).await;
    assert_eq!(closing(&day, NseCash, &acme), Some((dec!(75), Some(200))));
    assert_eq!(closing(&day, NseFo, &after[0]), Some((dec!(76), Some(400))), "the future");
    assert_eq!(closing(&day, NseFo, &after[1]), Some((dec!(25.5), Some(400))), "50 was 100");
    assert_eq!(closing(&day, NseFo, &after[11]), Some((dec!(2), Some(400))), "100 was 200, and not the old 100");
    assert_eq!(closing(&day, NseFo, &after[5]), None, "nobody traded the old 140");

    let mut db = pool.acquire().await.unwrap();
    let search = ContractSearch::read("ACME 100");
    let calendar = calendar(&mut db).await.unwrap();
    let on_page = find_contracts(&mut db, &calendar, TUESDAY, &[NseFo], &search, 10).await.unwrap();
    assert_eq!(on_page.contracts[0].contract.closing.as_ref().unwrap().close, Some(dec!(2)));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r23_an_old_strike_leads_to_the_new_contract(pool: PgPool) {
    let acme = share("ACME", "INE000A01011");
    let (before, after) =
        (on_share("ACME", 100, 50, steps(100, 200, 10)), on_share("ACME", 200, 100, steps(50, 100, 5)));
    load(&pool, MONDAY, acme.clone(), &before).await;
    let first = load(&pool, TUESDAY, acme.clone(), &after).await;
    assert!(!first[0].is_on_the_list, "nobody has loaded a list");
    assert_eq!(load(&pool, TUESDAY, acme, &after).await, first, "a second load finds the same");

    let mut db = pool.acquire().await.unwrap();
    let changed = read_changed(&mut db, TUESDAY, Default::default()).await.unwrap();
    let formerly = changed.formerly.days[&NseFo].contracts();
    assert_eq!((formerly.len(), formerly[0].terms.lot_size), (12, 50));
    let old = formerly.iter().find(|c| c.identity == before[11].identity).unwrap();
    let now = changed.changes.of_former(old.id).unwrap();
    let day = snapshot(&pool, TUESDAY).await;
    let became = day.days[&NseFo].contracts().iter().find(|c| c.id == now.contract).unwrap();
    assert_eq!((&became.identity, now.ratio.quantity(50)), (&after[11].identity, 100));

    let mut tx = pool.begin().await.unwrap();
    close_day(&mut tx, NseFo, TUESDAY).await.unwrap();
    assert!(
        read_changed(&mut tx, TUESDAY, Default::default()).await.unwrap().formerly.days[&NseFo].contracts().is_empty()
    );
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r23_the_old_symbol_of_a_share_still_finds_it_and_its_options(pool: PgPool) {
    let isin = "INE000A01011";
    load(&pool, MONDAY, share("ACME", isin), &on_share("ACME", 100, 50, steps(100, 200, 10))).await;
    let after = on_share("NEWNAME", 200, 50, steps(100, 200, 10));
    let found = load(&pool, TUESDAY, share("NEWNAME", isin), &after).await;
    assert_eq!(found[0].changes.as_ref().unwrap().len(), 12);
    let day = snapshot(&pool, TUESDAY).await;
    let finder = Finder::new(std::sync::Arc::new(day));
    for (segment, line) in [(NseCash, &share("ACME", isin)), (NseFo, &on_share("ACME", 1, 1, [dec!(150)])[1])] {
        let contract = finder.by_identity(segment, &line.identity).unwrap();
        assert_eq!(contract.identity, line.identity.with_symbol("NEWNAME"));
    }
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_right_lowers_the_close_of_a_share_and_a_dividend_does_not(pool: PgPool) {
    let acme = share("ACME", "INE000A01011");
    load(&pool, MONDAY, acme.clone(), &[]).await;
    close(&pool, NseCash, MONDAY, &[(&acme, dec!(100))]).await;
    load(&pool, TUESDAY, acme.clone(), &[]).await;
    for (purpose, wanted) in
        [("Rights 1:4 @ Premium Rs 40/-", dec!(90)), ("Dividend - Rs 5 Per Share", dec!(100)), ("Demerger", dec!(100))]
    {
        list(&pool, TUESDAY, purpose).await;
        assert_eq!(closing(&snapshot(&pool, TUESDAY).await, NseCash, &acme).unwrap().0, wanted, "{purpose}");
    }
    list(&pool, MONDAY, "Bonus 1:1").await;
    assert_eq!(
        closing(&snapshot(&pool, TUESDAY).await, NseCash, &acme).unwrap().0,
        dec!(100),
        "Monday's close is already without the bonus of Monday"
    );
    let mut db = pool.acquire().await.unwrap();
    assert_eq!(company_actions_reach(&mut db).await.unwrap(), Some(TUESDAY));
    assert_eq!(company_actions(&mut db, MONDAY, TUESDAY).await.unwrap().len(), 1);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r22_an_action_belongs_to_the_share_and_not_to_a_bond_with_its_symbol(pool: PgPool) {
    let acme = share("ACME", "INE000A01011");
    let mut bond = share("ACME", "INE000A07011");
    bond.identity = Identity::Cash { symbol: "ACME".into(), series: Some("N5".into()) };
    bond.terms.token = 8;
    let mut db = pool.acquire().await.unwrap();
    store_contracts(&mut db, NseCash, MONDAY, std::slice::from_ref(&acme)).await.unwrap();
    close(&pool, NseCash, MONDAY, &[(&acme, dec!(500))]).await;
    store_contracts(&mut db, NseCash, TUESDAY, &[acme.clone(), bond]).await.unwrap();
    finish_day(&mut db, TUESDAY, &[(NseCash, DayState::Ready)]).await.unwrap();
    list(&pool, TUESDAY, "Bonus 1:4").await;
    assert_eq!(closing(&snapshot(&pool, TUESDAY).await, NseCash, &acme).unwrap().0, dec!(400));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r23_a_dividend_that_leaves_every_old_strike_in_the_file_is_named(pool: PgPool) {
    let acme = share("ACME", "INE000A01011");
    list(&pool, TUESDAY, "Dividend - Rs 10 Per Share").await;
    load(&pool, MONDAY, acme.clone(), &on_share("ACME", 100, 50, steps(100, 200, 10))).await;
    let found = load(&pool, TUESDAY, acme, &on_share("ACME", 100, 50, steps(90, 200, 10))).await;
    assert_eq!((found.len(), found[0].symbol.as_str(), &found[0].changes), (1, "ACME", &None));
}
