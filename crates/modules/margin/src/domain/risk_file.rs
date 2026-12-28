//! What an exchange's SPAN file says: what every contract loses in each scenario, and how positions offset each other.

use std::collections::HashMap;

use jiff::civil::Date;
use reference::{Identity, Side};
use rust_decimal::Decimal;

/// SPAN tests a position against this many combinations of a price move and a volatility move.
pub const SCENARIOS: usize = 16;

/// One contract, for one unit of the file and in rupees.
#[derive(Debug, Clone, PartialEq)]
pub struct ContractRisk {
    /// Place of its commodity in the file.
    pub commodity: usize,
    /// `None` for a future.
    pub option: Option<Side>,
    /// The expiry that its delta counts in. For an option on a future it is the future's, otherwise its own.
    pub month: Date,
    /// The exchange's closing price.
    pub value: Decimal,
    /// The closing price of what it depends on.
    pub underlying_value: Option<Decimal>,
    /// What a bought unit loses in each scenario. A gain is negative.
    pub losses: [Decimal; SCENARIOS],
    /// How many units of the underlying a bought unit acts like, over all scenarios.
    pub delta: Decimal,
    /// What a unit gains when the price rises by 1. It tells how the file's units relate to our quantities.
    pub factor: Decimal,
}

/// Which side of the market a leg takes. Two legs with different letters offset when one is bought and one is sold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegSide {
    A,
    B,
}

/// One leg of a spread between expiries.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpreadLeg {
    /// First and last expiry that the leg covers.
    pub from: Date,
    pub to: Date,
    pub side: LegSide,
    /// Units of delta that one spread takes.
    pub ratio: Decimal,
}

/// Positions in two expiries offset each other in the scenarios. The charge pays for the risk that they move apart.
#[derive(Debug, Clone, PartialEq)]
pub struct MonthSpread {
    pub legs: [SpreadLeg; 2],
    /// Rupees for one spread.
    pub charge: Decimal,
}

/// All contracts that are margined together: usually one underlying.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Commodity {
    pub code: String,
    /// In the order in which the exchange forms them.
    pub spreads: Vec<MonthSpread>,
    /// The least that one sold option unit needs.
    pub short_option_minimum: Decimal,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CommodityLeg {
    pub commodity: usize,
    pub side: LegSide,
    pub ratio: Decimal,
}

/// Positions in two commodities that move together, and the share of their price risk that is given back.
#[derive(Debug, Clone, PartialEq)]
pub struct CommoditySpread {
    pub legs: Vec<CommodityLeg>,
    pub credit: Decimal,
}

/// A whole SPAN file.
#[derive(Debug, Default)]
pub struct RiskFile {
    /// The trading day it was made on.
    pub date: Option<Date>,
    pub commodities: Vec<Commodity>,
    /// In the order in which the exchange forms them.
    pub commodity_spreads: Vec<CommoditySpread>,
    pub contracts: HashMap<Identity, ContractRisk>,
}
