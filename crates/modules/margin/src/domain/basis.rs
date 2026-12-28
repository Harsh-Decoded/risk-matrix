//! All that the margins of one day follow from, linked to our contracts once, so that a calculation only looks up
//! numbers.

use std::collections::HashMap;
use std::sync::Arc;

use jiff::civil::Date;
use kernel::Segment;
use reference::{Contract, Identity, Side, Snapshot, UnderlyingKind};
use rust_decimal::Decimal;

use crate::domain::commodity::CommodityRate;
use crate::domain::cross::CrossRules;
use crate::domain::delivery;
use crate::domain::exposure::{ExposureRate, Listed};
use crate::domain::rates::Rates;
use crate::domain::risk_file::{Commodity, ContractRisk, RiskFile};

/// The SPAN file that a segment is calculated with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInUse {
    pub name: Arc<str>,
    /// Tells its content apart from another one, because a corrected file can have the name of the one before.
    pub hash: Arc<str>,
    /// It is from the trading day before, because the day has none yet.
    pub is_old: bool,
    /// It was made after the close. Such a file leaves out what expired on its day.
    pub is_after_close: bool,
}

/// A rate on top of SPAN.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rate {
    Exposure(ExposureRate),
    Commodity(CommodityRate),
}

#[derive(Debug)]
pub struct Derivative {
    pub kind: UnderlyingKind,
    pub expiry: Date,
    /// Call or put, and the strike. `None` for a future.
    pub option: Option<(Side, Decimal)>,
    /// `None` when the exchange's file does not have the contract, or there is no file.
    pub risk: Option<ContractRisk>,
    pub rate: Option<Rate>,
    /// The exchange's own percent for selling this option.
    pub listed: Option<Listed>,
}

#[derive(Debug)]
pub enum Kind {
    /// A share with its cash margin in percent.
    Share(Option<Decimal>),
    Derivative(Box<Derivative>),
}

/// A contract with all that its margin needs.
#[derive(Debug)]
pub struct Linked {
    pub segment: Segment,
    pub underlying: i64,
    pub multiplier: Decimal,
    pub kind: Kind,
}

/// One segment's day and SPAN rules.
#[derive(Debug, Default)]
pub struct SegmentBasis {
    /// The day of the contracts and the trading days after it, as many as the delivery margin of the next day looks
    /// ahead.
    days: Vec<Date>,
    pub file: Option<FileInUse>,
    pub commodities: Vec<Commodity>,
}

/// The day that a margin is calculated for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum On {
    Today,
    /// The next trading day of each segment. What expires today is gone by then.
    Tomorrow,
}

impl SegmentBasis {
    pub fn date(&self, on: On) -> Option<Date> {
        match on {
            On::Today => self.days.first().copied(),
            On::Tomorrow => self.days.get(1).copied(),
        }
    }

    /// Whether a contract is over for good: it expired on the day, and the file in use was made after that.
    pub fn has_ended(&self, expiry: Date) -> bool {
        let is_final = self.file.as_ref().is_some_and(|f| f.is_after_close && !f.is_old);
        is_final && self.date(On::Today) == Some(expiry)
    }

    /// Trading days from `day` to `expiry`, without `day` itself. `None` when the expiry is further away than the
    /// delivery margin looks.
    pub fn trading_days_left(&self, day: Date, expiry: Date) -> Option<usize> {
        let is_near = self.days.last().is_some_and(|last| expiry <= *last);
        is_near.then(|| self.days.iter().filter(|d| **d > day && **d <= expiry).count())
    }
}

#[derive(Debug, Default)]
pub struct Basis {
    pub segments: HashMap<Segment, SegmentBasis>,
    contracts: HashMap<i64, Linked>,
    /// The cash margin of the shares that futures and options depend on, in percent.
    share_rates: HashMap<i64, Decimal>,
    pub cross: CrossRules,
}

