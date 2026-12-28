//! Cross margin: futures and shares of one account that move against each other pay only a part of their margin.
//!
//! SEBI's rules, in their order:
//! 1. an index future against the futures of all shares in the index;
//! 2. an index future against all those shares themselves;
//! 3. the future of a share against the same share;
//! 4. an index future against the future of an index that moves alike.
//!
//! Options never count. When two sides expire on different days, the benefit ends as the first expiry day begins.

use std::collections::{BTreeMap, BTreeSet};

use jiff::civil::Date;
use kernel::Segment;
use reference::UnderlyingKind;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, dec};

use crate::domain::basis::{Basis, Kind, On};
use crate::domain::margin::{Margin, Prices, margin};
use crate::domain::span::paise;

/// Percent of the margin of what offsets each other that is still to be paid.
const SAME_EXPIRY: Decimal = dec!(25);
const OTHER_EXPIRY: Decimal = dec!(35);
const AGAINST_SHARES: Decimal = dec!(25);

/// One share of an index, as the clearing corporation lists it under its own names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasketLine {
    pub index: String,
    /// Units of the index in one lot.
    pub lot: i64,
    pub share: String,
    /// How many of the share stand for one lot of the index.
    pub quantity: Decimal,
}

/// Two indices whose futures may offset each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairLine {
    pub first: String,
    pub first_lot: i64,
    pub second: String,
    /// Units of the second index that are worth one unit of the first.
    pub ratio: Decimal,
    /// Percent of the margin that is not asked for.
    pub benefit_same_expiry: Decimal,
    pub benefit_other_expiry: Decimal,
}

#[derive(Debug)]
struct Pair {
    first: i64,
    second: i64,
    first_lot: i64,
    second_lot: i64,
    /// Lots of the second index for one lot of the first.
    lots: Decimal,
    same_expiry: Decimal,
    other_expiry: Decimal,
}

#[derive(Debug)]
struct Basket {
    lot: i64,
    shares: BTreeMap<i64, Decimal>,
}

/// What may offset what, by the numbers of the underlyings.
#[derive(Debug, Default)]
pub struct CrossRules {
    baskets: BTreeMap<i64, Basket>,
    pairs: Vec<Pair>,
    /// Names of indices that have no futures of ours, or nobody has said which.
    unknown: BTreeSet<String>,
    /// Indices with shares that nobody could match, by their names. Such an index offsets nothing, because the offset
    /// needs all of its shares.
    incomplete: BTreeMap<String, BTreeSet<String>>,
}

impl CrossRules {
    /// `index` and `share` find the underlying that a name of the clearing corporation stands for.
    pub fn new(
        baskets: &[BasketLine],
        pairs: &[PairLine],
        index: impl Fn(&str) -> Option<i64>,
        share: impl Fn(&str) -> Option<i64>,
    ) -> Self {
        let mut out = Self::default();
        let mut lots = BTreeMap::new();
        let mut left_out = BTreeSet::new();
        for line in baskets {
            let Some(index) = index(&line.index) else {
                out.unknown.insert(line.index.clone());
                continue;
            };
            lots.insert(index, line.lot);
            let basket = out.baskets.entry(index).or_insert_with(|| Basket { lot: line.lot, shares: BTreeMap::new() });
            match share(&line.share) {
                Some(share) => *basket.shares.entry(share).or_default() += line.quantity,
                None => {
                    out.incomplete.entry(line.index.clone()).or_default().insert(line.share.clone());
                    left_out.insert(index);
                }
            }
        }
        out.baskets.retain(|index, _| !left_out.contains(index));
        for line in pairs {
            let (first, second) = (index(&line.first), index(&line.second));
            for (name, found) in [(&line.first, first), (&line.second, second)] {
                if found.is_none() {
                    out.unknown.insert(name.clone());
                }
            }
            // the list of pairs names only the first one's lot
            let Some(((first, second), second_lot)) = first.zip(second).and_then(|p| Some((p, *lots.get(&p.1)?)))
            else {
                continue;
            };
            out.pairs.push(Pair {
                first,
                second,
                first_lot: line.first_lot,
                second_lot,
                lots: line.ratio * Decimal::from(line.first_lot) / Decimal::from(second_lot),
                same_expiry: Decimal::ONE_HUNDRED - line.benefit_same_expiry,
                other_expiry: Decimal::ONE_HUNDRED - line.benefit_other_expiry,
            });
        }
        out
    }

