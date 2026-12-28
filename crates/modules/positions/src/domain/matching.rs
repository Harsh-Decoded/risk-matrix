//! Finds the contract of every line of the broker's file, and adds the lines up.

use std::collections::{BTreeMap, HashSet};

use jiff::civil::Date;
use kernel::Segment;
use reference::{Contract, Finder, Identity, Side, in_words};
use rust_decimal::Decimal;
use trades::settings::Unit;

use crate::domain::broker_file::BrokerLine;
use crate::domain::opening::{Booked, OpeningLine};
use crate::domain::rupees::rupees_per_unit;

/// How far a holiday moves an expiry at most, in trading days.
const SHIFT: usize = 3;
/// More than any price or amount has, and as many as the database keeps.
const DECIMALS: u32 = 6;

/// A line that could not become a position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    pub line: u64,
    pub client: String,
    pub contract: String,
    pub reason: String,
}

/// What a file of the broker comes to.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Opened {
    pub lines: Vec<OpeningLine>,
    pub booked: Vec<Booked>,
    pub left_out: Vec<LeftOut>,
    /// Contracts that were not found under the broker's name for them, each with the one that was taken.
    pub taken_as: Vec<String>,
}

/// `expired` knows the contracts that ended before the day, with the closing prices of their last day.
pub struct Matching<'f> {
    day: Date,
    finder: &'f Finder,
    expired: &'f Finder,
    counts_in: Unit,
    /// Every symbol with the expiries it has, apart for futures, calls and puts.
    expiries: HashSet<(Segment, &'f str, Option<Side>, Date)>,
}

