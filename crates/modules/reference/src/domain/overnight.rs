//! What the exchange made of the futures and options on a share over one night.
//!
//! For a bonus, a split or a right it divides every strike and multiplies every lot by one factor. For a large dividend
//! it takes the amount off every strike. The old contracts leave the file and the new ones stand in it as if they had
//! always been there, so the only trace is the pattern of all strikes together.

use std::collections::{BTreeMap, HashMap, HashSet};

use jiff::civil::Date;
use rust_decimal::{Decimal, dec};

use crate::domain::closing::ClosingPrices;
use crate::domain::company_action::Ratio;
use crate::domain::contract::{Identity, Side};

/// To this the exchanges round a strike.
const ROUNDED_TO: Decimal = dec!(0.05);
/// How far the change of the lot may be from that of the strikes, because lots are whole numbers.
const LOT_TOLERANCE: Decimal = dec!(0.01);
/// So many of the old strikes must have a new one, in hundredths.
const NEEDED: usize = 80;
/// Strikes of which the change is guessed. One could have left the file for another reason.
const TRIED: usize = 3;
/// As many as the database keeps.
const DECIMALS: u32 = 6;

/// A future or an option as one contract file has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub id: i64,
    pub identity: Identity,
    pub lot: i64,
}

/// A contract that went on as another one, or as itself with other terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub contract: i64,
    pub became: i64,
    pub lot_before: i64,
    pub lot_after: i64,
    /// Taken off the strike of an option, or off the price of a future.
    pub lowered: Decimal,
}

impl Change {
    pub fn ratio(&self) -> Ratio {
        Ratio { after: self.lot_after.into(), before: self.lot_before.into() }
    }

    /// What the contract closed at before, in the terms it has now. `contract` is what it is.
    pub fn closing(&self, contract: &Identity, before: &ClosingPrices) -> ClosingPrices {
        let ratio = self.ratio();
        let spot = |price: Decimal| ratio.price(price - self.lowered).round_dp(DECIMALS);
        // the strike of an option falls with the share, so its own price stays
        let is_future = matches!(contract, Identity::Future { .. });
        let own = |price: Decimal| if is_future { spot(price) } else { ratio.price(price).round_dp(DECIMALS) };
        ClosingPrices {
            close: before.close.map(own),
            previous_close: before.previous_close.map(own),
            settlement: before.settlement.map(own),
            underlying: before.underlying.map(spot),
            open_interest: before.open_interest.map(|held| ratio.quantity(held)),
        }
    }
}

/// How a strike of the day before could have become one of this day.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Rule {
    /// Only the symbol is another one, or nothing changed.
    Same,
    /// `after` was `before`, and all others changed by the same factor.
    Divided {
        before: Decimal,
        after: Decimal,
    },
    Lowered(Decimal),
}

impl Rule {
    fn strike(self, strike: Decimal) -> Decimal {
        match self {
            Self::Same => strike,
            Self::Divided { before, after } => strike * after / before,
            Self::Lowered(by) => strike - by,
        }
    }

    /// The strikes that the factor was taken from are rounded, and that grows with the distance from them.
    fn tolerance(self, strike: Decimal) -> Decimal {
        match self {
            Self::Same => Decimal::ZERO,
            Self::Divided { before, .. } => ROUNDED_TO * (Decimal::ONE + strike / before),
            Self::Lowered(_) => ROUNDED_TO,
        }
    }
}

/// The strikes of one expiry and side.
type Chains<'a> = BTreeMap<(Date, bool), BTreeMap<Decimal, &'a Listed>>;

fn chains(all: &[Listed]) -> Chains<'_> {
    let mut out = Chains::new();
    for contract in all {
        if let Identity::Option { expiry, strike, side, .. } = &contract.identity {
            out.entry((*expiry, *side == Side::Call)).or_default().insert(*strike, contract);
        }
    }
    out
}