    /// What keeps an index from offsetting anything, for whoever can add the missing names.
    pub fn problems(&self) -> impl Iterator<Item = String> {
        self.incomplete.iter().map(|(index, shares)| {
            format!("no cross margin against the shares of {index}: not known are {}", some_of(shares))
        })
    }

    /// Indices in the files that are none of ours. That is no problem by itself: not every index has futures.
    pub fn unknown_indices(&self) -> Option<String> {
        let is_some = !self.unknown.is_empty();
        is_some.then(|| format!("no cross margin for indices that are not known: {}", some_of(&self.unknown)))
    }
}

fn some_of(names: &BTreeSet<String>) -> String {
    let some = names.iter().take(5).map(String::as_str).collect::<Vec<_>>().join(", ");
    if names.len() > 5 { format!("{some} and {} more", names.len() - 5) } else { some }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OffsetKind {
    IndexAndItsFutures,
    IndexAndItsShares,
    FutureAndItsShare,
    TwoIndices,
}

impl OffsetKind {
    pub fn in_words(self) -> &'static str {
        match self {
            Self::IndexAndItsFutures => "index future against the futures of its shares",
            Self::IndexAndItsShares => "index future against its shares",
            Self::FutureAndItsShare => "future against its share",
            Self::TwoIndices => "futures of two indices",
        }
    }
}

/// Positions that move against each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offset {
    pub kind: OffsetKind,
    /// Contracts with the quantity taken from the position, negative when it is sold.
    pub taken: Vec<(i64, i64)>,
    /// Of their margin that is still to be paid.
    pub percent: Decimal,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CrossMargin {
    pub offsets: Vec<Offset>,
    /// How much less margin the account needs.
    pub saved: Decimal,
}

/// `positions` are those of a whole account, netted, and `whole` is their margin.
pub fn cross_margin(
    basis: &Basis,
    positions: &BTreeMap<i64, i64>,
    whole: &Margin,
    prices: &impl Prices,
) -> CrossMargin {
    let offsets = offsets(basis, positions, whole);
    if offsets.is_empty() {
        return CrossMargin::default();
    }
    let of = |positions: &BTreeMap<i64, i64>| {
        margin(basis, On::Today, positions.iter().map(|(c, q)| (*c, *q)), prices).total()
    };
    let mut rest = positions.clone();
    let mut to_pay = Decimal::ZERO;
    for offset in &offsets {
        for (contract, quantity) in &offset.taken {
            *rest.entry(*contract).or_default() -= quantity;
        }
        to_pay += paise(of(&offset.taken.iter().copied().collect()) * offset.percent / Decimal::ONE_HUNDRED);
    }
    let saved = (whole.total() - of(&rest) - to_pay).max(Decimal::ZERO);
    CrossMargin { offsets, saved }
}

