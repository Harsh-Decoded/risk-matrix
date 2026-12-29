//! What an alert about a banned stock says.

use jiff::civil::Date;
use reference::in_words;
use rust_decimal::Decimal;

use crate::domain::ban::{Judgement, penalty};
use crate::domain::words::{rupees, whole};

/// Who says that a stock is banned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannedBy {
    Exchange,
    Desk,
}

/// What a violation comes to, in rupees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cost {
    /// Of the futures that are too much.
    pub value: Decimal,
    /// What the clearing corporation is likely to charge. Nothing for a stock that only the desk bans.
    pub penalty: Option<Decimal>,
}

impl Cost {
    /// `None` while nobody knows a price of the stock.
    pub fn of(by: BannedBy, result: &Judgement, price: Option<Decimal>) -> Option<Self> {
        let value = result.over.checked_mul(price?)?;
        Some(Self { value, penalty: (by == BannedBy::Exchange).then(|| penalty(value)) })
    }
}

/// `1,500 bought`
fn side(position: Decimal) -> String {
    let side = if position < Decimal::ZERO { "sold" } else { "bought" };
    format!("{} {side}", shares(position))
}

fn shares(position: Decimal) -> String {
    whole(position.abs().round())
}

fn title(symbol: &str, by: BannedBy) -> String {
    match by {
        BannedBy::Exchange => format!("{symbol} is in the ban period"),
        BannedBy::Desk => format!("{symbol} is banned by the desk"),
    }
}

/// Of somebody who keeps to the base.
pub fn holding(symbol: &str, by: BannedBy, result: &Judgement) -> String {
    let base = shares(result.base);
    format!("{}: {} in futures, up to {base} allowed{}", title(symbol, by), side(result.now), doubt(result))
}

/// `on` is the day it happened, or `None` for now.
pub fn violation(symbol: &str, by: BannedBy, result: &Judgement, price: Option<Decimal>, on: Option<Date>) -> String {
    let what = if result.changed_side() {
        format!("{} in futures after {}, so all of it counts", side(result.now), side(result.base))
    } else {
        let (over, base) = (shares(result.over), shares(result.base));
        format!("{} in futures, {over} more than the {base} allowed", side(result.now))
    };
    let when = on.map(|day| format!(", at the end of {}", in_words(day))).unwrap_or_default();
    let cost = Cost::of(by, result, price).map(|Cost { value, penalty }| match penalty {
        Some(penalty) => format!("; worth {}, likely penalty {}", rupees(value), rupees(penalty)),
        None => format!("; worth {}", rupees(value)),
    });
    format!("{}: {what}{when}{}{}", title(symbol, by), cost.unwrap_or_default(), doubt(result))
}

fn doubt(result: &Judgement) -> &'static str {
    match (result.estimated, result.unknown) {
        (0, 0) => "",
        (_, 0) => "; an estimate, because the exchange has no delta for some of the options",
        _ => "; without some options, because nobody knows their delta",
    }
}
