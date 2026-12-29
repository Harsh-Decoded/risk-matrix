use std::sync::LazyLock;
use std::time::{Duration, Instant};

use jiff::civil::date;
use kernel::{State, ist};
use reference::{ClosingPrices, Contract, DayState, Identity, SegmentDay, Terms, Underlying, UnderlyingKind};
use rust_decimal::dec;

use super::*;
use crate::domain::option_price::Shock;
use crate::domain::quote::{Greeks, NoGreeks, VolatilityFrom};

const TODAY: Date = Date::constant(2026, 12, 29);
const WEEKLY: Date = Date::constant(2027, 1, 5);
const MONTHLY: Date = Date::constant(2027, 1, 25);

const NIFTY: i64 = 1;
const RELIANCE: i64 = 2;
const GOLD: i64 = 3;

const SHARE: i64 = 10;
const SHARE_AT_BSE: i64 = 11;
pub const FUTURE: i64 = 20;
pub const NEXT_FUTURE: i64 = 21;
const CALL: i64 = 30;
const PUT: i64 = 31;
const FAR_CALL: i64 = 32;
const MONTHLY_CALL: i64 = 33;
const GOLD_FUTURE: i64 = 40;
const GOLD_PUT: i64 = 41;

fn option(symbol: &str, expiry: Date, strike: Decimal, side: Side) -> Identity {
    Identity::Option { symbol: symbol.into(), expiry, strike, side }
}

/// Its token is its number plus 1000.
fn contract(id: i64, underlying_id: i64, identity: Identity) -> Contract {
    let terms = Terms {
        token: id + 1000,
        name: None,
        lot_size: 1,
        multiplier: dec!(1),
        tick_size: None,
        units: dec!(1),
        asset_code: None,
    };
    Contract { id, identity, terms, underlying_id, closing: None }
}

fn closed_at(mut contract: Contract, price: Decimal, underlying: Decimal) -> Contract {
    contract.closing =
        Some(ClosingPrices { settlement: Some(price), underlying: Some(underlying), ..ClosingPrices::default() });
    contract
}

/// For tests that need a loaded day which is never today.
pub fn day_long_ago() -> Arc<Snapshot> {
    day_of(date(2020, 1, 1))
}

fn day_of(today: Date) -> Arc<Snapshot> {
    let share = |id, series: Option<&str>| {
        contract(id, RELIANCE, Identity::Cash { symbol: "RELIANCE".into(), series: series.map(String::from) })
    };
    let future = |symbol: &str, expiry| Identity::Future { symbol: symbol.into(), expiry };
    let underlying = |kind, symbol: &str| Underlying { kind, symbol: symbol.into(), isin: None };
    let segment = |contracts| SegmentDay::new(today, DayState::Ready, contracts);
    Arc::new(Snapshot {
        days: HashMap::from([
            (Segment::NseCash, segment(vec![share(SHARE, Some("EQ"))])),
            (Segment::BseCash, segment(vec![share(SHARE_AT_BSE, None)])),
            (
                Segment::NseFo,
                segment(vec![
                    contract(FUTURE, NIFTY, future("NIFTY", MONTHLY)),
                    contract(NEXT_FUTURE, NIFTY, future("NIFTY", date(2027, 2, 23))),
                    contract(CALL, NIFTY, option("NIFTY", WEEKLY, dec!(24000), Side::Call)),
                    contract(PUT, NIFTY, option("NIFTY", WEEKLY, dec!(24000), Side::Put)),
                    contract(FAR_CALL, NIFTY, option("NIFTY", WEEKLY, dec!(26000), Side::Call)),
                    closed_at(
                        contract(MONTHLY_CALL, NIFTY, option("NIFTY", MONTHLY, dec!(24000), Side::Call)),
                        dec!(500),
                        dec!(24000),
                    ),
                ]),
            ),
            (
                Segment::Mcx,
                segment(vec![
                    contract(GOLD_FUTURE, GOLD, future("GOLD", date(2027, 2, 5))),
                    contract(GOLD_PUT, GOLD, option("GOLD", date(2027, 1, 28), dec!(150000), Side::Put)),
                ]),
            ),
        ]),
        underlyings: HashMap::from([
            (NIFTY, underlying(UnderlyingKind::Index, "NIFTY")),
            (RELIANCE, underlying(UnderlyingKind::Share, "RELIANCE")),
            (GOLD, underlying(UnderlyingKind::Commodity, "GOLD")),
        ]),
        ..Snapshot::default()
    })
}

