//! A line of limits as the desk enters it: for one client, one broker account or everyone.

use kernel::Segment;
use reference::files::table::decimal;
use rust_decimal::{Decimal, dec};

use crate::domain::limit::{Limit, Limited, Scope, USUAL_WARNING};

/// More rupees than any client has, and what the database can hold.
pub const LARGEST: Decimal = dec!(1_000_000_000_000_000);
const PLACES: u32 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitLine {
    pub scope: Scope,
    /// `None` for all segments together.
    pub segment: Option<Segment>,
    /// In the order of `Limited::ALL`.
    pub amounts: Vec<(Limited, Decimal)>,
    /// The share of each limit in % from which there is a warning. Zero for none.
    pub warn_percent: Decimal,
}

/// Why a line cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub field: &'static str,
    /// For the desk. It does not name the field.
    pub reason: String,
}

pub fn fault<T>(field: &'static str, reason: impl Into<String>) -> Result<T, Fault> {
    Err(Fault { field, reason: reason.into() })
}

/// What the desk wrote into the fields of a line. Nothing and only spaces are the same.
pub struct Fields<F>(pub F);

impl<'a, F: Fn(&str) -> Option<&'a str>> Fields<F> {
    pub fn text(&self, name: &str) -> Option<&'a str> {
        (self.0)(name).map(str::trim).filter(|t| !t.is_empty())
    }

    pub fn scope(&self) -> Result<Scope, Fault> {
        Ok(match (self.text("client"), self.text("broker_account")) {
            (Some(_), Some(_)) => return fault("broker_account", "a line is for a client or for a broker account"),
            (Some(code), None) => Scope::Client(code.to_uppercase()),
            (None, Some(code)) => Scope::BrokerAccount(code.to_uppercase()),
            (None, None) => Scope::Everyone,
        })
    }

    pub fn number(&self, name: &'static str, most: Decimal) -> Result<Option<Decimal>, Fault> {
        match self.text(name).map(decimal) {
            None => Ok(None),
            Some(None) => fault(name, "it is not a number"),
            Some(Some(number)) if number < Decimal::ZERO => fault(name, "it is below zero"),
            Some(Some(number)) if number > most => fault(name, format!("it is more than {most}")),
            Some(Some(number)) if number.normalize().scale() > PLACES => {
                fault(name, format!("it has more than {PLACES} decimal places"))
            }
            Some(found) => Ok(found),
        }
    }
}

impl LimitLine {
    pub fn read<'a>(field: impl Fn(&str) -> Option<&'a str>) -> Result<Self, Fault> {
        let fields = Fields(field);
        let scope = fields.scope()?;
        let segment = match fields.text("segment").map(|s| s.to_uppercase().parse()) {
            Some(Err(_)) => return fault("segment", "it is not one of NSECM, NSEFO, NSECD, BSECM, BSEFO, MCX"),
            Some(Ok(segment)) => Some(segment),
            None => None,
        };
        let warn_percent = fields.number("warn_percent", Decimal::ONE_HUNDRED)?.unwrap_or(USUAL_WARNING);
        let mut amounts = Vec::new();
        for limited in Limited::ALL {
            let Some(amount) = fields.number(limited.field(), LARGEST)? else { continue };
            if segment.is_some() && !limited.is_for_segments() {
                return fault(limited.field(), "it cannot be limited for one segment");
            }
            amounts.push((limited, amount));
        }
        if amounts.is_empty() {
            return fault(Limited::ALL[0].field(), "the line sets no limit");
        }
        Ok(Self { scope, segment, amounts, warn_percent })
    }

    pub fn limits(&self) -> impl Iterator<Item = Limit> {
        self.amounts.iter().map(|(limited, amount)| Limit {
            scope: self.scope.clone(),
            segment: self.segment,
            limited: *limited,
            amount: *amount,
            warn_percent: self.warn_percent,
        })
    }

    /// Puts together what belongs to one line, sorted by whom it is for.
    pub fn of(limits: impl IntoIterator<Item = Limit>) -> Vec<Self> {
        let mut limits: Vec<Limit> = limits.into_iter().collect();
        let line = |l: &Limit| (l.scope.clone(), l.segment.map(Segment::code));
        limits.sort_by_cached_key(|l| (line(l), l.limited));
        let same_line = |a: &Limit, b: &Limit| line(a) == line(b);
        let to_line = |limits: &[Limit]| Self {
            scope: limits[0].scope.clone(),
            segment: limits[0].segment,
            amounts: limits.iter().map(|l| (l.limited, l.amount)).collect(),
            warn_percent: limits[0].warn_percent,
        };
        limits.chunk_by(same_line).map(to_line).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(fields: &[(&str, &'static str)]) -> Result<LimitLine, Fault> {
        LimitLine::read(|name| fields.iter().find(|(field, _)| *field == name).map(|(_, text)| *text))
    }

    #[test]
    fn a_line_that_cannot_be_used_names_its_field_and_the_reason() {
        let fields = |fields: &[(&str, &'static str)]| read(fields).unwrap_err().field;
        assert_eq!(fields(&[("client", "C1"), ("broker_account", "B1"), ("loss_percent", "5")]), "broker_account");
        assert_eq!(fields(&[("segment", "NSE"), ("loss_percent", "5")]), "segment");
        assert_eq!(fields(&[("segment", "MCX"), ("margin_used_percent", "80")]), "margin_used_percent");
        assert_eq!(fields(&[("loss_percent", "5"), ("warn_percent", "101")]), "warn_percent");
        assert_eq!(fields(&[("client", "C1"), ("loss_percent", " ")]), "margin_used_percent");
        for (text, reason) in [
            ("ten", "it is not a number"),
            ("-1", "it is below zero"),
            ("0.00001", "it has more than 4 decimal places"),
            ("1E16", "it is more than 1000000000000000"),
        ] {
            let expected = Fault { field: "gross_exposure", reason: reason.into() };
            assert_eq!(read(&[("gross_exposure", text)]), Err(expected));
        }
    }

    #[test]
    fn limits_are_put_together_again_as_the_lines_they_came_from() {
        let lines = [
            read(&[("client", "c1"), ("loss_percent", "5"), ("position", "100")]).unwrap(),
            read(&[("client", "C1"), ("segment", "MCX"), ("loss_percent", "3"), ("warn_percent", "0")]).unwrap(),
            read(&[("margin_used_percent", "80")]).unwrap(),
        ];
        assert_eq!(LimitLine::of(lines.iter().rev().flat_map(LimitLine::limits)), lines);
    }
}
