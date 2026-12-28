//! The margin of one list of positions: a client's, or those of a broker account netted together.

use std::collections::BTreeMap;

use jiff::civil::Date;
use kernel::Segment;
use reference::UnderlyingKind;
use rust_decimal::Decimal;

use crate::domain::basis::{Basis, Derivative, Kind, On, Rate, SegmentBasis};
use crate::domain::commodity::charges;
use crate::domain::delivery::{self, Deliverable};
use crate::domain::exposure::{Exposed, ExposureRate, exposure};
use crate::domain::risk_file::ContractRisk;
use crate::domain::span::{Position, Span, paise, span};

/// Where the current prices of shares come from. SPAN and exposure use the prices in the exchange's own files.
pub trait Prices {
    fn of_contract(&self, contract: i64) -> Option<Decimal>;
    fn of_underlying(&self, underlying: i64) -> Option<Decimal>;
}

/// The parts of a margin in rupees.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Parts {
    /// Below zero when bought options are worth more than the risk.
    pub span: Decimal,
    pub exposure: Decimal,
    /// What MCX adds to its exposure margin.
    pub additional: Decimal,
    pub tender: Decimal,
    /// On shares.
    pub cash: Decimal,
    /// Shown apart and in no total.
    pub delivery: Decimal,
}

impl Parts {
    pub fn total(&self) -> Decimal {
        self.span.max(Decimal::ZERO) + self.exposure + self.additional + self.tender + self.cash
    }

    fn add(&mut self, other: &Parts) {
        self.span += other.span;
        self.exposure += other.exposure;
        self.additional += other.additional;
        self.tender += other.tender;
        self.cash += other.cash;
        self.delivery += other.delivery;
    }
}

/// The margin of one underlying in one segment.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UnderlyingMargin {
    pub underlying: i64,
    /// Every step of its SPAN margin. What expires on the day has an entry of its own.
    pub spans: Vec<Span>,
    pub parts: Parts,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SegmentMargin {
    pub segment: Segment,
    pub underlyings: Vec<UnderlyingMargin>,
}

impl SegmentMargin {
    pub fn parts(&self) -> Parts {
        let mut sum = Parts::default();
        self.underlyings.iter().for_each(|u| sum.add(&u.parts));
        sum
    }
}

/// Something without which a position cannot be calculated. The margin is then too low.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Missing {
    pub contract: i64,
    pub what: Gap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gap {
    /// The day's contracts do not have it.
    Contract,
    /// The segment has no SPAN file.
    File,
    /// The SPAN file does not have it.
    Risk,
    Rate,
    Price,
}