impl Basis {
    /// `files` are the SPAN files to use, by segment.
    pub fn new(snapshot: &Snapshot, mut files: HashMap<Segment, (FileInUse, RiskFile)>, rates: &Rates) -> Self {
        let isin = |underlying: i64| snapshot.underlyings.get(&underlying).and_then(|u| u.isin.as_deref());
        let mut out = Self { cross: cross_rules(snapshot, rates), ..Self::default() };
        // NSE's list names shares by symbol, and BSE's futures and options on the same share take the same rate
        let mut exposure_of_shares: HashMap<i64, ExposureRate> = HashMap::new();
        for contract in snapshot.days.get(&Segment::NseFo).into_iter().flat_map(|d| d.contracts()) {
            if let Some(rate) = rates.shares.get(contract.identity.symbol()) {
                exposure_of_shares.insert(contract.underlying_id, *rate);
            }
        }
        for (segment, day) in &snapshot.days {
            let (file, mut risks) = match files.remove(segment) {
                Some((file, risks)) => (Some(file), risks),
                None => (None, RiskFile::default()),
            };
            for contract in day.contracts() {
                let underlying = contract.underlying_id;
                let kind = match contract.identity.expiry() {
                    None => Kind::Share(rates.cash.of(&contract.identity, isin(underlying))),
                    Some(expiry) => {
                        let kind = snapshot.underlyings.get(&underlying).map(|u| u.kind);
                        let Some(kind) = kind else { continue };
                        let risk = risks.contracts.remove(&contract.identity);
                        let rate = rate(*segment, contract, kind, risk.as_ref(), rates, &exposure_of_shares);
                        if kind == UnderlyingKind::Share
                            && let Some(percent) = isin(underlying).and_then(|isin| rates.cash.of_share(isin))
                        {
                            out.share_rates.insert(underlying, percent);
                        }
                        let option = match contract.identity {
                            Identity::Option { side, strike, .. } => Some((side, strike)),
                            _ => None,
                        };
                        let listed = match segment {
                            Segment::NseFo => rates.options.get(&contract.identity).copied(),
                            _ => None,
                        };
                        Kind::Derivative(Box::new(Derivative { kind, expiry, option, risk, rate, listed }))
                    }
                };
                let multiplier = contract.terms.multiplier;
                out.contracts.insert(contract.id, Linked { segment: *segment, underlying, multiplier, kind });
            }
            let days = trading_days(snapshot, *segment, day.date);
            out.segments.insert(*segment, SegmentBasis { days, file, commodities: risks.commodities });
        }
        out
    }

    pub fn contract(&self, id: i64) -> Option<&Linked> {
        self.contracts.get(&id)
    }

    pub fn share_rate(&self, underlying: i64) -> Option<Decimal> {
        self.share_rates.get(&underlying).copied()
    }
}

fn rate(
    segment: Segment,
    contract: &Contract,
    kind: UnderlyingKind,
    risk: Option<&ContractRisk>,
    rates: &Rates,
    shares: &HashMap<i64, ExposureRate>,
) -> Option<Rate> {
    let symbol = contract.identity.symbol();
    if segment == Segment::Mcx {
        // MCX lists only futures. An option takes the rates of the future it turns into.
        let key = (symbol.to_string(), risk.map(|r| r.month).or(contract.identity.expiry())?);
        return rates.commodities.get(&key).copied().map(Rate::Commodity);
    }
    let exposure = match kind {
        UnderlyingKind::Index => Some(ExposureRate::INDEX),
        UnderlyingKind::Share => shares.get(&contract.underlying_id).copied(),
        UnderlyingKind::Currency => rates.currencies.get(symbol).copied(),
        UnderlyingKind::Commodity => None,
    };
    exposure.map(Rate::Exposure)
}

fn cross_rules(snapshot: &Snapshot, rates: &Rates) -> CrossRules {
    if rates.baskets.is_empty() {
        return CrossRules::default();
    }
    let mut symbols: HashMap<(Segment, UnderlyingKind, &str), i64> = HashMap::new();
    let mut asset_codes: HashMap<(UnderlyingKind, String), i64> = HashMap::new();
    for segment in [Segment::NseFo, Segment::BseFo, Segment::NseCash, Segment::BseCash] {
        for contract in snapshot.days.get(&segment).into_iter().flat_map(|d| d.contracts()) {
            let underlying = contract.underlying_id;
            let Some(kind) = snapshot.underlyings.get(&underlying).map(|u| u.kind) else { continue };
            symbols.entry((segment, kind, contract.identity.symbol())).or_insert(underlying);
            if let Some(code) = &contract.terms.asset_code {
                asset_codes.entry((kind, code.to_uppercase())).or_insert(underlying);
            }
        }
    }
    let find = |kind: UnderlyingKind, name: &str| {
        let by_desk = |segment: Segment| {
            let symbol = snapshot.other_names.get(&(segment, name.to_string()))?;
            symbols.get(&(segment, kind, symbol.as_str())).copied()
        };
        let by_desk = Segment::ALL.into_iter().find_map(by_desk);
        by_desk.or_else(|| asset_codes.get(&(kind, name.to_string())).copied()).or_else(|| {
            // only of what has futures: a code of the list can be the symbol of another share
            [Segment::NseFo, Segment::BseFo].into_iter().find_map(|s| symbols.get(&(s, kind, name)).copied())
        })
    };
    let index = |name: &str| find(UnderlyingKind::Index, name);
    let share = |name: &str| find(UnderlyingKind::Share, name);
    CrossRules::new(&rates.baskets, &rates.pairs, index, share)
}

fn trading_days(snapshot: &Snapshot, segment: Segment, first: Date) -> Vec<Date> {
    let trades = |day: &Date| *day == first || snapshot.calendar.closed(segment, *day).is_none();
    first.series(jiff::Span::new().days(1)).filter(trades).take(delivery::LOOKS_AHEAD + 2).collect()
}