static DAY: LazyLock<Arc<Snapshot>> = LazyLock::new(|| day_of(TODAY));

pub fn market() -> Market {
    Market::new(Arc::clone(&DAY))
}

/// Something of everything that is kept.
pub fn market_with_prices() -> Market {
    let m = market();
    index(&m, dec!(24000), at(10, 0));
    trade_at(&m, Segment::NseFo, FUTURE, dec!(24120), at(10, 0));
    trade_at(&m, Segment::NseFo, CALL, dec!(200), at(10, 0));
    m.take(
        Segment::NseCash,
        &News::Close { contract: ContractName::Token(SHARE + 1000), price: dec!(1498.5) },
        at(15, 45),
    );
    m
}

pub fn at(hour: i8, minute: i8) -> Timestamp {
    ist::at(TODAY, hour, minute)
}

pub fn nanoseconds(at: Timestamp) -> i64 {
    at.as_nanosecond().try_into().unwrap()
}

fn trade_at(m: &Market, segment: Segment, id: i64, price: Decimal, now: Timestamp) -> Taken {
    m.take(segment, &News::Trade { token: id + 1000, price, mark: Mark::Time(nanoseconds(now)) }, now)
}

fn index(m: &Market, value: Decimal, now: Timestamp) {
    m.take(Segment::NseCash, &News::Index { symbol: "NIFTY".into(), value }, now);
}

fn quote(m: &Market, id: i64) -> Quote {
    m.quote(m.slot(id).unwrap())
}

fn greeks(m: &Market, id: i64, now: Timestamp) -> Result<Greeks, NoGreeks> {
    m.want_greeks([id]);
    m.renew_greeks(now);
    let q = quote(m, id);
    q.greeks.ok_or_else(|| q.no_greeks.unwrap())
}

#[test]
fn a_zero_price_is_no_price() {
    let m = market();
    trade_at(&m, Segment::NseFo, FUTURE, dec!(0), at(10, 0));
    assert_eq!(quote(&m, FUTURE), Quote::default());
    m.take(Segment::NseFo, &News::Close { contract: ContractName::Token(FUTURE + 1000), price: dec!(0) }, at(16, 0));
    assert_eq!(quote(&m, FUTURE).official_close, None);
}

#[test]
fn below_zero_is_a_price_on_mcx_only_and_gives_no_greeks() {
    let m = market();
    trade_at(&m, Segment::NseFo, FUTURE, dec!(-5), at(10, 0));
    assert_eq!(quote(&m, FUTURE).last, None);
    trade_at(&m, Segment::Mcx, GOLD_FUTURE, dec!(-5), at(10, 0));
    assert_eq!(quote(&m, GOLD_FUTURE).last, Some(dec!(-5)));
    assert_eq!(greeks(&m, GOLD_PUT, at(10, 0)), Err(NoGreeks::NoUnderlyingPrice));
}

#[test]
fn an_older_trade_never_replaces_a_newer_one() {
    let m = market();
    let trade = |price, mark| {
        m.take(Segment::NseFo, &News::Trade { token: FUTURE + 1000, price, mark }, at(10, 5));
        quote(&m, FUTURE).last
    };
    let moment = nanoseconds(at(10, 0));
    assert_eq!(trade(dec!(24100), Mark::Time(moment)), Some(dec!(24100)));
    assert_eq!(trade(dec!(24000), Mark::Time(moment - 1)), Some(dec!(24100)));
    assert_eq!(trade(dec!(24101), Mark::Time(moment)), Some(dec!(24101)), "two trades at one moment");
}