impl Gap {
    pub fn in_words(self) -> &'static str {
        match self {
            Self::Contract => "it is not among the day's contracts",
            Self::File => "its segment has no SPAN file",
            Self::Risk => "the SPAN file does not have it",
            Self::Rate => "the exchange's file has no margin rate for it",
            Self::Price => "it has no price",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Margin {
    /// Only segments with positions.
    pub segments: Vec<SegmentMargin>,
    pub missing: Vec<Missing>,
}

impl Margin {
    /// Each segment stops at zero for itself: a credit in one never lowers another.
    pub fn total(&self) -> Decimal {
        self.segments.iter().map(|s| s.parts().total()).sum()
    }

    /// Whether nothing is missing in one segment. A contract that nobody knows could belong to any.
    pub fn is_complete_in(&self, segment: Segment, basis: &Basis) -> bool {
        self.missing.iter().all(|m| basis.contract(m.contract).is_some_and(|c| c.segment != segment))
    }
}

/// A derivative position. `size` is the quantity times the multiplier, negative when sold.
#[derive(Clone, Copy)]
struct Held<'a> {
    contract: i64,
    underlying: i64,
    size: Decimal,
    terms: &'a Derivative,
    risk: &'a ContractRisk,
}

type Underlyings = BTreeMap<i64, UnderlyingMargin>;

/// `positions` are contracts with the quantity held, negative when sold, each contract once.
pub fn margin(basis: &Basis, on: On, positions: impl IntoIterator<Item = (i64, i64)>, prices: &impl Prices) -> Margin {
    let mut missing = Vec::new();
    let mut books: BTreeMap<&'static str, (Segment, Vec<Held>, Underlyings)> = BTreeMap::new();
    for (contract, quantity) in positions {
        if quantity == 0 {
            continue;
        }
        let mut miss = |what| missing.push(Missing { contract, what });
        let Some(linked) = basis.contract(contract) else {
            miss(Gap::Contract);
            continue;
        };
        let rules = &basis.segments[&linked.segment];
        let (_, held, underlyings) =
            books.entry(linked.segment.code()).or_insert_with(|| (linked.segment, Vec::new(), Underlyings::new()));
        let size = Decimal::from(quantity) * linked.multiplier;
        match &linked.kind {
            Kind::Share(rate) => match (rate, prices.of_contract(contract)) {
                (Some(rate), Some(price)) => {
                    let margin = paise(size.abs() * price * *rate / Decimal::ONE_HUNDRED);
                    entry(underlyings, linked.underlying).parts.cash += margin;
                }
                (rate, _) => miss(if rate.is_none() { Gap::Rate } else { Gap::Price }),
            },
            Kind::Derivative(terms) => {
                if on == On::Tomorrow && rules.date(On::Tomorrow).is_some_and(|day| terms.expiry < day) {
                    continue;
                }
                match &terms.risk {
                    Some(risk) => {
                        held.push(Held { contract, underlying: linked.underlying, size, terms, risk });
                    }
                    None if rules.has_ended(terms.expiry) => {}
                    None => miss(if rules.file.is_some() { Gap::Risk } else { Gap::File }),
                }
            }
        }
    }
    let mut segments = Vec::with_capacity(books.len());
    for (segment, held, mut underlyings) in books.into_values() {
        let rules = &basis.segments[&segment];
        if let Some(day) = rules.date(on) {
            add_span(rules, day, &held, &mut underlyings);
            add_exposure(day, &held, &mut underlyings, &mut missing);
            add_delivery(basis, rules, day, &held, prices, &mut underlyings, &mut missing);
        }
        segments.push(SegmentMargin { segment, underlyings: underlyings.into_values().collect() });
    }
    Margin { segments, missing }
}

/// What a position would need if it were the only one, so without what the others offset. A bought option needs nothing.
/// `None` when something it follows from is missing.
pub fn margin_alone(basis: &Basis, position: (i64, i64), prices: &impl Prices) -> Option<Decimal> {
    let alone = margin(basis, On::Today, [position], prices);
    alone.missing.is_empty().then(|| alone.total())
}

fn entry(underlyings: &mut Underlyings, underlying: i64) -> &mut UnderlyingMargin {
    underlyings.entry(underlying).or_insert_with(|| UnderlyingMargin { underlying, ..Default::default() })
}

/// Contracts on their last day are margined for themselves: from the next day on they offset nothing.
fn add_span(rules: &SegmentBasis, day: Date, held: &[Held], underlyings: &mut Underlyings) {
    for on_last_day in [false, true] {
        let mine: Vec<&Held> = held.iter().filter(|h| (h.terms.expiry == day) == on_last_day).collect();
        let positions: Vec<Position> =
            mine.iter().map(|h| Position { risk: h.risk, units: h.size / h.risk.factor }).collect();
        for span in span(&rules.commodities, &positions) {
            let of = mine.iter().find(|h| h.risk.commodity == span.commodity);
            let underlying = of.expect("a result comes from a position").underlying;
            let margin = entry(underlyings, underlying);
            margin.parts.span += span.margin;
            margin.spans.push(span);
        }
    }
}

fn add_exposure(day: Date, held: &[Held], underlyings: &mut Underlyings, missing: &mut Vec<Missing>) {
    let mut exposed: BTreeMap<i64, (ExposureRate, UnderlyingKind, Vec<Exposed>)> = BTreeMap::new();
    for h in held {
        let is_bought_option = h.terms.option.is_some() && h.size.is_sign_positive();
        if is_bought_option {
            continue;
        }
        let mut miss = |what| missing.push(Missing { contract: h.contract, what });
        let Some(rate) = h.terms.rate else {
            miss(Gap::Rate);
            continue;
        };
        // an option is a share of the value of what it depends on
        let underlying_price = if h.terms.option.is_some() { h.risk.underlying_value } else { Some(h.risk.value) };
        let Some(underlying_price) = underlying_price else {
            miss(Gap::Price);
            continue;
        };
        match rate {
            Rate::Exposure(rate) => {
                let (_, _, all) = exposed.entry(h.underlying).or_insert_with(|| (rate, h.terms.kind, Vec::new()));
                let exposed = Exposed {
                    size: h.size,
                    expiry: h.terms.expiry,
                    price: h.risk.value,
                    underlying_price,
                    option: h.terms.option,
                    listed: h.terms.listed,
                };
                if exposed.lacks_a_rate(&rate, h.terms.kind) {
                    miss(Gap::Rate);
                }
                all.push(exposed);
            }
            Rate::Commodity(rate) => {
                let charges = charges(&rate, h.size, underlying_price, h.terms.option.is_some());
                let parts = &mut entry(underlyings, h.underlying).parts;
                parts.exposure += charges.extreme_loss;
                parts.additional += charges.additional;
                parts.tender += charges.tender;
                parts.delivery += charges.delivery;
            }
        }
    }
    for (underlying, (rate, kind, positions)) in exposed {
        entry(underlyings, underlying).parts.exposure += exposure(&rate, kind, day, &positions);
    }
}

/// Bought options on shares, once their expiry is near.
fn add_delivery(
    basis: &Basis,
    rules: &SegmentBasis,
    day: Date,
    held: &[Held],
    prices: &impl Prices,
    underlyings: &mut Underlyings,
    missing: &mut Vec<Missing>,
) {
    let mut expiries: BTreeMap<(i64, Date), Vec<&Held>> = BTreeMap::new();
    for h in held.iter().filter(|h| h.terms.kind == UnderlyingKind::Share) {
        expiries.entry((h.underlying, h.terms.expiry)).or_default().push(h);
    }
    for ((underlying, expiry), held) in expiries {
        let Some(step) = rules.trading_days_left(day, expiry).and_then(delivery::step) else { continue };
        let Some(bought) = held.iter().find(|h| h.terms.option.is_some() && h.size.is_sign_positive()) else {
            continue;
        };
        let mut miss = |what| missing.push(Missing { contract: bought.contract, what });
        let Some(rate) = basis.share_rate(underlying) else {
            miss(Gap::Rate);
            continue;
        };
        let Some(price) = prices.of_underlying(underlying) else {
            miss(Gap::Price);
            continue;
        };
        let deliverable: Vec<_> = held.iter().map(|h| Deliverable { size: h.size, option: h.terms.option }).collect();
        let value = delivery::shares(price, &deliverable) * price;
        entry(underlyings, underlying).parts.delivery +=
            paise(value * rate / Decimal::ONE_HUNDRED * step / Decimal::ONE_HUNDRED);
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use reference::Side::{Call, Put};
    use rust_decimal::dec;

    use super::*;
    use crate::domain::made_up::*;

    /// A client's positions, by the numbers that `made_up` gives the contracts.
    fn of(day: &Day, on: On, positions: &[(i64, i64)]) -> Margin {
        margin(&day.basis(), on, positions.iter().copied(), &SharePrice(dec!(1000)))
    }

    fn today(day: &Day, positions: &[(i64, i64)]) -> Margin {
        let out = of(day, On::Today, positions);
        assert_eq!(out.missing, []);
        out
    }

    fn one(margin: &Margin) -> &UnderlyingMargin {
        let [segment] = &margin.segments[..] else { panic!("one segment: {margin:?}") };
        let [underlying] = &segment.underlyings[..] else { panic!("one underlying: {segment:?}") };
        underlying
    }

    #[test]
    fn r1_a_position_counts_with_its_multiplier_in_the_units_of_the_file() {
        // 2 lots of a future on 100 barrels, which the file counts as one unit each
        let mut day = Day::new(MONDAY);
        let oil = day.commodity("OIL", JAN, dec!(100), dec!(4200));
        assert_eq!(one(&today(&day, &[(oil, 2)])).parts.span, dec!(8400));
    }

    #[test]
    fn r3_a_credit_in_one_segment_never_lowers_another() {
        let mut day = Day::new(MONDAY);
        let nse = day.option(Segment::NseFo, "ALPHA", JAN, Call, dec!(900));
        let sold = day.option(Segment::NseFo, "ALPHA", JAN, Call, dec!(1300));
        let bse = day.future(Segment::BseFo, "ALPHA", JAN);
        let out = today(&day, &[(nse, 100), (sold, -1), (bse, 100)]);
        let [first, second] = &out.segments[..] else { panic!("two segments") };
        assert_eq!((first.segment, second.segment), (Segment::BseFo, Segment::NseFo));
        assert!(second.parts().span < dec!(0), "the bought options are worth more than the risk");
        assert_eq!(second.parts().total(), second.parts().exposure);
        assert_eq!(out.total(), first.parts().total() + second.parts().total());
    }

    #[test]
    fn r3_within_a_segment_a_credit_of_one_underlying_lowers_the_others() {
        let mut day = Day::new(MONDAY);
        let bought = day.option(Segment::NseFo, "ALPHA", JAN, Call, dec!(900));
        let sold = day.option(Segment::NseFo, "ALPHA", JAN, Call, dec!(1300));
        let other = day.future(Segment::NseFo, "BETA", JAN);
        let alone = today(&day, &[(other, 100)]).segments[0].parts();
        let both = today(&day, &[(other, 100), (bought, 100), (sold, -1)]).segments[0].parts();
        assert!(both.span < alone.span);
    }

    #[test]
    fn r4_what_expires_today_offsets_nothing() {
        let mut day = Day::new(EXPIRY);
        let near = day.future(Segment::NseFo, "ALPHA", EXPIRY);
        let far = day.future(Segment::NseFo, "ALPHA", FEB);
        let out = today(&day, &[(near, 100), (far, -100)]);
        assert_eq!(one(&out).spans.len(), 2);
        assert_eq!(one(&out).parts.span, dec!(20000), "each pays its own 10000");
        let mut before = Day::new(MONDAY);
        let near = before.future(Segment::NseFo, "ALPHA", EXPIRY);
        let far = before.future(Segment::NseFo, "ALPHA", FEB);
        assert_eq!(one(&today(&before, &[(near, 100), (far, -100)])).parts.span, dec!(0));
    }

    #[test]
    fn r5_futures_and_sold_options_pay_exposure_and_bought_options_do_not() {
        let mut day = Day::new(MONDAY);
        let future = day.future(Segment::NseFo, "ALPHA", JAN);
        let option = day.option(Segment::NseFo, "ALPHA", JAN, Put, dec!(1000));
        let exposure = |positions: &[(i64, i64)]| one(&today(&day, positions)).parts.exposure;
        assert_eq!(exposure(&[(future, 100)]), dec!(3500));
        assert_eq!(exposure(&[(option, -100)]), dec!(3500));
        assert_eq!(exposure(&[(option, 100)]), dec!(0));
    }

    #[test]
    fn r5_a_share_has_the_same_exposure_rate_on_bse() {
        let mut day = Day::new(MONDAY);
        day.future(Segment::NseFo, "ALPHA", JAN);
        let bse = day.future(Segment::BseFo, "ALPHA", JAN);
        assert_eq!(one(&today(&day, &[(bse, 100)])).parts.exposure, dec!(3500));
    }

    #[test]
    fn r16_a_position_alone_offsets_nothing() {
        let mut day = Day::new(MONDAY);
        let near = day.future(Segment::NseFo, "ALPHA", JAN);
        let far = day.future(Segment::NseFo, "ALPHA", FEB);
        let bought = day.option(Segment::NseFo, "ALPHA", JAN, Call, dec!(900));
        let share = day.share("ALPHA", Some(dec!(12.5)));
        let oil = day.commodity("OIL", JAN, dec!(100), dec!(4200));
        let (without_risk, without_rate) = (day.future(Segment::NseFo, "BETA", JAN), day.share("GAMMA", None));
        day.leave_out_of_the_file(without_risk);
        let basis = day.basis();
        let alone = |position| margin_alone(&basis, position, &SharePrice(dec!(1000)));
        // SPAN and exposure of a hundred
        assert_eq!((alone((near, 100)), alone((far, -100))), (Some(dec!(13500)), Some(dec!(13500))));
        assert!(today(&day, &[(near, 100), (far, -100)]).total() < dec!(13500));
        assert_eq!(alone((bought, 100)), Some(dec!(0)));
        assert_eq!(alone((share, -40)), Some(dec!(5000)));
        assert_eq!(alone((oil, 1)), Some(dec!(10200)), "with what MCX adds, and without its delivery margin");
        assert_eq!((alone((without_risk, 1)), alone((without_rate, 1))), (None, None));
    }

    #[test]
    fn r7_mcx_adds_its_own_margins_and_the_delivery_one_is_in_no_total() {
        let mut day = Day::new(MONDAY);
        let oil = day.commodity("OIL", JAN, dec!(100), dec!(4200));
        let parts = one(&today(&day, &[(oil, 1)])).parts;
        // on 100 x 1000 rupees
        let expected = (dec!(1000), dec!(2000), dec!(3000), dec!(20000));
        assert_eq!((parts.exposure, parts.additional, parts.tender, parts.delivery), expected);
        assert_eq!(parts.total(), dec!(4200) + dec!(6000));
    }

    #[test]
    fn r8_the_whole_position_in_a_share_pays_its_rate_at_the_current_price() {
        let mut day = Day::new(MONDAY);
        let share = day.share("ALPHA", Some(dec!(12.5)));
        assert_eq!(today(&day, &[(share, 40)]).total(), dec!(5000));
        assert_eq!(today(&day, &[(share, -40)]).total(), dec!(5000));
    }

    #[test]
    fn r9_the_delivery_margin_grows_towards_the_expiry_and_is_in_no_total() {
        // the expiry is a Thursday; the week before it has a holiday on Tuesday
        let steps = [
            (date(2027, 1, 19), dec!(0)),
            (date(2027, 1, 20), dec!(3125)),
            (date(2027, 1, 21), dec!(2500)),
            (date(2027, 1, 22), dec!(5000)),
            (date(2027, 1, 25), dec!(7500)),
            (date(2027, 1, 27), dec!(10000)),
            (JAN, dec!(12500)),
        ];
        for (at, expected) in steps {
            let mut day = Day::new(at);
            day.holiday(date(2027, 1, 26));
            day.share("ALPHA", Some(dec!(12.5)));
            let call = day.option(Segment::NseFo, "ALPHA", JAN, Call, dec!(900));
            let out = today(&day, &[(call, 100)]);
            assert_eq!((one(&out).parts.delivery, out.total()), (expected, dec!(0)), "{at}");
        }
    }

    #[test]
    fn r9_tomorrow_has_the_delivery_margin_of_the_next_trading_day() {
        for (at, expected) in [(date(2027, 1, 20), dec!(3125)), (date(2027, 1, 21), dec!(2500)), (JAN, dec!(12500))] {
            let mut day = Day::new(at.yesterday().unwrap());
            day.share("ALPHA", Some(dec!(12.5)));
            let call = day.option(Segment::NseFo, "ALPHA", JAN, Call, dec!(900));
            day.holiday(date(2027, 1, 26));
            assert_eq!(one(&of(&day, On::Tomorrow, &[(call, 100)])).parts.delivery, expected, "{at}");
        }
    }

    #[test]
    fn tomorrow_leaves_out_what_expires_today() {
        let mut day = Day::new(EXPIRY);
        let near = day.future(Segment::NseFo, "ALPHA", EXPIRY);
        let far = day.future(Segment::NseFo, "ALPHA", FEB);
        let positions = [(near, 100), (far, -100)];
        assert_eq!(one(&of(&day, On::Tomorrow, &positions)).parts, one(&today(&day, &[(far, -100)])).parts);
    }

    #[test]
    fn tomorrow_sets_apart_what_expires_tomorrow() {
        let mut day = Day::new(EXPIRY.yesterday().unwrap());
        let near = day.future(Segment::NseFo, "ALPHA", EXPIRY);
        let far = day.future(Segment::NseFo, "ALPHA", FEB);
        let positions = [(near, 100), (far, -100)];
        assert_eq!(one(&today(&day, &positions)).parts.span, dec!(0));
        assert_eq!(one(&of(&day, On::Tomorrow, &positions)).parts.span, dec!(20000));
    }

    fn missing(day: &Day, positions: &[(i64, i64)]) -> Vec<Missing> {
        of(day, On::Today, positions).missing
    }

    #[test]
    fn e3_a_contract_without_risk_is_named_and_the_rest_is_calculated() {
        let mut day = Day::new(MONDAY);
        let known = day.future(Segment::NseFo, "ALPHA", JAN);
        let unknown = day.future(Segment::NseFo, "ALPHA", FEB);
        day.leave_out_of_the_file(unknown);
        let out = of(&day, On::Today, &[(known, 100), (unknown, 100), (99, 1)]);
        let gaps = [(unknown, Gap::Risk), (99, Gap::Contract)].map(|(contract, what)| Missing { contract, what });
        assert_eq!(out.missing, gaps);
        assert_eq!(out.total(), dec!(13500));
    }

    #[test]
    fn e3_after_the_close_a_contract_that_expired_today_is_over_and_not_missing() {
        let mut day = Day::new(EXPIRY);
        let ended = day.future(Segment::NseFo, "ALPHA", EXPIRY);
        let gone = day.future(Segment::NseFo, "ALPHA", FEB);
        day.leave_out_of_the_file(ended);
        day.leave_out_of_the_file(gone);
        assert_eq!(missing(&day, &[(ended, 100)]), [Missing { contract: ended, what: Gap::Risk }]);
        day.file_is_after_close = true;
        assert_eq!(missing(&day, &[(ended, 100), (gone, 100)]), [Missing { contract: gone, what: Gap::Risk }]);
    }

    #[test]
    fn e4_a_missing_rate_or_price_never_counts_as_zero() {
        let mut day = Day::new(MONDAY);
        let without_rate = day.share("ALPHA", None);
        let without_price = day.share("NOPRICE", Some(dec!(12.5)));
        let gaps = [(without_rate, Gap::Rate), (without_price, Gap::Price)];
        let out = margin(&day.basis(), On::Today, [(without_rate, 1), (without_price, 1)], &NoPrices);
        assert_eq!(out.missing, gaps.map(|(contract, what)| Missing { contract, what }));
        let mut day = Day::new(MONDAY);
        let future = day.future(Segment::NseFo, "GAMMA", JAN);
        assert_eq!(missing(&day, &[(future, 1)]), [Missing { contract: future, what: Gap::Rate }]);
    }

    #[test]
    fn e4_a_segment_without_a_file_is_named() {
        let mut day = Day::new(MONDAY);
        let future = day.future(Segment::NseFo, "ALPHA", JAN);
        day.has_files = false;
        assert_eq!(missing(&day, &[(future, 1)]), [Missing { contract: future, what: Gap::File }]);
    }
}