/// A position that may offset another one, with what is left of it.
#[derive(Debug)]
struct Leg {
    contract: i64,
    underlying: i64,
    kind: LegKind,
    /// `None` for shares.
    expiry: Option<Date>,
    left: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LegKind {
    IndexFuture,
    ShareFuture,
    Share,
}

struct Legs {
    /// The nearest expiry first.
    legs: Vec<Leg>,
    day: Date,
}

impl Legs {
    /// Without what has no margin of its own, because it is over or something of it is missing: it would lower the
    /// margin of the other side all the same.
    fn new(basis: &Basis, positions: &BTreeMap<i64, i64>, whole: &Margin, day: Date) -> Self {
        let leg = |(contract, quantity): (&i64, &i64)| {
            if whole.missing.iter().any(|m| m.contract == *contract) {
                return None;
            }
            let linked = basis.contract(*contract)?;
            let is_of_shares = !matches!(linked.segment, Segment::Mcx | Segment::NseCurrency);
            let (kind, expiry) = match &linked.kind {
                _ if !is_of_shares => return None,
                Kind::Share(_) => (LegKind::Share, None),
                Kind::Derivative(d) if d.option.is_some() || d.risk.is_none() => return None,
                Kind::Derivative(d) => match d.kind {
                    UnderlyingKind::Index => (LegKind::IndexFuture, Some(d.expiry)),
                    UnderlyingKind::Share => (LegKind::ShareFuture, Some(d.expiry)),
                    UnderlyingKind::Commodity | UnderlyingKind::Currency => return None,
                },
            };
            Some(Leg { contract: *contract, underlying: linked.underlying, kind, expiry, left: *quantity })
        };
        let mut legs: Vec<Leg> = positions.iter().filter_map(leg).collect();
        legs.sort_by_key(|l| (l.expiry, l.underlying, l.contract));
        Self { legs, day }
    }

    /// Places of the legs of a kind that still have something left.
    fn of(&self, kind: LegKind) -> Vec<usize> {
        (0..self.legs.len()).filter(|at| self.legs[*at].kind == kind && self.legs[*at].left != 0).collect()
    }

    /// Those of one underlying that are on the other side of the market than `against`.
    fn opposite(&self, kind: LegKind, expiry: Option<Date>, underlying: i64, against: i64) -> Vec<usize> {
        let mut out = self.of(kind);
        out.retain(|at| {
            let leg = &self.legs[*at];
            leg.underlying == underlying && leg.expiry == expiry && leg.left.signum() == -against.signum()
        });
        out
    }

    /// Takes `quantity`, counted without its sign, from a leg.
    fn take(&mut self, at: usize, quantity: i64) -> (i64, i64) {
        let leg = &mut self.legs[at];
        let taken = quantity * leg.left.signum();
        leg.left -= taken;
        (leg.contract, taken)
    }

    fn take_from(&mut self, places: &[usize], mut quantity: i64, taken: &mut Vec<(i64, i64)>) {
        for at in places {
            let part = quantity.min(self.legs[*at].left.abs());
            if part > 0 {
                taken.push(self.take(*at, part));
                quantity -= part;
            }
        }
    }

    fn left_in(&self, places: &[usize]) -> i64 {
        places.iter().map(|at| self.legs[*at].left.abs()).sum()
    }