#[test]
fn a_price_says_whether_the_contract_traded_today() {
    let m = market();
    let last_week = nanoseconds(at(10, 0)) - 7 * 86_400 * 1_000_000_000;
    m.take(
        Segment::NseFo,
        &News::Trade { token: FUTURE + 1000, price: dec!(24100), mark: Mark::Time(last_week) },
        at(10, 0),
    );
    let old = quote(&m, FUTURE);
    assert_eq!((old.last, old.traded_today), (Some(dec!(24100)), false));
    assert_eq!(m.traded_at(FUTURE), Some(at(10, 0) - Duration::from_secs(7 * 86_400)), "not when it was heard of");
    trade_at(&m, Segment::NseFo, FUTURE, dec!(24100), at(10, 1));
    assert!(quote(&m, FUTURE).traded_today);
    assert_eq!(m.traded_at(FUTURE), Some(at(10, 1)));

    let by_quantity = |quantity| {
        let news = News::Trade { token: SHARE_AT_BSE + 1000, price: dec!(1500), mark: Mark::Quantity(quantity) };
        m.take(Segment::BseCash, &news, at(10, 0));
        quote(&m, SHARE_AT_BSE).traded_today
    };
    assert!(!by_quantity(0));
    assert_eq!(m.traded_at(SHARE_AT_BSE), None, "nobody knows when it was");
    assert!(by_quantity(5));
    assert_eq!(m.traded_at(SHARE_AT_BSE), Some(at(10, 0)));
}

/// BSE gives no time of a trade, and its line may repeat the picture of the evening before.
#[test]
fn a_quantity_heard_before_the_exchange_opens_is_yesterdays() {
    let m = market();
    let heard = |quantity, price, now| {
        let news = News::Trade { token: SHARE_AT_BSE + 1000, price, mark: Mark::Quantity(quantity) };
        m.take(Segment::BseCash, &news, now);
        let quote = quote(&m, SHARE_AT_BSE);
        (quote.last, quote.traded_today)
    };
    assert_eq!(heard(90_000, dec!(1500), at(8, 30)), (Some(dec!(1500)), false));
    assert_eq!(heard(0, dec!(1500), at(9, 0)), (Some(dec!(1500)), false));
    assert_eq!(heard(10, dec!(1510), at(9, 8)), (Some(dec!(1510)), true), "today's count starts again");
    assert_eq!(heard(9, dec!(1509), at(9, 16)), (Some(dec!(1510)), true), "a late packet");
}

#[test]
fn an_index_of_another_day_is_no_price_of_today() {
    let m = market();
    index(&m, dec!(23900), at(8, 30));
    assert_eq!(m.spot(NIFTY), None, "the exchange repeats yesterday's value until it opens");
    index(&m, dec!(24000), at(10, 0));
    let tomorrow = News::Index { symbol: "NIFTY".into(), value: dec!(24500) };
    assert_eq!(m.take(Segment::NseCash, &tomorrow, ist::at(date(2026, 12, 30), 9, 15)), Taken::OtherDay);
    assert_eq!(m.spot(NIFTY), Some(dec!(24000)));
}

#[test]
fn the_official_close_stands_beside_the_last_trade() {
    let m = market();
    trade_at(&m, Segment::NseCash, SHARE, dec!(1500), at(15, 29));
    m.take(
        Segment::NseCash,
        &News::Close { contract: ContractName::Token(SHARE + 1000), price: dec!(1490) },
        at(12, 0),
    );
    assert_eq!(quote(&m, SHARE).official_close, None, "nothing is official before the segment closes");
    m.take(
        Segment::NseCash,
        &News::Close { contract: ContractName::Token(SHARE + 1000), price: dec!(1498.5) },
        at(15, 45),
    );
    let q = quote(&m, SHARE);
    assert_eq!((q.last, q.official_close), (Some(dec!(1500)), Some(dec!(1498.5))));
}

