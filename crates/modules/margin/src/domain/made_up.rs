//! A made-up day for tests: shares and an oil at 1000 rupees, futures that lose 100 rupees a unit.

use std::collections::HashMap;

use jiff::civil::{Date, date};
use kernel::Segment;
use reference::{
    Calendar, Closure, Contract, DayState, Holiday, Identity, SegmentDay, Side, Snapshot, Terms, Underlying,
    UnderlyingKind,
};
use rust_decimal::{Decimal, dec};

use crate::domain::basis::{Basis, FileInUse};
use crate::domain::commodity::{BySide, CommodityRate};
use crate::domain::cross::{BasketLine, PairLine};
use crate::domain::margin::Prices;
use crate::domain::rates::{CashRate, CashRates, Rates, share_rates};
use crate::domain::risk_file::{Commodity, ContractRisk, RiskFile, SCENARIOS};

pub const MONDAY: Date = date(2027, 1, 4);
pub const JAN: Date = date(2027, 1, 28);
pub const FEB: Date = date(2027, 2, 25);
pub const EXPIRY: Date = JAN;

const PRICE: Decimal = dec!(1000);

pub struct SharePrice(pub Decimal);

impl Prices for SharePrice {
    fn of_contract(&self, _: i64) -> Option<Decimal> {
        Some(self.0)
    }

    fn of_underlying(&self, _: i64) -> Option<Decimal> {
        Some(self.0)
    }
}

pub struct NoPrices;

impl Prices for NoPrices {
    fn of_contract(&self, _: i64) -> Option<Decimal> {
        None
    }

    fn of_underlying(&self, _: i64) -> Option<Decimal> {
        None
    }
}

/// Contracts are numbered in the order in which they are added.
pub struct Day {
    date: Date,
    holidays: Vec<Holiday>,
    contracts: Vec<(Segment, Contract)>,
    underlyings: Vec<Underlying>,
    files: HashMap<Segment, RiskFile>,
    cash: Vec<CashRate>,
    commodities: HashMap<(String, Date), CommodityRate>,
    pub baskets: Vec<BasketLine>,
    pub other_names: HashMap<(Segment, String), String>,
    /// By contract.
    pub asset_codes: HashMap<i64, String>,
    pub pairs: Vec<PairLine>,
    pub has_files: bool,
    pub file_is_after_close: bool,
}

impl Day {
    pub fn new(date: Date) -> Self {
        Self {
            date,
            holidays: Vec::new(),
            contracts: Vec::new(),
            underlyings: Vec::new(),
            files: HashMap::new(),
            cash: Vec::new(),
            commodities: HashMap::new(),
            baskets: Vec::new(),
            other_names: HashMap::new(),
            asset_codes: HashMap::new(),
            pairs: Vec::new(),
            has_files: true,
            file_is_after_close: false,
        }
    }

    pub fn holiday(&mut self, date: Date) {
        for segment in Segment::ALL {
            self.holidays.push(Holiday { segment, date, closure: Closure::Full, occasion: "made up".into() });
        }
    }

    /// `percent` is the cash margin rate. A share has it for every expiry of its options too.
    pub fn share(&mut self, symbol: &str, percent: Option<Decimal>) -> i64 {
        let series = Some("EQ".to_string());
        if let Some(percent) = percent {
            let isin = Some(isin(symbol));
            self.cash.push(CashRate { symbol: symbol.into(), series: series.clone(), isin, percent });
        }
        let identity = Identity::Cash { symbol: symbol.into(), series };
        self.add(Segment::NseCash, identity, UnderlyingKind::Share, Decimal::ONE)
    }

    pub fn future(&mut self, segment: Segment, symbol: &str, expiry: Date) -> i64 {
        self.future_on(UnderlyingKind::Share, segment, symbol, expiry)
    }

    pub fn index_future(&mut self, segment: Segment, symbol: &str, expiry: Date) -> i64 {
        self.future_on(UnderlyingKind::Index, segment, symbol, expiry)
    }

    fn future_on(&mut self, kind: UnderlyingKind, segment: Segment, symbol: &str, expiry: Date) -> i64 {
        let identity = Identity::Future { symbol: symbol.into(), expiry };
        self.risk(segment, &identity, None, PRICE, dec!(100), Decimal::ONE);
        self.add(segment, identity, kind, Decimal::ONE)
    }

    /// Worth what it is in the money by, and 10 rupees otherwise.
    pub fn option(&mut self, segment: Segment, symbol: &str, expiry: Date, side: Side, strike: Decimal) -> i64 {
        let identity = Identity::Option { symbol: symbol.into(), expiry, strike, side };
        let inside = if side == Side::Call { PRICE - strike } else { strike - PRICE };
        self.risk(segment, &identity, Some(side), inside.max(dec!(10)), dec!(10), Decimal::ONE);
        self.add(segment, identity, UnderlyingKind::Share, Decimal::ONE)
    }