    /// Two sides that expire on different days offset each other until the first of these days begins.
    fn may_offset(&self, one: Option<Date>, other: Option<Date>) -> bool {
        match (one, other) {
            (Some(one), Some(other)) if one != other => self.day < one.min(other),
            _ => true,
        }
    }
}

fn offsets(basis: &Basis, positions: &BTreeMap<i64, i64>, whole: &Margin) -> Vec<Offset> {
    // one of the two can still be on the day before, when its files have not come
    let days = [Segment::NseFo, Segment::BseFo].iter().filter_map(|s| basis.segments.get(s)?.date(On::Today));
    let Some(day) = days.max().filter(|_| !positions.is_empty()) else { return Vec::new() };
    let mut legs = Legs::new(basis, positions, whole, day);
    let (rules, mut out) = (&basis.cross, Vec::new());
    index_against(rules, &mut legs, LegKind::ShareFuture, &mut out);
    index_against(rules, &mut legs, LegKind::Share, &mut out);
    future_against_share(&mut legs, &mut out);
    two_indices(rules, &mut legs, &mut out);
    out
}

/// Whole lots of index futures against all shares of the index at once: as many as the scarcest share allows.
fn index_against(rules: &CrossRules, legs: &mut Legs, kind: LegKind, out: &mut Vec<Offset>) {
    for at in legs.of(LegKind::IndexFuture) {
        let (index, index_expiry) = (legs.legs[at].underlying, legs.legs[at].expiry);
        let Some(basket) = rules.baskets.get(&index) else { continue };
        // the futures of all shares have to expire on one day
        let expiries: BTreeSet<Option<Date>> = legs.of(kind).into_iter().map(|at| legs.legs[at].expiry).collect();
        for expiry in expiries {
            let position = legs.legs[at].left;
            if !legs.may_offset(index_expiry, expiry) {
                continue;
            }
            let lots_of = |(share, quantity): (&i64, &Decimal)| {
                let held = legs.left_in(&legs.opposite(kind, expiry, *share, position));
                (Decimal::from(held) / quantity).floor().to_i64().unwrap_or(0)
            };
            let shares = basket.shares.iter().filter(|(_, quantity)| **quantity > Decimal::ZERO);
            let lots = shares.map(lots_of).min().unwrap_or(0).min(position.abs() / basket.lot);
            if lots == 0 {
                continue;
            }
            let mut taken = vec![legs.take(at, lots * basket.lot)];
            for (share, quantity) in &basket.shares {
                let quantity = (quantity * Decimal::from(lots)).round().to_i64().unwrap_or(0);
                let places = legs.opposite(kind, expiry, *share, position);
                legs.take_from(&places, quantity, &mut taken);
            }
            out.push(match kind {
                LegKind::Share => Offset { kind: OffsetKind::IndexAndItsShares, taken, percent: AGAINST_SHARES },
                _ => {
                    let percent = if expiry == index_expiry { SAME_EXPIRY } else { OTHER_EXPIRY };
                    Offset { kind: OffsetKind::IndexAndItsFutures, taken, percent }
                }
            });
        }
    }
}

fn future_against_share(legs: &mut Legs, out: &mut Vec<Offset>) {
    for at in legs.of(LegKind::ShareFuture) {
        let (share, position) = (legs.legs[at].underlying, legs.legs[at].left);
        let places = legs.opposite(LegKind::Share, None, share, position);
        let quantity = legs.left_in(&places).min(position.abs());
        if quantity > 0 {
            let mut taken = vec![legs.take(at, quantity)];
            legs.take_from(&places, quantity, &mut taken);
            out.push(Offset { kind: OffsetKind::FutureAndItsShare, taken, percent: AGAINST_SHARES });
        }
    }
}

/// Whole lots of what the shares have left of the index futures.
fn two_indices(rules: &CrossRules, legs: &mut Legs, out: &mut Vec<Offset>) {
    for pair in rules.pairs.iter().filter(|p| p.lots > Decimal::ZERO) {
        let of = |legs: &Legs, index: i64| {
            let mut places = legs.of(LegKind::IndexFuture);
            places.retain(|at| legs.legs[*at].underlying == index);
            places
        };
        for first in of(legs, pair.first) {
            for second in of(legs, pair.second) {
                let (one, other) = (&legs.legs[first], &legs.legs[second]);
                if one.left.signum() * other.left.signum() != -1 || !legs.may_offset(one.expiry, other.expiry) {
                    continue;
                }
                let is_same_expiry = one.expiry == other.expiry;
                let (first_lots, second_lots) = (one.left.abs() / pair.first_lot, other.left.abs() / pair.second_lot);
                let fit = (Decimal::from(second_lots) / pair.lots).floor().to_i64().unwrap_or(0);
                let first_lots = first_lots.min(fit);
                let second_lots =
                    (Decimal::from(first_lots) * pair.lots).round().to_i64().unwrap_or(0).min(second_lots);
                if first_lots == 0 || second_lots == 0 {
                    continue;
                }
                let taken = vec![
                    legs.take(first, first_lots * pair.first_lot),
                    legs.take(second, second_lots * pair.second_lot),
                ];
                let percent = if is_same_expiry { pair.same_expiry } else { pair.other_expiry };
                out.push(Offset { kind: OffsetKind::TwoIndices, taken, percent });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use reference::Side;

    use super::*;
    use crate::domain::made_up::*;

    /// In the made-up day a unit of an index future needs 120 rupees, of the future of a share 135, and of a share 200.
    struct Book {
        day: Day,
    }

    /// One lot of INDEX is 10 units, and stands for 20 ALPHA and 5 BETA. One lot of OTHER is 5 units.
    fn book(date: Date) -> Book {
        let line = |index: &str, lot, share: &str, quantity| BasketLine {
            index: index.into(),
            lot,
            share: share.into(),
            quantity,
        };
        let mut day = Day::new(date);
        day.baskets = vec![
            line("INDEX", 10, "ALPHA", dec!(20)),
            line("INDEX", 10, "BETA", dec!(5)),
            line("OTHER", 5, "GAMMA", dec!(1)),
        ];
        day.pairs = vec![PairLine {
            first: "INDEX".into(),
            first_lot: 10,
            second: "OTHER".into(),
            ratio: dec!(1.5),
            benefit_same_expiry: dec!(70),
            benefit_other_expiry: dec!(60),
        }];
        // a share is known by its futures
        for share in ["ALPHA", "BETA", "GAMMA"] {
            day.future(Segment::NseFo, share, jiff::civil::date(2027, 3, 25));
        }
        Book { day }
    }

    fn cross_of(basis: &Basis, positions: &[(i64, i64)]) -> CrossMargin {
        let positions: BTreeMap<i64, i64> = positions.iter().copied().collect();
        let prices = SharePrice(dec!(1000));
        let whole = margin(basis, On::Today, positions.iter().map(|(c, q)| (*c, *q)), &prices);
        cross_margin(basis, &positions, &whole, &prices)
    }

    impl Book {
        fn cross(&self, positions: &[(i64, i64)]) -> CrossMargin {
            cross_of(&self.day.basis(), positions)
        }

        fn index(&mut self, symbol: &str, expiry: Date) -> i64 {
            self.day.index_future(Segment::NseFo, symbol, expiry)
        }

        fn future(&mut self, symbol: &str, expiry: Date) -> i64 {
            self.day.future(Segment::NseFo, symbol, expiry)
        }

        fn share(&mut self, symbol: &str) -> i64 {
            self.day.share(symbol, Some(dec!(20)))
        }
    }

    #[test]
    fn r11_whole_lots_of_an_index_future_offset_the_futures_of_all_its_shares() {
        let mut book = book(MONDAY);
        let (index, alpha, beta) = (book.index("INDEX", JAN), book.future("ALPHA", JAN), book.future("BETA", JAN));
        let cross = book.cross(&[(index, -25), (alpha, 55), (beta, 12)]);
        let taken = vec![(index, -20), (alpha, 40), (beta, 10)];
        assert_eq!(cross.offsets, [Offset { kind: OffsetKind::IndexAndItsFutures, taken, percent: dec!(25) }]);
        // 20 x 120 and 50 x 135 rupees, of which three quarters are saved
        assert_eq!(cross.saved, dec!(6862.50));
    }

    #[test]
    fn r11_an_index_future_needs_every_share_of_the_index() {
        let mut book = book(MONDAY);
        let (index, alpha, beta) = (book.index("INDEX", JAN), book.future("ALPHA", JAN), book.future("BETA", JAN));
        for positions in [
            vec![(index, -20), (alpha, 400)],
            vec![(index, -20), (alpha, 400), (beta, 4)],
            vec![(index, -9), (alpha, 400), (beta, 100)],
            // on the same side of the market nothing offsets
            vec![(index, 20), (alpha, 400), (beta, 100)],
            vec![(index, -20), (alpha, 400), (beta, -100)],
        ] {
            assert_eq!(book.cross(&positions), CrossMargin::default(), "{positions:?}");
        }
    }

    #[test]
    fn r11_other_expiries_pay_more_and_offset_nothing_from_the_first_expiry_day_on() {
        let positions = |book: &mut Book| {
            let index = book.index("INDEX", JAN);
            [(index, -10), (book.future("ALPHA", FEB), 20), (book.future("BETA", FEB), 5)]
        };
        let mut before = book(MONDAY);
        let held = positions(&mut before);
        let cross = before.cross(&held);
        assert_eq!(cross.offsets.iter().map(|o| o.percent).collect::<Vec<_>>(), [dec!(35)]);
        // 10 x 120 and 25 x 135 rupees
        assert_eq!(cross.saved, dec!(4575) * dec!(0.65));

        let mut on_expiry = book(JAN);
        let held = positions(&mut on_expiry);
        assert_eq!(on_expiry.cross(&held), CrossMargin::default());

        let mut evening_before = book(JAN.yesterday().unwrap());
        let held = positions(&mut evening_before);
        let mut basis = evening_before.day.basis();
        assert_eq!(cross_of(&basis, &held).offsets.len(), 1);
        let bse_is_on_the_next_day = on_expiry.day.basis().segments.remove(&Segment::NseFo).unwrap();
        basis.segments.insert(Segment::BseFo, bse_is_on_the_next_day);
        assert_eq!(cross_of(&basis, &held), CrossMargin::default());
    }

    #[test]
    fn r11_what_has_no_margin_of_its_own_offsets_nothing() {
        let mut book = book(JAN);
        let (future, share) = (book.future("ALPHA", JAN), book.share("ALPHA"));
        let (other_future, without_rate) = (book.future("GAMMA", JAN), book.share("GAMMA"));
        let positions = [(future, -100), (share, 100), (other_future, -100), (without_rate, 100)];
        assert_eq!(book.cross(&positions).offsets.len(), 1, "GAMMA has no exposure rate");
        book.day.leave_out_of_the_file(future);
        assert_eq!(book.cross(&positions), CrossMargin::default(), "the file does not have the future");
        book.day.file_is_after_close = true;
        assert_eq!(book.cross(&positions), CrossMargin::default(), "the future is over");
    }

    #[test]
    fn r11_an_index_future_offsets_the_shares_themselves() {
        let mut book = book(MONDAY);
        let (index, alpha, beta) = (book.index("INDEX", JAN), book.share("ALPHA"), book.share("BETA"));
        let cross = book.cross(&[(index, -10), (alpha, 20), (beta, 5)]);
        let taken = vec![(index, -10), (alpha, 20), (beta, 5)];
        assert_eq!(cross.offsets, [Offset { kind: OffsetKind::IndexAndItsShares, taken, percent: dec!(25) }]);
        assert_eq!(cross.saved, dec!(6200) * dec!(0.75));
    }

    #[test]
    fn r11_a_future_offsets_the_same_share() {
        let mut book = book(MONDAY);
        let (future, share, other) = (book.future("ALPHA", JAN), book.share("ALPHA"), book.share("BETA"));
        let cross = book.cross(&[(future, -30), (share, 50), (other, 50)]);
        let taken = vec![(future, -30), (share, 30)];
        assert_eq!(cross.offsets, [Offset { kind: OffsetKind::FutureAndItsShare, taken, percent: dec!(25) }]);
        assert_eq!(cross.saved, dec!(10050) * dec!(0.75));
    }

    #[test]
    fn r11_futures_of_two_indices_offset_in_the_listed_ratio() {
        for (expiry, percent) in [(JAN, dec!(30)), (FEB, dec!(40))] {
            let mut book = book(MONDAY);
            let (index, other) = (book.index("INDEX", JAN), book.index("OTHER", expiry));
            // one lot of INDEX stands for 1.5 x 10 units of OTHER, which are three of its lots
            let cross = book.cross(&[(index, 30), (other, -40)]);
            let taken = vec![(index, 20), (other, -30)];
            assert_eq!(cross.offsets, [Offset { kind: OffsetKind::TwoIndices, taken, percent }]);
            assert_eq!(cross.saved, dec!(6000) * (dec!(100) - percent) / dec!(100));
        }
    }

    #[test]
    fn r11_a_position_offsets_only_once_and_futures_of_the_shares_come_first() {
        let mut book = book(MONDAY);
        let index = book.index("INDEX", JAN);
        let futures = (book.future("ALPHA", JAN), book.future("BETA", JAN));
        let shares = (book.share("ALPHA"), book.share("BETA"));
        let cross = book.cross(&[(index, -20), (futures.0, 20), (futures.1, 5), (shares.0, 90), (shares.1, 90)]);
        let kinds: Vec<OffsetKind> = cross.offsets.iter().map(|o| o.kind).collect();
        assert_eq!(kinds, [OffsetKind::IndexAndItsFutures, OffsetKind::IndexAndItsShares]);
        let of_index: i64 = cross.offsets.iter().flat_map(|o| &o.taken).filter(|t| t.0 == index).map(|t| t.1).sum();
        assert_eq!(of_index, -20);
    }

    #[test]
    fn r11_options_never_count() {
        let mut book = book(MONDAY);
        let put = book.day.option(Segment::NseFo, "ALPHA", JAN, Side::Put, dec!(1000));
        let share = book.share("ALPHA");
        assert_eq!(book.cross(&[(put, 100), (share, 100)]), CrossMargin::default());
    }

    #[test]
    fn r11_cross_margin_never_raises_a_margin() {
        let mut book = book(MONDAY);
        let (near, far, share) = (book.future("ALPHA", JAN), book.future("ALPHA", FEB), book.share("ALPHA"));
        // the two futures already offset each other, which is worth more than the share against one of them
        let cross = book.cross(&[(near, 100), (far, -100), (share, 100)]);
        assert_eq!((cross.offsets.len(), cross.saved), (1, Decimal::ZERO));
    }

    #[test]
    fn r11_an_index_with_a_share_that_nobody_knows_offsets_nothing_and_the_share_is_named() {
        let mut book = book(MONDAY);
        let line = |share: &str| BasketLine { share: share.into(), ..book.day.baskets[0].clone() };
        let more = [line("DELTA"), line("EPSILON"), BasketLine { index: "THIRD".into(), ..line("ALPHA") }];
        book.day.baskets.extend(more);
        let (index, alpha, beta) = (book.index("INDEX", JAN), book.future("ALPHA", FEB), book.future("BETA", FEB));
        assert_eq!(book.cross(&[(index, -20), (alpha, 400), (beta, 400)]), CrossMargin::default());
        let basis = book.day.basis();
        let problem = "no cross margin against the shares of INDEX: not known are DELTA, EPSILON";
        assert_eq!(basis.cross.problems().collect::<Vec<_>>(), [problem]);
        let note = "no cross margin for indices that are not known: OTHER, THIRD";
        assert_eq!(basis.cross.unknown_indices().as_deref(), Some(note));
    }

    #[test]
    fn r11_names_are_matched_by_the_desks_list_and_by_the_asset_codes_of_the_exchange() {
        let mut book = book(MONDAY);
        let (index, alpha, beta) = (book.index("INDEX", JAN), book.future("ALPHA", JAN), book.future("BETA", JAN));
        for (line, share) in book.day.baskets.iter_mut().zip(["ALPH", "BET"]) {
            (line.index, line.share) = ("IDX".into(), share.into());
        }
        let held = [(index, -10), (alpha, 20), (beta, 5)];
        assert_eq!(book.cross(&held), CrossMargin::default());
        book.day.other_names.insert((Segment::NseFo, "IDX".into()), "INDEX".into());
        book.day.asset_codes = [(alpha, "ALPH".to_string()), (beta, "bet".to_string())].into();
        assert_eq!(book.cross(&held).offsets.len(), 1);
    }
}