#[test]
fn a_close_can_name_its_contract_in_words() {
    let m = market();
    let call = ContractName::Identity(option("NIFTY", WEEKLY, dec!(24000.00), Side::Call));
    m.take(Segment::NseFo, &News::Close { contract: call, price: dec!(210) }, at(16, 0));
    assert_eq!(quote(&m, CALL).official_close, Some(dec!(210)));
    let unknown = ContractName::Identity(option("NIFTY", WEEKLY, dec!(24050), Side::Call));
    let news = News::Close { contract: unknown, price: dec!(210) };
    assert_eq!(m.take(Segment::NseFo, &news, at(16, 0)), Taken::UnknownContract);
}

#[test]
fn each_kind_of_underlying_has_its_price() {
    let m = market();
    assert_eq!((m.spot(NIFTY), m.spot(RELIANCE), m.spot(GOLD), m.spot(99)), (None, None, None, None));
    index(&m, dec!(24000), at(10, 0));
    trade_at(&m, Segment::NseFo, FUTURE, dec!(24120), at(10, 0));
    assert_eq!(m.spot(NIFTY), Some(dec!(24000)));
    trade_at(&m, Segment::BseCash, SHARE_AT_BSE, dec!(1499), at(10, 0));
    assert_eq!(m.spot(RELIANCE), Some(dec!(1499)));
    trade_at(&m, Segment::NseCash, SHARE, dec!(1500), at(10, 0));
    assert_eq!(m.spot(RELIANCE), Some(dec!(1500)), "NSE goes first");
    trade_at(&m, Segment::Mcx, GOLD_FUTURE, dec!(150000), at(10, 0));
    assert_eq!(m.spot(GOLD), Some(dec!(150000)));
}

#[test]
fn prices_of_another_day_or_contract_are_refused() {
    let m = market();
    assert_eq!(trade_at(&m, Segment::NseFo, 9999, dec!(1), at(10, 0)), Taken::UnknownContract);
    let tomorrow = ist::at(date(2026, 12, 30), 9, 15);
    assert_eq!(trade_at(&m, Segment::NseFo, FUTURE, dec!(1), tomorrow), Taken::OtherDay);
    assert_eq!(trade_at(&m, Segment::BseFo, FUTURE, dec!(1), at(10, 0)), Taken::OtherDay, "not loaded at all");
    assert_eq!(quote(&m, FUTURE), Quote::default());
}

#[test]
fn every_change_is_counted_and_nothing_else() {
    let m = market();
    let slot = m.slot(FUTURE).unwrap();
    trade_at(&m, Segment::NseFo, FUTURE, dec!(24100), at(10, 0));
    assert_eq!(m.changes(slot), 1);
    trade_at(&m, Segment::NseFo, FUTURE, dec!(24100), at(10, 0));
    assert_eq!(m.changes(slot), 1, "the same trade again");
    trade_at(&m, Segment::NseFo, FUTURE, dec!(24105), at(10, 1));
    assert_eq!(m.changes(slot), 2);
}

/// Choice 2 of brief P-2, with the index at 24,000 and the monthly future at 24,120.
#[test]
fn a_weekly_call_and_put_have_the_same_volatility() {
    let m = market();
    let now = at(10, 0);
    index(&m, dec!(24000), now);
    trade_at(&m, Segment::NseFo, FUTURE, dec!(24120), now);
    let Role::Option(call) = &m.place(m.slot(CALL).unwrap()).role else { panic!("an option") };
    let (forward, _) = m.forward(call, now).unwrap();
    assert!((24_030.0..24_035.0).contains(&forward), "{forward}");
    // prices at 12%: the put is cheaper by what the future of that day is above the strike
    let years = (ist::at(WEEKLY, 15, 30).as_second() - now.as_second()) as f64 / 86_400.0 / 365.0;
    let price = |side| {
        let option = crate::domain::option_price::Moment { side, strike: 24_000.0, forward, years };
        rust_decimal::prelude::FromPrimitive::from_f64(option.price(0.12)).map(|p: Decimal| p.round_dp(2)).unwrap()
    };
    trade_at(&m, Segment::NseFo, CALL, price(Side::Call), now);
    trade_at(&m, Segment::NseFo, PUT, price(Side::Put), now);
    let (call, put) = (greeks(&m, CALL, now).unwrap(), greeks(&m, PUT, now).unwrap());
    assert!((call.volatility - 0.12).abs() < 1e-4 && (put.volatility - 0.12).abs() < 1e-4, "{call:?} {put:?}");
    assert!((call.delta - put.delta - 1.0).abs() < 1e-3);
    assert_eq!(call.volatility_from, VolatilityFrom::LastTrade);
    assert!((call.theoretical - price(Side::Call)).abs() < dec!(0.02));
}

