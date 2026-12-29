//! Finds the contract of every line of the broker's file, and adds the lines up.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use jiff::civil::Date;
use kernel::Segment;
use reference::{Contract, ContractChanges, Finder, Identity, Now, Side, in_words};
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

impl Opened {
    /// How many clients open with something else in `other`.
    pub fn clients_that_differ(&self, other: &Self) -> usize {
        let (own, others) = (self.by_client(), other.by_client());
        let all: BTreeSet<&str> = own.keys().chain(others.keys()).copied().collect();
        all.into_iter().filter(|client| own.get(client) != others.get(client)).count()
    }

    fn by_client(&self) -> BTreeMap<&str, OfClient<'_>> {
        let mut out: BTreeMap<&str, OfClient<'_>> = BTreeMap::new();
        for line in &self.lines {
            out.entry(&line.client).or_default().lines.push(line);
        }
        for booked in &self.booked {
            out.entry(&booked.client).or_default().booked.push(booked);
        }
        for left_out in &self.left_out {
            out.entry(&left_out.client).or_default().left_out.push((&left_out.contract, &left_out.reason));
        }
        out
    }
}

/// What one client opens with.
#[derive(Default, PartialEq, Eq)]
struct OfClient<'o> {
    lines: Vec<&'o OpeningLine>,
    booked: Vec<&'o Booked>,
    left_out: Vec<(&'o str, &'o str)>,
}

/// Contracts that a company action changed, under the names that they had before.
pub struct Former {
    pub finder: Finder,
    pub changes: ContractChanges,
}

/// `expired` knows the contracts that ended before the day, with the closing prices of their last day.
pub struct Matching<'f> {
    day: Date,
    finder: &'f Finder,
    expired: &'f Finder,
    former: &'f Former,
    counts_in: Unit,
    /// Every symbol with the expiries it has, apart for futures, calls and puts.
    expiries: HashSet<(Segment, &'f str, Option<Side>, Date)>,
}