/// The changes among all futures and options on one share. `before` are those of the day before that have not expired,
/// and `dividend` is what the share pays from this day on. `None` when the strikes do not say clearly what happened.
pub fn overnight(before: &[Listed], now: &[Listed], dividend: Decimal) -> Option<Vec<Change>> {
    let (old, new) = (chains(before), chains(now));
    let becomes = |rule: Rule| -> Vec<Option<&Listed>> {
        let of_chain = |(key, strikes): (&(Date, bool), &BTreeMap<Decimal, &Listed>)| {
            let chain = new.get(key);
            strikes.keys().map(|k| nearest(chain?, rule.strike(*k), rule.tolerance(*k))).collect::<Vec<_>>()
        };
        old.iter().flat_map(of_chain).collect()
    };
    let explained = |of: &[Option<&Listed>]| of.iter().flatten().count();

    let mut found: Vec<(Rule, Vec<Option<&Listed>>)> = Vec::new();
    for rule in guesses(&old, &new, dividend) {
        let result = becomes(rule);
        let most = found.first().map_or(0, |(_, r)| explained(r));
        if explained(&result) > most {
            found.clear();
        }
        if explained(&result) >= most && !found.iter().any(|(_, r)| *r == result) {
            found.push((rule, result));
        }
    }
    let (rule, result) = match &found[..] {
        [only] => only,
        // The dividend that was paid says by how much the strikes fell, and not whether they did: the exchange leaves
        // them as they are for an ordinary one.
        several if several.iter().any(|(rule, _)| *rule == Rule::Same) => return None,
        several => several.iter().find(|(rule, _)| dividend > Decimal::ZERO && *rule == Rule::Lowered(dividend))?,
    };
    if explained(result) * 100 < result.len() * NEEDED {
        return None;
    }

    let options = old.values().flat_map(BTreeMap::values).zip(result);
    let options = options.filter_map(|(was, is)| Some((*was, (*is)?)));
    let futures_now: HashMap<Date, &Listed> = futures(now).collect();
    let lowered = if let Rule::Lowered(by) = rule { *by } else { Decimal::ZERO };
    let futures = futures(before).filter_map(|(expiry, was)| Some((was, *futures_now.get(&expiry)?)));
    let changes = options.chain(futures).map(|(was, is)| {
        let (contract, became) = (was.id, is.id);
        // a lot can change without any action, and then every share is still one
        let (lot_before, lot_after) = if let Rule::Divided { .. } = rule { (was.lot, is.lot) } else { (1, 1) };
        Change { contract, became, lot_before, lot_after, lowered }
    });
    let changes = changes.filter(|c| c.contract != c.became || !c.ratio().is_one() || !c.lowered.is_zero());
    let mut taken = HashSet::new();
    let changes: Vec<Change> = changes.collect();
    changes.iter().all(|c| taken.insert(c.became)).then_some(changes)
}

fn futures(all: &[Listed]) -> impl Iterator<Item = (Date, &Listed)> {
    all.iter().filter_map(|c| if let Identity::Future { expiry, .. } = &c.identity { Some((*expiry, c)) } else { None })
}

fn nearest<'a>(chain: &BTreeMap<Decimal, &'a Listed>, wanted: Decimal, tolerance: Decimal) -> Option<&'a Listed> {
    let near = chain.range(wanted - tolerance..=wanted + tolerance);
    near.min_by_key(|(strike, _)| (**strike - wanted).abs()).map(|(_, contract)| *contract)
}