    /// A future on `size` units, which the file counts as one. `loss` is what that one can lose.
    pub fn commodity(&mut self, symbol: &str, expiry: Date, size: Decimal, loss: Decimal) -> i64 {
        let identity = Identity::Future { symbol: symbol.into(), expiry };
        self.risk(Segment::Mcx, &identity, None, PRICE, loss, size);
        let rate = CommodityRate {
            extreme_loss: BySide { bought: dec!(1), sold: dec!(1) },
            additional: BySide { bought: dec!(2), sold: dec!(0) },
            special: BySide::default(),
            tender: dec!(3),
            delivery: dec!(20),
        };
        self.commodities.insert((symbol.into(), expiry), rate);
        self.add(Segment::Mcx, identity, UnderlyingKind::Commodity, size)
    }

    pub fn leave_out_of_the_file(&mut self, id: i64) {
        let (segment, contract) = self.contracts.iter().find(|(_, c)| c.id == id).expect("a contract of the day");
        self.files.get_mut(segment).expect("a file").contracts.remove(&contract.identity);
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut days: HashMap<Segment, Vec<Contract>> = HashMap::new();
        for (segment, contract) in &self.contracts {
            let mut contract = contract.clone();
            contract.terms.asset_code = self.asset_codes.get(&contract.id).cloned();
            days.entry(*segment).or_default().push(contract);
        }
        let day = |(segment, contracts)| (segment, SegmentDay::new(self.date, DayState::Ready, contracts));
        Snapshot {
            calendar: Calendar::new(self.holidays.clone()),
            days: days.into_iter().map(day).collect(),
            underlyings: (1..).zip(self.underlyings.iter().cloned()).collect(),
            other_names: self.other_names.clone(),
            ..Snapshot::default()
        }
    }

    pub fn basis(&self) -> Basis {
        let in_use = FileInUse {
            name: "made up".into(),
            hash: "made up".into(),
            is_old: false,
            is_after_close: self.file_is_after_close,
        };
        let files = self
            .files
            .iter()
            .filter(|_| self.has_files)
            .map(|(segment, file)| (*segment, (in_use.clone(), file.clone())));
        let rates =
            Rates {
                shares: share_rates(["ALPHA", "BETA"].into_iter().flat_map(|symbol| {
                    [(symbol.to_string(), false, dec!(3.5)), (symbol.to_string(), true, dec!(5.25))]
                })),
                commodities: self.commodities.clone(),
                cash: CashRates::new(self.cash.clone()),
                baskets: self.baskets.clone(),
                pairs: self.pairs.clone(),
                ..Rates::default()
            };
        Basis::new(&self.snapshot(), files.collect(), &rates)
    }

    fn add(&mut self, segment: Segment, identity: Identity, kind: UnderlyingKind, multiplier: Decimal) -> i64 {
        let symbol = identity.symbol().to_string();
        let known = self.underlyings.iter().position(|u| u.symbol == symbol);
        let place = known.unwrap_or_else(|| {
            let isin = (kind == UnderlyingKind::Share).then(|| isin(&symbol));
            self.underlyings.push(Underlying { kind, symbol, isin });
            self.underlyings.len() - 1
        });
        let id = self.contracts.len() as i64 + 1;
        let terms = Terms {
            token: id,
            name: None,
            lot_size: 1,
            multiplier,
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        };
        let contract = Contract { id, identity, terms, underlying_id: place as i64 + 1, closing: None };
        self.contracts.push((segment, contract));
        id
    }

    fn risk(
        &mut self,
        segment: Segment,
        identity: &Identity,
        option: Option<Side>,
        value: Decimal,
        loss: Decimal,
        factor: Decimal,
    ) {
        let file = self.files.entry(segment).or_default();
        let known = file.commodities.iter().position(|c| c.code == identity.symbol());
        let commodity = known.unwrap_or_else(|| {
            file.commodities.push(Commodity { code: identity.symbol().into(), ..Commodity::default() });
            file.commodities.len() - 1
        });
        let mut losses = [Decimal::ZERO; SCENARIOS];
        (losses[10], losses[12]) = (-loss, loss);
        let risk = ContractRisk {
            commodity,
            option,
            month: identity.expiry().expect("a derivative"),
            value,
            underlying_value: Some(PRICE),
            losses,
            delta: Decimal::ONE,
            factor,
        };
        file.contracts.insert(identity.clone(), risk);
    }
}

fn isin(symbol: &str) -> String {
    format!("INE{symbol}")
}