enum Found<'f> {
    Listed(&'f Contract),
    /// Not under the broker's name for it. The text says what was taken instead.
    Instead(&'f Contract, String),
    Expired(Option<(Segment, &'f Contract)>),
}

impl<'f> Matching<'f> {
    pub fn new(day: Date, finder: &'f Finder, expired: &'f Finder, counts_in: Unit) -> Self {
        let days = finder.day().days.iter();
        let expiries = days.flat_map(|(segment, d)| {
            d.contracts()
                .iter()
                .filter_map(|c| Some((*segment, c.identity.symbol(), side(&c.identity), c.identity.expiry()?)))
        });
        Self { day, finder, expired, counts_in, expiries: expiries.collect() }
    }

    pub fn open(&self, lines: &[BrokerLine]) -> Opened {
        let mut held: BTreeMap<(&str, i64), (i64, Decimal)> = BTreeMap::new();
        let mut booked: BTreeMap<(&str, String), (Option<Segment>, Decimal)> = BTreeMap::new();
        let mut taken_as: BTreeMap<String, String> = BTreeMap::new();
        let mut out = Opened::default();
        for line in lines {
            let result = self.find(line).and_then(|found| {
                let contract = match found {
                    Found::Listed(contract) => contract,
                    Found::Instead(contract, note) => {
                        taken_as.insert(line.contract.to_string(), note);
                        contract
                    }
                    Found::Expired(contract) => {
                        let gain = self.gain(line, contract)?;
                        let sum = booked.entry((&line.client, line.contract.to_string())).or_default();
                        *sum = (contract.map(|(segment, _)| segment), sum.1 + gain);
                        return Ok(());
                    }
                };
                let quantity = self.counts_in.to_exchange(line.quantity, &contract.terms)?;
                let sum = held.entry((&line.client, contract.id)).or_default();
                sum.0 = sum.0.checked_add(quantity).ok_or("the quantity is too large")?;
                sum.1 += line.cost;
                Ok(())
            });
            if let Err(reason) = result {
                let (client, contract) = (line.client.clone(), line.contract.to_string());
                out.left_out.push(LeftOut { line: line.number, client, contract, reason });
            }
        }
        let opening = |((client, contract), (quantity, cost)): ((&str, i64), (i64, Decimal))| OpeningLine {
            client: client.into(),
            contract,
            quantity,
            cost: cost.round_dp(DECIMALS),
        };
        out.lines = held.into_iter().map(opening).collect();
        let gain = |((client, contract), (segment, amount)): ((&str, String), (_, Decimal))| Booked {
            client: client.into(),
            segment,
            contract,
            amount: amount.round_dp(DECIMALS),
        };
        out.booked = booked.into_iter().map(gain).collect();
        out.taken_as = taken_as.into_iter().map(|(name, note)| format!("{name}: {note}")).collect();
        out
    }

    fn find(&self, line: &BrokerLine) -> Result<Found<'f>, String> {
        let exact = |finder: &'f Finder| {
            line.segments.iter().find_map(|s| Some((*s, finder.by_identity(*s, &named_in(*s, &line.contract))?)))
        };
        if line.contract.expiry().is_some_and(|e| e < self.day) {
            return Ok(Found::Expired(exact(self.expired)));
        }
        let found = exact(self.finder);
        if let Some(contract) = self.other_series(line, found.map(|(_, c)| c)) {
            return Ok(Found::Instead(contract, format!("it does not trade, taken as {}", contract.identity)));
        }
        if let Some((_, contract)) = found {
            return Ok(Found::Listed(contract));
        }
        match self.moved_expiry(line)? {
            Some(contract) => Ok(Found::Instead(contract, format!("not listed, taken as {}", contract.identity))),
            None => Err("no contract has this name".into()),
        }
    }

    /// A share of NSE that the broker keeps in a series without a price, when exactly one other series has one.
    fn other_series(&self, line: &BrokerLine, found: Option<&Contract>) -> Option<&'f Contract> {
        let Identity::Cash { symbol, .. } = &line.contract else { return None };
        let segment = Segment::NseCash;
        // a share that was found on BSE has no series
        if !line.segments.contains(&segment) || found.is_some_and(|c| has_close(c) || c.identity.series().is_none()) {
            return None;
        }
        let listed_as = || self.finder.other_symbol(segment, symbol).unwrap_or(symbol);
        let symbol = found.map_or_else(listed_as, |c| c.identity.symbol());
        let mut others = self.finder.series_of(segment, symbol).filter(|c| has_close(c));
        match (others.next(), others.next()) {
            (Some(only), None) => Some(only),
            _ => None,
        }
    }

    /// The same contract with an expiry close by, when the broker's one is not listed at all.
    fn moved_expiry(&self, line: &BrokerLine) -> Result<Option<&'f Contract>, String> {
        let Some(expiry) = line.contract.expiry() else { return Ok(None) };
        let calendar = &self.finder.day().calendar;
        for segment in &line.segments {
            let wanted = named_in(*segment, &line.contract);
            let is_listed = |symbol: &str| self.expiries.contains(&(*segment, symbol, side(&wanted), expiry));
            if is_listed(wanted.symbol()) || self.finder.other_symbol(*segment, wanted.symbol()).is_some_and(is_listed)
            {
                return Ok(None);
            }
            let days = |next: fn(&reference::Calendar, Segment, Date) -> Date| {
                std::iter::successors(Some(expiry), move |day| Some(next(calendar, *segment, *day))).skip(1).take(SHIFT)
            };
            let near =
                days(reference::Calendar::previous_trading_day).chain(days(reference::Calendar::next_trading_day));
            let found: Vec<&Contract> =
                near.filter_map(|e| self.finder.by_identity(*segment, &with_expiry(&wanted, e))).collect();
            match found[..] {
                [] => {}
                [only] => return Ok(Some(only)),
                _ => return Err(format!("its expiry is not listed, and {} others are close to it", found.len())),
            }
        }
        Ok(None)
    }

    /// In rupees: what the contract was worth in the end, less what it cost.
    fn gain(&self, line: &BrokerLine, contract: Option<(Segment, &Contract)>) -> Result<Decimal, String> {
        let snapshot = self.finder.day();
        let (segment, symbol) = match contract {
            Some((segment, contract)) => (segment, contract.identity.symbol()),
            // only a currency pair can be quoted in anything but rupees, and its name says so
            None => (Segment::NseCurrency, line.contract.symbol()),
        };
        let rupees = rupees_per_unit(snapshot, segment, symbol).ok_or("the rate of its currency is not known")?;
        if line.quantity.is_zero() {
            return Ok(-line.cost * rupees);
        }
        let expired = || format!("it expired on {}", line.contract.expiry().map(in_words).unwrap_or_default());
        let (_, contract) = contract.ok_or_else(|| format!("{}, and no contract has this name", expired()))?;
        let price = final_price(contract).ok_or_else(|| format!("{}, and its final price is not known", expired()))?;
        let quantity = Decimal::from(self.counts_in.to_exchange(line.quantity, &contract.terms)?);
        Ok((quantity * contract.terms.multiplier * price - line.cost) * rupees)
    }
}