#[test]
fn the_volatility_stays_until_the_next_trade() {
    let m = market();
    index(&m, dec!(24000), at(10, 0));
    trade_at(&m, Segment::NseFo, FUTURE, dec!(24120), at(10, 0));
    trade_at(&m, Segment::NseFo, CALL, dec!(200), at(10, 0));
    let first = greeks(&m, CALL, at(10, 0)).unwrap();
    // the index rises by 1% and the option does not trade
    index(&m, dec!(24240), at(10, 30));
    trade_at(&m, Segment::NseFo, FUTURE, dec!(24361.2), at(10, 30));
    let later = greeks(&m, CALL, at(10, 30)).unwrap();
    assert_eq!(later.volatility, first.volatility);
    assert!(later.delta > first.delta && later.theoretical > first.theoretical);
}

#[test]
fn volatility_comes_from_the_best_source_and_says_which() {
    let m = market();
    let now = at(10, 0);
    assert_eq!(greeks(&m, GOLD_PUT, now), Err(NoGreeks::NoUnderlyingPrice));
    index(&m, dec!(24000), now);
    trade_at(&m, Segment::NseFo, FUTURE, dec!(24120), now);
    assert_eq!(greeks(&m, FAR_CALL, now), Err(NoGreeks::NoVolatility));
    let monthly = greeks(&m, MONTHLY_CALL, now).unwrap();
    assert_eq!(monthly.volatility_from, VolatilityFrom::YesterdaysClose);

    trade_at(&m, Segment::NseFo, CALL, dec!(200), now);
    let far = greeks(&m, FAR_CALL, now).unwrap();
    assert_eq!(far.volatility_from, VolatilityFrom::AtTheMoney);
    assert_eq!(far.volatility, greeks(&m, CALL, now).unwrap().volatility);
}

#[test]
fn before_the_first_trade_of_the_day_yesterdays_close_of_the_underlying_counts() {
    let m = market();
    let early = greeks(&m, MONTHLY_CALL, at(8, 30)).unwrap();
    assert_eq!((early.volatility_from, early.underlying_traded_today), (VolatilityFrom::YesterdaysClose, false));
    index(&m, dec!(24000), at(9, 15));
    assert!(greeks(&m, MONTHLY_CALL, at(9, 15)).unwrap().underlying_traded_today);
}

#[test]
fn an_option_that_trades_just_before_its_underlying_still_has_a_volatility_of_its_own() {
    let m = market();
    trade_at(&m, Segment::NseFo, CALL, dec!(200), at(9, 15));
    index(&m, dec!(24000), at(9, 16));
    assert_eq!(greeks(&m, CALL, at(9, 16)).unwrap().volatility_from, VolatilityFrom::LastTrade);

    let m = market();
    trade_at(&m, Segment::NseFo, CALL, dec!(200), at(9, 15));
    index(&m, dec!(24000), at(9, 17));
    assert_eq!(greeks(&m, CALL, at(9, 17)), Err(NoGreeks::NoVolatility), "the index may have moved since");
}

#[test]
fn an_option_is_worth_at_least_one_price_step_until_it_expires() {
    let m = market();
    index(&m, dec!(24000), at(10, 0));
    trade_at(&m, Segment::NseFo, CALL, dec!(200), at(10, 0));
    index(&m, dec!(12000), at(10, 1));
    let expiry = ist::at(WEEKLY, 15, 30);
    let before = Timestamp::from_second(expiry.as_second() - 60).unwrap();
    assert_eq!(greeks(&m, CALL, before).unwrap().theoretical, dec!(0.05));
    assert_eq!(greeks(&m, CALL, expiry).unwrap().theoretical, dec!(0));
}

