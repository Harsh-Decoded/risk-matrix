//! A list of positions that a person wrote, to see what margin they need.

use kernel::Segment;
use reference::files::table::Table;
use reference::files::{FileProblem, Lines, Refusal};
use reference::{Identity, Side};
use rust_decimal::Decimal;

/// A position as a person names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedPosition {
    pub segment: Segment,
    pub identity: Identity,
    /// Counted as the exchange counts it, and negative when sold.
    pub quantity: i64,
}

/// Columns `segment,symbol,series,expiry,strike,side,quantity`. What a contract does not have stays empty.
pub fn position_list(bytes: &[u8]) -> Result<Lines<ListedPosition>, FileProblem> {
    let table = Table::by_hand(bytes)?;
    let (segment, symbol) = (table.column("segment")?, table.column("symbol")?);
    let (series, expiry) = (table.optional("series"), table.optional("expiry"));
    let (strike, side) = (table.optional("strike"), table.optional("side"));
    let quantity = table.column("quantity")?;
    let bad = |reason: String| Refusal::Bad(reason);
    Ok(table.read(|row| {
        let segment = row.need(segment, "the segment")?.to_uppercase();
        let segment = segment.parse::<Segment>().map_err(|e| bad(e.to_string()))?;
        let symbol = row.need(symbol, "the symbol")?.to_uppercase();
        let quantity = row.integer(quantity).ok_or_else(|| bad("the quantity is not a whole number".into()))?;
        let identity = match (row.text(expiry), row.text(strike)) {
            (_, None) if row.text(side).is_some() => return Err(bad("an option has no strike".into())),
            (None, None) => Identity::Cash { symbol, series: row.text(series).map(str::to_uppercase) },
            (None, Some(_)) => return Err(bad("an option has no expiry".into())),
            (Some(_), None) => Identity::Future { symbol, expiry: row.date(expiry, "the expiry")? },
            (Some(_), Some(_)) => {
                let strike: Option<Decimal> = row.above_zero(strike);
                let side = match row.text(side).map(str::to_uppercase).as_deref() {
                    Some("CE" | "CALL") => Side::Call,
                    Some("PE" | "PUT") => Side::Put,
                    _ => return Err(bad("an option is neither CE nor PE".into())),
                };
                let strike = strike.ok_or_else(|| bad("the strike is not a number".into()))?;
                Identity::Option { symbol, expiry: row.date(expiry, "the expiry")?, strike, side }
            }
        };
        Ok(ListedPosition { segment, identity, quantity })
    }))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::dec;

    use super::*;

    #[test]
    fn shares_futures_and_options_are_told_apart_by_what_they_have() {
        let text = "segment,symbol,series,expiry,strike,side,quantity\n\
                    nsecm,Alpha,EQ,,,,40\nMCX,OIL,,19-Jan-2027,,,-2\nNSEFO,ALPHA,,2027-01-28,1050,ce,-500\n\
                    NSEFO,ALPHA,,2027-01-28,1050,,1\nNSEFO,ALPHA,,2027-01-28,,CE,-65\nNYSE,ALPHA,,,,,1\n";
        let lines = position_list(text.as_bytes()).unwrap();
        let (jan, symbol) = (date(2027, 1, 28), || "ALPHA".to_string());
        let expected = [
            (Segment::NseCash, Identity::Cash { symbol: symbol(), series: Some("EQ".into()) }, 40),
            (Segment::Mcx, Identity::Future { symbol: "OIL".into(), expiry: date(2027, 1, 19) }, -2),
            (
                Segment::NseFo,
                Identity::Option { symbol: symbol(), expiry: jan, strike: dec!(1050), side: Side::Call },
                -500,
            ),
        ];
        let found: Vec<_> = lines.good.into_iter().map(|p| (p.segment, p.identity, p.quantity)).collect();
        assert_eq!(found, expected);
        assert_eq!(lines.bad.total(), 3, "an option without a strike is no future");
    }
}