fn has_close(contract: &Contract) -> bool {
    contract.closing.as_ref().and_then(|c| c.close).is_some_and(|c| c > Decimal::ZERO)
}

/// BSE has no series, whatever the broker writes.
fn named_in(segment: Segment, contract: &Identity) -> Identity {
    match contract {
        Identity::Cash { symbol, .. } if segment == Segment::BseCash => {
            Identity::Cash { symbol: symbol.clone(), series: None }
        }
        other => other.clone(),
    }
}

fn side(contract: &Identity) -> Option<Side> {
    if let Identity::Option { side, .. } = contract { Some(*side) } else { None }
}

fn with_expiry(contract: &Identity, expiry: Date) -> Identity {
    match contract.clone() {
        Identity::Future { symbol, .. } => Identity::Future { symbol, expiry },
        Identity::Option { symbol, strike, side, .. } => Identity::Option { symbol, expiry, strike, side },
        share => share,
    }
}

/// From the closing prices of the contract's last day. On that day the exchanges give an option the settlement price of
/// its underlying, so what the option was worth is counted from that.
fn final_price(contract: &Contract) -> Option<Decimal> {
    let closing = contract.closing.as_ref()?;
    let settlement = closing.settlement.filter(|p| *p > Decimal::ZERO);
    match &contract.identity {
        Identity::Option { strike, side, .. } => {
            let underlying = closing.underlying.filter(|p| *p > Decimal::ZERO).or(settlement)?;
            let worth = match side {
                Side::Call => underlying - strike,
                Side::Put => strike - underlying,
            };
            Some(worth.max(Decimal::ZERO))
        }
        _ => settlement,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use jiff::civil::date;
    use reference::{ClosingPrices, DayState, SegmentDay, Snapshot, Terms};
    use rust_decimal::dec;

    use super::*;
    use crate::domain::broker_file::tests::line;

    const DAY: Date = date(2026, 12, 29);

    fn contract(id: i64, identity: Identity, close: Option<Decimal>) -> Contract {
        let terms = Terms {
            token: id,
            name: None,
            lot_size: 1,
            multiplier: Decimal::ONE,
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        };
        let closing = close.map(|close| ClosingPrices {
            close: Some(close),
            settlement: Some(close),
            ..ClosingPrices::default()
        });
        Contract { id, identity, terms, underlying_id: 1, closing }
    }

    fn share(id: i64, symbol: &str, series: Option<&str>, close: Option<Decimal>) -> Contract {
        contract(id, Identity::Cash { symbol: symbol.into(), series: series.map(Into::into) }, close)
    }

    fn future(id: i64, symbol: &str, expiry: Date) -> Contract {
        contract(id, Identity::Future { symbol: symbol.into(), expiry }, Some(dec!(100)))
    }

    fn call(id: i64, symbol: &str, expiry: Date) -> Contract {
        contract(
            id,
            Identity::Option { symbol: symbol.into(), expiry, strike: dec!(250), side: Side::Call },
            Some(dec!(4)),
        )
    }

    fn finder(contracts: Vec<(Segment, Vec<Contract>)>) -> Finder {
        let days = contracts.into_iter().map(|(s, c)| (s, SegmentDay::new(DAY, DayState::Ready, c))).collect();
        let other_names = [((Segment::NseFo, "INDEX 50".into()), "INDEX".into())].into();
        Finder::new(Arc::new(Snapshot { days, other_names, ..Snapshot::default() }))
    }

    fn open(contracts: Vec<(Segment, Vec<Contract>)>, expired: Vec<(Segment, Vec<Contract>)>, text: &[&str]) -> Opened {
        let (finder, expired) = (finder(contracts), finder(expired));
        let lines: Vec<BrokerLine> =
            text.iter().zip(1..).map(|(t, number)| BrokerLine { number, ..line(t).unwrap() }).collect();
        Matching::new(DAY, &finder, &expired, Unit::PriceUnits).open(&lines)
    }

    /// The contract of the only line, or why it was left out.
    fn found(contracts: Vec<(Segment, Vec<Contract>)>, text: &str) -> Result<i64, String> {
        let opened = open(contracts, vec![], &[text]);
        opened.lines.first().map(|l| l.contract).ok_or_else(|| opened.left_out[0].reason.clone())
    }

    #[test]
    fn o2_a_contract_is_found_by_its_name_or_by_the_list_of_other_names() {
        let day = || {
            vec![
                (Segment::NseFo, vec![future(1, "INDEX", DAY), call(2, "INDEX", DAY)]),
                (Segment::NseCash, vec![share(3, "ACME", Some("EQ"), Some(dec!(5)))]),
                (Segment::BseCash, vec![share(4, "ACME", None, Some(dec!(5))), share(5, "ONLYBSE", None, None)]),
                (Segment::Mcx, vec![future(6, "GOLD", DAY)]),
            ]
        };
        assert_eq!(found(day(), "C1,INDEX 50,,DEC 29 2026,,,1,100,,"), Ok(1));
        assert_eq!(found(day(), "C1,INDEX,,DEC 29 2026,250,CE,1,100,,"), Ok(2));
        assert_eq!(found(day(), "C1,ACME,EQ,,,,1,5,,"), Ok(3), "NSE stands first in the settings");
        assert_eq!(found(day(), "C1,ONLYBSE,B,,,,1,5,,"), Ok(5), "BSE has no series");
        assert_eq!(found(day(), "C1,GOLD,,29-Dec-26,,,1,100,,"), Ok(6));
        assert_eq!(found(day(), "C1,NOBODY,,29-Dec-26,,,1,100,,"), Err("no contract has this name".into()));
        assert_eq!(found(day(), "C1,INDEX,,DEC 29 2026,300,CE,1,100,,"), Err("no contract has this name".into()));
    }

    #[test]
    fn o2_a_share_in_a_series_without_a_price_is_the_one_in_the_only_series_that_has_one() {
        let day = |others: Vec<Contract>| {
            let all = [vec![share(1, "ACME", Some("EQ"), None)], others].concat();
            vec![(Segment::NseCash, all)]
        };
        let (be, bz) = (share(2, "ACME", Some("BE"), Some(dec!(5))), share(3, "ACME", Some("BZ"), Some(dec!(5))));
        let opened = open(day(vec![be.clone()]), vec![], &["C1,ACME,EQ,,,,1,5,,"]);
        assert_eq!(opened.lines[0].contract, 2);
        assert_eq!(opened.taken_as, ["ACME EQ: it does not trade, taken as ACME BE"]);
        assert_eq!(found(day(vec![be.clone()]), "C1,ACME,SM,,,,1,5,,"), Ok(2), "nor is a series listed that is gone");
        assert_eq!(found(day(vec![be, bz]), "C1,ACME,EQ,,,,1,5,,"), Ok(1), "two others have one");
        assert_eq!(found(day(vec![]), "C1,ACME,EQ,,,,1,5,,"), Ok(1));
    }

    #[test]
    fn o2_an_expiry_that_a_holiday_moved_is_the_listed_one_when_there_is_only_one() {
        let listed = |expiries: &[Date]| {
            vec![(Segment::NseFo, expiries.iter().zip(1..).map(|(e, id)| call(id, "INDEX", *e)).collect())]
        };
        let text = "C1,INDEX,,DEC 31 2026,250,CE,1,100,,";
        let opened = open(listed(&[date(2026, 12, 30)]), vec![], &[text]);
        assert_eq!(opened.lines[0].contract, 1);
        assert_eq!(opened.taken_as, ["INDEX 31 Dec 2026 250 call: not listed, taken as INDEX 30 Dec 2026 250 call"]);
        assert_eq!(found(listed(&[date(2027, 1, 5)]), text), Ok(1), "a weekend lies between them");
        assert!(found(listed(&[date(2027, 1, 6)]), text).is_err(), "four trading days are too many");
        let two = found(listed(&[date(2026, 12, 30), date(2027, 1, 1)]), text);
        assert_eq!(two, Err("its expiry is not listed, and 2 others are close to it".into()));
        let other_strike = "C1,INDEX,,DEC 30 2026,300,CE,1,100,,";
        let near = listed(&[date(2026, 12, 30), date(2026, 12, 31)]);
        assert_eq!(found(near, other_strike), Err("no contract has this name".into()), "this expiry is listed");
    }

    #[test]
    fn o3_several_lines_for_one_client_and_contract_are_added_up() {
        let day = vec![(Segment::Mcx, vec![future(1, "GOLD", DAY)])];
        let bought = "C1,GOLD,,29-Dec-26,,,10,1000,,";
        let opened = open(day, vec![], &[bought, "C1,GOLD,,29-Dec-26,,,,,4,420", "C2,GOLD,,29-Dec-26,,,1,100,,"]);
        let sums: Vec<_> = opened.lines.iter().map(|l| (l.client.as_str(), l.quantity, l.cost)).collect();
        assert_eq!(sums, [("C1", 6, dec!(580)), ("C2", 1, dec!(100))]);
    }

    #[test]
    fn o4_a_line_without_a_quantity_stays_with_its_amount() {
        let day = vec![(Segment::Mcx, vec![future(1, "GOLD", DAY)])];
        let opened = open(day, vec![], &["C1,GOLD,,29-Dec-26,,,5,500,5,650"]);
        assert_eq!((opened.lines[0].quantity, opened.lines[0].cost), (0, dec!(-150)));
    }

    #[test]
    fn o4_a_contract_that_has_expired_is_booked_at_its_final_price() {
        let ended = date(2026, 12, 24);
        let mut option = call(2, "INDEX", ended);
        let closing = option.closing.as_mut().unwrap();
        (closing.settlement, closing.underlying) = (Some(dec!(0)), Some(dec!(260)));
        let mut no_price = future(3, "OTHER", ended);
        no_price.closing = None;
        let expired = || vec![(Segment::NseFo, vec![future(1, "INDEX", ended), option.clone(), no_price.clone()])];
        let gain = |text: &str| {
            let opened = open(vec![], expired(), &[text]);
            assert!(opened.lines.is_empty(), "nobody holds it any more");
            opened.booked.first().map(|b| b.amount).ok_or_else(|| opened.left_out[0].reason.clone())
        };
        assert_eq!(gain("C1,INDEX,,DEC 24 2026,,,10,900,,"), Ok(dec!(100)), "10 × 100 less the 900 it cost");
        assert_eq!(
            open(vec![], expired(), &["C1,INDEX,,DEC 24 2026,,,10,900,,"]).booked[0].segment,
            Some(Segment::NseFo)
        );
        assert_eq!(gain("C1,INDEX,,DEC 24 2026,250,CE,,,10,40"), Ok(dec!(-60)), "sold for 40, and 10 × 10 to pay");
        assert_eq!(gain("C1,NOBODY,,DEC 24 2026,,,5,100,5,130"), Ok(dec!(30)), "closed before it ended");
        let reason = |what: &str| Err(format!("it expired on 24 Dec 2026, and {what}"));
        assert_eq!(gain("C1,OTHER,,DEC 24 2026,,,5,100,,"), reason("its final price is not known"));
        assert_eq!(gain("C1,NOBODY,,DEC 24 2026,,,5,100,,"), reason("no contract has this name"));
    }

    #[test]
    fn e7_a_line_that_finds_no_contract_is_listed_and_the_others_count() {
        let day = vec![(Segment::Mcx, vec![future(1, "GOLD", DAY)])];
        let opened = open(day, vec![], &["C1,NOBODY,,29-Dec-26,,,1,100,,", "C1,GOLD,,29-Dec-26,,,1,100,,"]);
        assert_eq!(opened.lines.len(), 1);
        let expected = LeftOut {
            line: 1,
            client: "C1".into(),
            contract: "NOBODY 29 Dec 2026 future".into(),
            reason: "no contract has this name".into(),
        };
        assert_eq!(opened.left_out, [expected]);
    }
}