#[test]
fn a_price_below_the_exercise_value_gives_no_volatility_of_its_own() {
    let m = market();
    let now = at(10, 0);
    index(&m, dec!(24500), now);
    trade_at(&m, Segment::NseFo, FUTURE, dec!(24620), now);
    trade_at(&m, Segment::NseFo, CALL, dec!(400), now);
    trade_at(&m, Segment::NseFo, PUT, dec!(30), now);
    let call = greeks(&m, CALL, now).unwrap();
    assert_eq!(call.volatility_from, VolatilityFrom::AtTheMoney);
    assert_eq!(call.volatility, greeks(&m, PUT, now).unwrap().volatility);
}

#[test]
fn an_expired_option_has_no_volatility_and_a_whole_delta() {
    let m = market();
    index(&m, dec!(24500), at(10, 0));
    let expiry = ist::at(WEEKLY, 15, 30);
    let gone = greeks(&m, CALL, expiry).unwrap();
    assert_eq!((gone.volatility_from, gone.delta, gone.theoretical), (VolatilityFrom::Expired, 1.0, dec!(500)));
    assert_eq!(greeks(&m, PUT, expiry).unwrap().delta, 0.0);
}

#[test]
fn greeks_exist_only_for_options_somebody_asked_for() {
    let m = market();
    index(&m, dec!(24000), at(10, 0));
    trade_at(&m, Segment::NseFo, CALL, dec!(200), at(10, 0));
    m.want_greeks([CALL, CALL, FUTURE, 9999]);
    assert_eq!(m.wanted(), [CALL]);
    assert_eq!(m.renew_greeks(at(10, 0)).wanted, 1);
    assert!(quote(&m, CALL).greeks.is_some());
    assert!(quote(&m, PUT).greeks.is_none());
    m.want_greeks([PUT]);
    assert!(quote(&m, CALL).greeks.is_none(), "an old figure must not stay behind");
}

#[test]
fn options_without_greeks_are_told_with_the_reason() {
    let m = market();
    assert_eq!(m.renew_greeks(at(10, 0)).check(), None, "nobody asked");
    index(&m, dec!(24000), at(10, 0));
    m.want_greeks([MONTHLY_CALL]);
    assert_eq!(m.renew_greeks(at(10, 0)).check().unwrap().state, State::Ok);
    m.want_greeks([MONTHLY_CALL, CALL, PUT, GOLD_PUT]);
    let check = m.renew_greeks(at(10, 0)).check().unwrap();
    assert_eq!(check.state, State::Warning);
    let expected =
        "3 of 4 options have none (1: the underlying has no price, 2: no price of this expiry explains a volatility)";
    assert_eq!(check.detail, expected);
}

#[test]
fn nothing_changes_within_a_minute_without_trades() {
    let m = market();
    index(&m, dec!(24000), at(10, 0));
    trade_at(&m, Segment::NseFo, CALL, dec!(200), at(10, 0));
    m.want_greeks([CALL]);
    let slot = m.slot(CALL).unwrap();
    m.renew_greeks(at(10, 0));
    let changes = m.changes(slot);
    m.renew_greeks(Timestamp::from_second(at(10, 0).as_second() + 59).unwrap());
    assert_eq!(m.changes(slot), changes);
    m.renew_greeks(at(10, 1));
    assert_eq!(m.changes(slot), changes + 1);
}

#[test]
fn prices_move_over_to_a_newer_market_of_the_same_day() {
    let old = market_with_prices();
    let before = greeks(&old, CALL, at(10, 5)).unwrap();

    let new = market();
    trade_at(&new, Segment::NseFo, FUTURE, dec!(24130), at(10, 1));
    new.take_back(&old.keep());
    assert_eq!(quote(&new, FUTURE).last, Some(dec!(24130)), "the newer trade stays");
    assert_eq!(quote(&new, CALL).last, Some(dec!(200)));
    assert_eq!(quote(&new, SHARE).official_close, Some(dec!(1498.5)));
    assert_eq!(new.spot(NIFTY), Some(dec!(24000)));
    assert_eq!(greeks(&new, CALL, at(10, 5)).unwrap().volatility, before.volatility);
    assert_eq!(new.keep().ratios, old.keep().ratios);

    let tomorrow = Market::new(day_of(date(2026, 12, 30)));
    tomorrow.take_back(&old.keep());
    assert!(tomorrow.keep().prices.is_empty() && tomorrow.keep().indexes.is_empty(), "another day starts empty");
}