enum Found<'f> {
    Listed(&'f Contract),
    /// Not under the broker's name for it. The text says what was taken instead.
    Instead(&'f Contract, String),
    /// The contract that the line names, and what it is now.
    Former(&'f Contract, Now),
    Expired(Option<(Segment, &'f Contract)>),
}

impl<'f> Matching<'f> {
    pub fn new(day: Date, finder: &'f Finder, expired: &'f Finder, former: &'f Former, counts_in: Unit) -> Self {
        let days = finder.day().days.iter();
        let expiries = days.flat_map(|(segment, d)| {
            d.contracts()
                .iter()
                .filter_map(|c| Some((*segment, c.identity.symbol(), side(&c.identity), c.identity.expiry()?)))
        });
        Self { day, finder, expired, former, counts_in, expiries: expiries.collect() }
    }

    pub fn open(&self, lines: &[BrokerLine]) -> Opened {
        let mut held: BTreeMap<(&str, i64), (i64, Decimal)> = BTreeMap::new();
        let mut booked: BTreeMap<(&str, String), (Option<Segment>, Decimal)> = BTreeMap::new();
        let mut taken_as: BTreeMap<String, String> = BTreeMap::new();
        let mut out = Opened::default();
        let as_before = self.written_as_before(lines);
        for line in lines {
            let result = self.find(line, &as_before).and_then(|found| {
                let mut cost = line.cost;
                let (contract, quantity) = match found {
                    Found::Listed(contract) => (contract.id, self.counted(line, contract)?),
                    Found::Instead(contract, note) => {
                        taken_as.insert(line.contract.to_string(), note);
                        (contract.id, self.counted(line, contract)?)
                    }
                    Found::Former(contract, now) => {
                        let before = self.counted(line, contract)?;
                        let quantity = now.ratio.quantity(before);
                        taken_as.insert(line.contract.to_string(), self.changed(contract, now));
                        cost -= Decimal::from(before) * contract.terms.multiplier * now.lowered;
                        (now.contract, quantity)
                    }
                    Found::Expired(contract) => {
                        let gain = self.gain(line, contract)?;
                        let sum = booked.entry((&line.client, line.contract.to_string())).or_default();
                        *sum = (contract.map(|(segment, _)| segment), sum.1 + gain);
                        return Ok(());
                    }
                };
                let sum = held.entry((&line.client, contract)).or_default();
                sum.0 = sum.0.checked_add(quantity).ok_or("the quantity is too large")?;
                sum.1 += cost;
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

    fn counted(&self, line: &BrokerLine, contract: &Contract) -> Result<i64, String> {
        self.counts_in.to_exchange(line.quantity, &contract.terms)
    }

    /// The contract that had this name before a company action, and what it is now.
    fn former(&self, line: &BrokerLine) -> Option<(Segment, &'f Contract, Now)> {
        line.contract.expiry().filter(|e| *e >= self.day)?;
        line.segments.iter().find_map(|segment| {
            let contract = self.former.finder.by_identity(*segment, &line.contract)?;
            Some((*segment, contract, self.former.changes.of_former(contract.id)?))
        })
    }

    /// The shares, by segment and underlying, on which the broker still writes futures and options as they were before a
    /// company action. One name can stand for two options, the old one and the new one, so a single line does not say it.
    /// But one that nobody lists any more does, and so does a quantity that fits the old lot only.
    fn written_as_before(&self, lines: &[BrokerLine]) -> HashSet<(Segment, i64)> {
        let of_line = |line: &BrokerLine| {
            let (segment, before, now) = self.former(line)?;
            let is_before = match self.finder.by_identity(segment, &line.contract) {
                None => true,
                Some(today) => {
                    let fits = |c: &Contract| self.counted(line, c).is_ok_and(|q| q % c.terms.lot_size == 0);
                    !now.ratio.is_one() && fits(before) && !fits(today)
                }
            };
            is_before.then_some((segment, before.underlying_id))
        };
        lines.iter().filter_map(of_line).collect()
    }

    /// What is said about a line that names a contract of before.
    fn changed(&self, contract: &Contract, now: Now) -> String {
        let days = self.finder.day().days.values();
        let today = days.flat_map(|d| d.contracts()).find(|c| c.id == now.contract);
        let mut out = "changed by a company action".to_string();
        if let Some(today) = today.filter(|c| c.identity != contract.identity) {
            out += &format!(", taken as {}", today.identity);
        }
        if !now.ratio.is_one() {
            let (before, after) = (contract.terms.lot_size, now.ratio.quantity(contract.terms.lot_size));
            out += &format!(", {after} for {before}");
        }
        if !now.lowered.is_zero() {
            out += &format!(", {} taken off its price", now.lowered.normalize());
        }
        out
    }

    fn find(&self, line: &BrokerLine, as_before: &HashSet<(Segment, i64)>) -> Result<Found<'f>, String> {
        let exact = |finder: &'f Finder| {
            line.segments.iter().find_map(|s| Some((*s, finder.by_identity(*s, &named_in(*s, &line.contract))?)))
        };
        if line.contract.expiry().is_some_and(|e| e < self.day) {
            return Ok(Found::Expired(exact(self.expired)));
        }
        if let Some((segment, contract, now)) = self.former(line)
            && as_before.contains(&(segment, contract.underlying_id))
        {
            return Ok(Found::Former(contract, now));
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

/// From the closing prices of the contract's last day. What an option was worth is counted from the price of its
/// underlying, and without that price it is its close.
fn final_price(contract: &Contract) -> Option<Decimal> {
    let closing = contract.closing.as_ref()?;
    let settlement = closing.settlement.filter(|p| *p > Decimal::ZERO);
    match &contract.identity {
        Identity::Option { strike, side, .. } => {
            let Some(underlying) = closing.underlying.filter(|p| *p > Decimal::ZERO) else { return closing.close };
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
    use reference::{Change, ClosingPrices, DayState, SegmentDay, Snapshot, Terms};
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

    fn finder_of(contracts: Vec<(Segment, Vec<Contract>)>) -> Finder {
        let days = contracts.into_iter().map(|(s, c)| (s, SegmentDay::new(DAY, DayState::Ready, c))).collect();
        let other_names = [((Segment::NseFo, "INDEX 50".into()), "INDEX".into())].into();
        Finder::new(Arc::new(Snapshot { days, other_names, ..Snapshot::default() }))
    }

    fn open(contracts: Vec<(Segment, Vec<Contract>)>, expired: Vec<(Segment, Vec<Contract>)>, text: &[&str]) -> Opened {
        open_after(contracts, expired, vec![], &[], text)
    }

    /// `former` are contracts of NSE as they were before `changes`, which hold from the day on.
    fn open_after(
        contracts: Vec<(Segment, Vec<Contract>)>,
        expired: Vec<(Segment, Vec<Contract>)>,
        former: Vec<Contract>,
        changes: &[Change],
        text: &[&str],
    ) -> Opened {
        let (finder, expired) = (finder_of(contracts), finder_of(expired));
        let changes = changes.iter().map(|c| (DAY, c.clone())).collect();
        let former = Former { finder: finder_of(vec![(Segment::NseFo, former)]), changes };
        let lines: Vec<BrokerLine> =
            text.iter().zip(1..).map(|(t, number)| BrokerLine { number, ..line(t).unwrap() }).collect();
        Matching::new(DAY, &finder, &expired, &former, Unit::PriceUnits).open(&lines)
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

    const LATER: Date = date(2027, 1, 28);

    /// A call on ACME with this strike and lot.
    fn of_acme(id: i64, strike: Decimal, lot_size: i64) -> Contract {
        let identity = Identity::Option { symbol: "ACME".into(), expiry: LATER, strike, side: Side::Call };
        let mut out = contract(id, identity, None);
        out.terms.lot_size = lot_size;
        out
    }

    fn future_of_acme(lot_size: i64) -> Contract {
        let mut out = future(1, "ACME", LATER);
        out.terms.lot_size = lot_size;
        out
    }

    /// A split of one share into two made the calls at 400 and 200, with lots of 50, those at 200 and 100.
    fn after_a_split(text: &[&str]) -> Opened {
        let today = vec![future_of_acme(100), of_acme(2, dec!(200), 100), of_acme(4, dec!(100), 100)];
        let before = vec![future_of_acme(50), of_acme(3, dec!(400), 50), of_acme(2, dec!(200), 50)];
        let one = |contract, became| Change { contract, became, lot_before: 50, lot_after: 100, lowered: dec!(0) };
        open_after(vec![(Segment::NseFo, today)], vec![], before, &[one(1, 1), one(3, 2), one(2, 4)], text)
    }

    fn held(opened: &Opened) -> Vec<(i64, i64, Decimal)> {
        opened.lines.iter().map(|l| (l.contract, l.quantity, l.cost)).collect()
    }

    #[test]
    fn r23_a_strike_that_nobody_lists_any_more_leads_to_the_new_contract() {
        let opened = after_a_split(&["C1,ACME,,JAN 28 2027,400,CE,50,500,,"]);
        assert_eq!(held(&opened), [(2, 100, dec!(500))]);
        let note =
            "ACME 28 Jan 2027 400 call: changed by a company action, taken as ACME 28 Jan 2027 200 call, 100 for 50";
        assert_eq!(opened.taken_as, [note]);
    }

    #[test]
    fn r23_one_old_strike_says_that_the_broker_writes_all_lines_of_the_share_as_before() {
        let opened = after_a_split(&[
            "C1,ACME,,JAN 28 2027,400,CE,50,500,,",
            "C2,ACME,,JAN 28 2027,200,CE,100,900,,",
            "C2,ACME,,JAN 28 2027,,,100,30000,,",
        ]);
        assert_eq!(held(&opened), [(2, 100, dec!(500)), (1, 200, dec!(30000)), (4, 200, dec!(900))]);
    }

    #[test]
    fn r23_a_quantity_that_fits_the_old_lot_only_says_it_too() {
        assert_eq!(held(&after_a_split(&["C1,ACME,,JAN 28 2027,200,CE,150,500,,"])), [(4, 300, dec!(500))]);
        let of_today = after_a_split(&["C1,ACME,,JAN 28 2027,200,CE,100,500,,", "C1,ACME,,JAN 28 2027,,,100,900,,"]);
        assert_eq!(held(&of_today), [(1, 100, dec!(900)), (2, 100, dec!(500))], "nothing says that it is old");
        assert_eq!(of_today.taken_as, [""; 0]);
    }

    #[test]
    fn r23_a_dividend_that_was_taken_off_the_strikes_is_taken_off_the_cost_of_the_future() {
        let today = vec![future_of_acme(50), of_acme(2, dec!(190), 50)];
        let before = vec![future_of_acme(50), of_acme(3, dec!(200), 50)];
        let one = |contract, became, lowered| Change { contract, became, lot_before: 1, lot_after: 1, lowered };
        let changes = [one(1, 1, dec!(10)), one(3, 2, dec!(0))];
        let text = ["C1,ACME,,JAN 28 2027,200,CE,50,500,,", "C1,ACME,,JAN 28 2027,,,50,10000,,"];
        let opened = open_after(vec![(Segment::NseFo, today)], vec![], before, &changes, &text);
        assert_eq!(held(&opened), [(1, 50, dec!(9500)), (2, 50, dec!(500))]);
        assert_eq!(opened.taken_as[1], "ACME 28 Jan 2027 future: changed by a company action, 10 taken off its price");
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