/// Every change that would take one of the largest old strikes to a new one.
fn guesses(old: &Chains<'_>, new: &Chains<'_>, dividend: Decimal) -> Vec<Rule> {
    let mut out = vec![Rule::Same];
    if dividend > Decimal::ZERO {
        out.push(Rule::Lowered(dividend));
    }
    let Some((key, strikes)) = old.iter().max_by_key(|(_, strikes)| strikes.len()) else { return out };
    let Some(chain) = new.get(key) else { return out };
    for (before, was) in strikes.iter().rev().take(TRIED) {
        for (after, is) in chain {
            if was.lot == is.lot {
                if before > after {
                    out.push(Rule::Lowered(before - after));
                }
                continue;
            }
            if *after <= Decimal::ZERO {
                continue;
            }
            // the strike falls as the lot grows
            let agrees = Decimal::from(is.lot) * after / (Decimal::from(was.lot) * before);
            if (agrees - Decimal::ONE).abs() <= LOT_TOLERANCE {
                out.push(Rule::Divided { before: *before, after: *after });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    const EXPIRY: Date = date(2027, 1, 28);

    /// A future and calls and puts at these strikes, numbered from `first`.
    fn listed(first: i64, symbol: &str, lot: i64, strikes: impl IntoIterator<Item = Decimal>) -> Vec<Listed> {
        let symbol = symbol.to_string();
        let mut all = vec![Identity::Future { symbol: symbol.clone(), expiry: EXPIRY }];
        for strike in strikes {
            for side in [Side::Call, Side::Put] {
                all.push(Identity::Option { symbol: symbol.clone(), expiry: EXPIRY, strike, side });
            }
        }
        all.into_iter().zip(first..).map(|(identity, id)| Listed { id, identity, lot }).collect()
    }

    fn steps(from: i64, to: i64, step: usize) -> impl Iterator<Item = Decimal> {
        (from..=to).step_by(step).map(Decimal::from)
    }

    /// A contract that both days have keeps its number, as in the database.
    fn same_numbers(before: &[Listed], mut now: Vec<Listed>) -> Vec<Listed> {
        for contract in &mut now {
            if let Some(old) = before.iter().find(|b| b.identity == contract.identity) {
                contract.id = old.id;
            }
        }
        now
    }

    /// The old strike of every option next to its new one, and the change of the lot.
    fn strikes(before: &[Listed], now: &[Listed], changes: &[Change]) -> Vec<(Decimal, Decimal, i64, i64)> {
        let strike = |all: &[Listed], id: i64| match all.iter().find(|c| c.id == id).unwrap().identity {
            Identity::Option { strike, side: Side::Call, .. } => Some(strike),
            _ => None,
        };
        let one = |c: &Change| Some((strike(before, c.contract)?, strike(now, c.became)?, c.lot_before, c.lot_after));
        changes.iter().filter_map(one).collect()
    }

    #[test]
    fn r22_a_split_divides_every_strike_and_keeps_the_future() {
        let before = listed(1, "ACME", 100, steps(1000, 1200, 10));
        let now = same_numbers(&before, listed(100, "ACME", 500, steps(200, 240, 1)));
        let changes = overnight(&before, &now, Decimal::ZERO).unwrap();
        let found = strikes(&before, &now, &changes);
        assert_eq!((found.len(), found[0]), (21, (dec!(1000), dec!(200), 100, 500)));
        let future = changes.iter().find(|c| c.contract == 1).unwrap();
        assert_eq!((future.became, future.lot_before, future.lot_after), (1, 100, 500));
    }

    #[test]
    fn r22_a_strike_that_both_days_have_is_another_option_all_the_same() {
        let before = listed(1, "ACME", 100, steps(100, 300, 10));
        let now = same_numbers(&before, listed(100, "ACME", 200, steps(50, 150, 5)));
        let found = strikes(&before, &now, &overnight(&before, &now, Decimal::ZERO).unwrap());
        assert!(found.contains(&(dec!(300), dec!(150), 100, 200)) && found.contains(&(dec!(100), dec!(50), 100, 200)));
        assert_eq!(found.len(), 21);
    }

    #[test]
    fn r22_a_factor_with_many_places_is_found_through_rounded_strikes_and_lots() {
        let factor = dec!(1.0345);
        let before = listed(1, "ACME", 550, steps(900, 1200, 20));
        let after = steps(900, 1200, 20).map(|k| (k / factor / ROUNDED_TO).round() * ROUNDED_TO);
        let now = listed(100, "ACME", 569, after.chain(steps(900, 1160, 20)));
        let found = strikes(&before, &now, &overnight(&before, &now, Decimal::ZERO).unwrap());
        assert_eq!((found.len(), found[0]), (16, (dec!(900), dec!(870.00), 550, 569)));
    }

    #[test]
    fn a_large_dividend_lowers_strikes_and_futures() {
        let before = listed(1, "ACME", 100, steps(300, 500, 10));
        let lower = steps(300, 500, 10).map(|k| k - dec!(10.25));
        let now = same_numbers(&before, listed(100, "ACME", 100, lower));
        let changes = overnight(&before, &now, Decimal::ZERO).unwrap();
        assert_eq!(strikes(&before, &now, &changes)[0], (dec!(300), dec!(289.75), 1, 1));
        let future = changes.iter().find(|c| c.contract == 1).unwrap();
        let closing = ClosingPrices { close: Some(dec!(405)), underlying: Some(dec!(400)), ..Default::default() };
        let now_at = |of: &Identity| (future.closing(of, &closing).close, future.closing(of, &closing).underlying);
        assert_eq!(now_at(&before[0].identity), (Some(dec!(394.75)), Some(dec!(389.75))));
        assert_eq!(now_at(&before[1].identity), (Some(dec!(405)), Some(dec!(389.75))), "an option keeps its price");
    }

    #[test]
    fn r22_a_split_divides_the_closing_prices_and_multiplies_what_is_open() {
        let change = Change { contract: 1, became: 1, lot_before: 100, lot_after: 500, lowered: Decimal::ZERO };
        let before = ClosingPrices {
            close: Some(dec!(50)),
            previous_close: Some(dec!(45)),
            settlement: Some(dec!(51)),
            underlying: Some(dec!(1000)),
            open_interest: Some(1200),
        };
        let option = &listed(1, "ACME", 100, [dec!(1000)])[1].identity;
        let wanted = ClosingPrices {
            close: Some(dec!(10)),
            previous_close: Some(dec!(9)),
            settlement: Some(dec!(10.2)),
            underlying: Some(dec!(200)),
            open_interest: Some(6000),
        };
        assert_eq!(change.closing(option, &before), wanted);
    }

    #[test]
    fn a_dividend_of_a_whole_step_is_told_apart_by_what_was_paid() {
        let before = listed(1, "ACME", 100, steps(300, 500, 10));
        let now = same_numbers(&before, listed(100, "ACME", 100, steps(290, 490, 10)));
        let found = strikes(&before, &now, &overnight(&before, &now, Decimal::ZERO).unwrap());
        assert_eq!((found.len(), found[1]), (21, (dec!(310), dec!(300), 1, 1)), "no old strike is without a new one");
        // the same, but the lowest strike is not there: ten rupees less, or one strike that left the file
        let short = same_numbers(&before, listed(100, "ACME", 100, steps(300, 490, 10)));
        assert_eq!(overnight(&before, &short, Decimal::ZERO), None);
        assert_eq!(overnight(&before, &short, dec!(10)), None, "an ordinary dividend moves no strike");
        // ten or twenty less, and not the same
        let twice = same_numbers(&before, listed(100, "ACME", 100, steps(290, 470, 10)));
        assert_eq!(overnight(&before, &twice, Decimal::ZERO), None);
        let paid = overnight(&before, &twice, dec!(20)).unwrap();
        assert_eq!(strikes(&before, &twice, &paid)[0], (dec!(310), dec!(290), 1, 1));
    }

    #[test]
    fn a_dividend_of_a_whole_step_that_leaves_every_old_strike_in_the_file_is_not_taken_for_nothing() {
        let before = listed(1, "ACME", 100, steps(300, 500, 10));
        let now = same_numbers(&before, listed(100, "ACME", 100, steps(290, 500, 10)));
        assert_eq!(overnight(&before, &now, dec!(10)), None);
        assert_eq!(overnight(&before, &before, dec!(10)), Some(vec![]), "nothing speaks for a change");
    }

    #[test]
    fn r23_another_symbol_alone_changes_no_quantity() {
        let before = listed(1, "ACME", 100, steps(300, 500, 10));
        let now = listed(100, "NEWNAME", 100, steps(300, 520, 10));
        let changes = overnight(&before, &now, Decimal::ZERO).unwrap();
        assert_eq!((changes.len(), strikes(&before, &now, &changes)[0]), (43, (dec!(300), dec!(300), 1, 1)));
        assert_eq!((changes.last().unwrap().contract, changes.last().unwrap().became), (1, 100), "the future too");
    }

    #[test]
    fn strikes_that_only_left_the_file_change_nothing() {
        let before = listed(1, "ACME", 100, steps(300, 500, 10));
        let some = steps(300, 500, 10).filter(|k| ![dec!(310), dec!(480), dec!(330)].contains(k));
        let now = same_numbers(&before, listed(100, "ACME", 100, some));
        assert_eq!(overnight(&before, &now, Decimal::ZERO), Some(vec![]));
    }

    #[test]
    fn a_pattern_that_fits_nothing_is_not_guessed() {
        let before = listed(1, "ACME", 100, steps(300, 500, 10));
        let now = listed(100, "ACME", 300, [dec!(17), dec!(33), dec!(76), dec!(191)]);
        assert_eq!(overnight(&before, &now, Decimal::ZERO), None);
    }
}