#[test]
fn a_made_up_market_has_the_quotes_it_was_given() {
    let given = Quote { last: Some(dec!(5)), traded_today: true, ..Quote::default() };
    let m = Market::made_up(Arc::clone(&DAY), [(CALL, given)]);
    assert_eq!((quote(&m, CALL), quote(&m, PUT)), (given, Quote::default()));
}

/// The limits are for the finished program. Without optimisation, as tests run, everything is several times slower.
#[test]
fn a_busy_line_and_many_greeks_are_no_trouble() {
    let slower = if cfg!(debug_assertions) { 10 } else { 1 };
    let mut contracts = vec![contract(0, NIFTY, Identity::Future { symbol: "NIFTY".into(), expiry: MONTHLY })];
    contracts.extend((1..=20_000).map(|id| {
        let side = if id % 2 == 0 { Side::Call } else { Side::Put };
        contract(id, NIFTY, option("NIFTY", MONTHLY, Decimal::from(14_000 + id), side))
    }));
    let day = SegmentDay::new(TODAY, DayState::Ready, contracts);
    let m = Market::new(Arc::new(Snapshot { days: HashMap::from([(Segment::NseFo, day)]), ..Snapshot::default() }));

    let start = Instant::now();
    for change in 0..100_000 {
        let id = change % 20_001;
        let price = if id == 0 { 24_000 } else { 300 + change % 7 };
        assert_eq!(trade_at(&m, Segment::NseFo, id, price.into(), at(10, 0)), Taken::Yes);
    }
    assert!(start.elapsed() < Duration::from_secs(1) * slower, "{:?}", start.elapsed());

    m.want_greeks(8_000..13_000);
    let start = Instant::now();
    assert_eq!(m.renew_greeks(at(10, 0)).wanted, 5_000);
    assert!(start.elapsed() < Duration::from_millis(50) * slower, "{:?}", start.elapsed());
}

#[test]
fn a_shock_moves_shares_and_futures_from_their_price_and_options_from_their_worth() {
    let m = market_with_prices();
    let down = [Shock { price: -0.1, volatility: 0.0 }, Shock { price: 0.0, volatility: 0.0 }];
    let gains = |id, price| m.gains(id, price, &down, at(10, 1));
    assert_eq!(gains(SHARE, Some(1500.0)), Some(vec![-150.0, 0.0]));
    assert_eq!(gains(FUTURE, Some(24_120.0)), Some(vec![-2412.0, 0.0]));
    assert_eq!(gains(FUTURE, None), None, "without a price nobody knows, and that is not zero");
    assert_eq!(gains(CALL, Some(200.0)), None, "nobody asked for its Greeks");
    m.want_greeks([CALL]);
    m.renew_greeks(at(10, 1));
    let call = gains(CALL, None).unwrap();
    assert!((-200.5..-199.0).contains(&call[0]), "so far below its strike nothing is left of the 200: {call:?}");
    assert_eq!(call[1], 0.0);
}

#[test]
fn a_shock_changes_nothing_after_the_expiry() {
    let m = market_with_prices();
    m.want_greeks([CALL]);
    let evening = ist::at(MONTHLY, 18, 0);
    m.renew_greeks(evening);
    let down = [Shock { price: -0.1, volatility: 0.5 }];
    assert_eq!(m.gains(CALL, None, &down, evening), Some(vec![0.0]));
    assert_eq!(m.gains(FUTURE, None, &down, evening), Some(vec![0.0]));
}

#[test]
fn a_contract_is_found_by_its_number_in_its_segment() {
    let market = market();
    for (segment, day) in &market.day().days {
        for contract in day.contracts() {
            assert_eq!(market.contract(contract.id), Some((*segment, contract)));
        }
    }
    assert_eq!(market.contract(-1), None);
}
