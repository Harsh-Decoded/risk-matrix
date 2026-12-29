//! What the desk is afraid of: how far prices and volatilities move at once.

use std::collections::BTreeMap;

use market_data::Shock;
use reference::files::table::decimal;
use reference::{Fault, fault};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, dec};

use crate::domain::limit_line::Fields;

/// Each one is a column on the pages.
pub const SCENARIOS_AT_MOST: usize = 16;
const OWN_MOVES_AT_MOST: usize = 50;
const LONGEST_NAME: usize = 40;
/// Nothing falls by 100 %: a price of nothing cannot be calculated with.
const LEAST: Decimal = dec!(-99);
const MOST: Decimal = dec!(500);
const PLACES: u32 = 2;

/// In %.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Move {
    pub price: Decimal,
    /// Of the volatility itself: 20 makes 15 % of it 18 %.
    pub volatility: Decimal,
}

impl Move {
    fn shock(self) -> Shock {
        let part = |percent: Decimal| percent.to_f64().unwrap_or(f64::NAN) / 100.0;
        Shock { price: part(self.price), volatility: part(self.volatility) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scenario {
    /// Tells the scenarios apart, whatever its letters are, small or large.
    pub name: String,
    /// Of every underlying that has none of its own.
    pub usual: Move,
    /// By symbol.
    pub own: BTreeMap<String, Move>,
    /// Whether the worst case looks at it.
    pub counts: bool,
}

impl Scenario {
    pub const FIELDS: [&str; 5] = ["name", "price", "volatility", "own", "counts"];

    pub fn read<'a>(field: impl Fn(&str) -> Option<&'a str>) -> Result<Self, Fault> {
        let fields = Fields(field);
        let name = fields.text("name").unwrap_or_default();
        if name.is_empty() {
            return fault("name", "the scenario needs one");
        }
        if name.chars().count() > LONGEST_NAME {
            return fault("name", format!("it is longer than {LONGEST_NAME} letters"));
        }
        let usual = |name: &'static str| match fields.text(name) {
            None => Ok(Decimal::ZERO),
            Some(text) => percent(text).or_else(|why| fault(name, why)),
        };
        let counts = match fields.text("counts") {
            None | Some("no") => false,
            Some("yes") => true,
            Some(_) => return fault("counts", "it is not yes or no"),
        };
        let own = fields.text("own").unwrap_or_default();
        Ok(Self {
            name: name.to_string(),
            usual: Move { price: usual("price")?, volatility: usual("volatility")? },
            own: own_moves(own).or_else(|why| fault("own", why))?,
            counts,
        })
    }

    /// How it stands in the field `own`: `BANKNIFTY -8 0; NIFTY -5 10`.
    pub fn own_as_text(&self) -> String {
        let one =
            |(symbol, m): (&String, &Move)| format!("{symbol} {} {}", m.price.normalize(), m.volatility.normalize());
        self.own.iter().map(one).collect::<Vec<_>>().join("; ")
    }

    pub fn shocks(&self) -> Shocks {
        let own = self.own.iter().map(|(symbol, own)| (symbol.clone(), own.shock())).collect();
        Shocks { usual: self.usual.shock(), own }
    }
}

/// The same, to calculate with.
#[derive(Debug, Clone, PartialEq)]
pub struct Shocks {
    pub usual: Shock,
    /// By symbol.
    pub own: BTreeMap<String, Shock>,
}

impl Shocks {
    pub fn of(&self, underlying: &str) -> Shock {
        self.own.get(underlying).copied().unwrap_or(self.usual)
    }
}

fn percent(text: &str) -> Result<Decimal, String> {
    match decimal(text) {
        None => Err("it is not a number".into()),
        Some(number) if number < LEAST || number > MOST => Err(format!("it is not between {LEAST} and {MOST} %")),
        Some(number) if number.normalize().scale() > PLACES => Err(format!("it has more than {PLACES} decimal places")),
        Some(number) => Ok(number.normalize()),
    }
}

fn own_moves(text: &str) -> Result<BTreeMap<String, Move>, String> {
    let mut out = BTreeMap::new();
    for one in text.split(';').map(str::trim).filter(|one| !one.is_empty()) {
        let [symbol, price, volatility] = one.split_whitespace().collect::<Vec<_>>()[..] else {
            return Err(format!("{one} is not a symbol with the move of its price and of its volatility"));
        };
        let symbol = symbol.to_uppercase();
        let read = |text| percent(text).map_err(|why| format!("{symbol}: {why}"));
        let own = Move { price: read(price)?, volatility: read(volatility)? };
        if out.insert(symbol.clone(), own).is_some() {
            return Err(format!("{symbol} stands there twice"));
        }
    }
    if out.len() > OWN_MOVES_AT_MOST {
        return Err(format!("there are more than {OWN_MOVES_AT_MOST}"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(fields: &[(&str, &'static str)]) -> Result<Scenario, Fault> {
        Scenario::read(|name| fields.iter().find(|(field, _)| *field == name).map(|(_, text)| *text))
    }

    #[test]
    fn an_underlying_moves_as_the_scenario_says_for_it_or_else_as_all_others() {
        let own = "nifty -5 10;  BANKNIFTY -8.50 0";
        let crash = read(&[("name", " Crash "), ("price", "-10"), ("own", own), ("counts", "yes")]).unwrap();
        assert_eq!((crash.name.as_str(), crash.counts), ("Crash", true));
        assert_eq!(crash.own_as_text(), "BANKNIFTY -8.5 0; NIFTY -5 10");
        assert_eq!(crash.shocks().of("NIFTY"), Shock { price: -0.05, volatility: 0.1 });
        assert_eq!(crash.shocks().of("GOLD"), Shock { price: -0.1, volatility: 0.0 });
    }

    #[test]
    fn a_scenario_that_cannot_be_used_names_its_field() {
        let field = |more: &[(&str, &'static str)]| {
            let usual = [("name", "Crash"), ("price", "-10")];
            read(&[more, &usual].concat()).unwrap_err().field
        };
        assert_eq!(field(&[("name", " ")]), "name");
        assert_eq!(field(&[("price", "-100")]), "price");
        assert_eq!(field(&[("price", "ten")]), "price");
        assert_eq!(field(&[("volatility", "0.125")]), "volatility");
        assert_eq!(field(&[("own", "NIFTY -5")]), "own");
        assert_eq!(field(&[("own", "NIFTY -5 0; nifty -6 0")]), "own");
        assert_eq!(field(&[("counts", "maybe")]), "counts");
    }
}
