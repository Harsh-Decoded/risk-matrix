//! The files on banned stocks and open interest.

use std::collections::{BTreeSet, HashSet};

use jiff::civil::Date;
use reference::files::table::{Column, Table, date};
use reference::files::{FileProblem, Lines, Refusal, text};

use crate::domain::open_interest::{DeltaLine, MarketLine};

/// The exchange's list of a day, which counts as one line: without one of its stocks it would be wrong. It has a title
/// such as `Securities in Ban For Trade Date 29-DEC-2026:` and then a number and a symbol on each line. `NIL` behind the
/// title says that no stock is banned.
pub fn ban_list(bytes: &[u8], day: Date) -> Result<Lines<Vec<String>>, FileProblem> {
    let unreadable = |what: String| FileProblem::Unreadable(what);
    let text = text(bytes);
    let mut lines = text.lines().map(str::trim).filter(|l| !l.trim_matches(',').is_empty());
    let title = lines.next().ok_or(FileProblem::Empty)?;
    let words = || title.split([' ', ':', ',', '"']).filter(|w| !w.is_empty());
    let of = words().find_map(date).ok_or_else(|| unreadable("its first line has no date".into()))?;
    if of != day {
        return Err(unreadable("its first line has another date than its name".into()));
    }
    let mut symbols = Vec::new();
    for line in lines {
        let mut fields = line.split(',').map(|f| f.trim().trim_matches('"'));
        let (number, name) = (fields.next().unwrap_or_default(), fields.next().unwrap_or_default());
        if number.eq_ignore_ascii_case("nil") || name.eq_ignore_ascii_case("nil") {
            continue;
        }
        if number.parse::<u32>().is_err() || name.is_empty() {
            return Err(unreadable("a line is not a number and a symbol".into()));
        }
        symbols.push(name.to_uppercase());
    }
    let says_nil = words().any(|w| w.eq_ignore_ascii_case("nil")) || text.to_uppercase().contains("NIL");
    if symbols.is_empty() && !says_nil {
        return Err(unreadable("it names no stock and does not say NIL either".into()));
    }
    let mut out = Lines::default();
    out.add(1, Ok(symbols));
    Ok(out)
}

/// The stocks that the desk bans by itself. It counts as one line too, and it can be empty.
pub fn own_bans(bytes: &[u8]) -> Result<Lines<Vec<String>>, FileProblem> {
    let t = Table::by_hand(bytes)?;
    let symbol = t.column("symbol")?;
    let lines = t.read(|row| Ok(row.need(symbol, "the symbol")?.to_uppercase()));
    if let Some((reason, at)) = lines.bad.reasons().next() {
        return Err(FileProblem::Unreadable(format!("line {}: {reason}", at.first_line)));
    }
    let symbols: BTreeSet<String> = lines.good.into_iter().collect();
    let mut out = Lines::default();
    out.add(1, Ok(symbols.into_iter().collect()));
    Ok(out)
}

/// `combineoi`: every stock with futures and options, over all exchanges.
pub fn market_open_interest(bytes: &[u8]) -> Result<Lines<MarketLine>, FileProblem> {
    let t = Table::named(bytes)?;
    let (symbol, limit) = (t.column("NSE Symbol")?, t.column("MWPL")?);
    // bans go by this column. The other one counts an option like a future
    let names = ["Futures Equivalent Open Interest", "Future Equivalent Open Interest"];
    let quantity = t.column(names[0]).or_else(|_| t.column(names[1]))?;
    let mut seen = HashSet::new();
    Ok(t.read(|row| {
        let symbol = row.need(symbol, "the symbol")?.to_uppercase();
        let whole = |column: Column, what: &str| {
            let number =
                row.text(column).map(|n| n.replace(',', "")).and_then(|n| n.parse::<rust_decimal::Decimal>().ok());
            let number = number.and_then(|n| i64::try_from(n.trunc()).ok());
            number.ok_or_else(|| Refusal::Bad(format!("{what} is not a number")))
        };
        let (quantity, market_wide_limit) = (whole(quantity, "the open interest")?, whole(limit, "the limit")?);
        if quantity < 0 || market_wide_limit <= 0 {
            return Err(Refusal::Bad("a figure is below zero, or the limit is zero".into()));
        }
        if !seen.insert(symbol.clone()) {
            return Err(Refusal::Bad("an earlier line has the same symbol".into()));
        }
        Ok(MarketLine { symbol, quantity, market_wide_limit })
    }))
}

/// `F_CM_DELOI` and `F_TM_DELOI`: what counts for each client of the member. The columns go by their places, because
/// their names are not published.
pub fn delta_open_interest(bytes: &[u8]) -> Result<Lines<DeltaLine>, FileProblem> {
    const TRADE_ID: Column = Column::number(4);
    const SYMBOL: Column = Column::number(5);
    const QUANTITY: Column = Column::number(7);
    let t = Table::named(bytes)?;
    let mut seen = HashSet::new();
    Ok(t.read(|row| {
        let trade_id = row.need(TRADE_ID, "the client")?.to_uppercase();
        let symbol = row.need(SYMBOL, "the symbol")?.to_uppercase();
        let quantity = row.decimal(QUANTITY).ok_or_else(|| Refusal::Bad("the open interest is not a number".into()))?;
        if !seen.insert((trade_id.clone(), symbol.clone())) {
            return Err(Refusal::Bad("an earlier line has the same client and symbol".into()));
        }
        Ok(DeltaLine { trade_id, symbol, quantity })
    }))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date as day;
    use rust_decimal::dec;

    use super::*;

    const DAY: Date = day(2026, 12, 29);

    #[test]
    fn r16_the_list_of_the_exchange_names_the_banned_stocks() {
        let of = |text: &str| ban_list(text.as_bytes(), DAY).map(|l| l.good.into_iter().flatten().collect::<Vec<_>>());
        let two = "Securities in Ban For Trade Date 29-DEC-2026:\r\n1,ALPHA\r\n2,m&b\r\n";
        assert_eq!(of(two).unwrap(), ["ALPHA", "M&B"]);
        let nobody: [String; 0] = [];
        assert_eq!(of("Securities in Ban For Trade Date 29-DEC-2026: NIL\n").unwrap(), nobody);
        assert_eq!(of("Securities in Ban For Trade Date 29-DEC-2026:\nNIL\n").unwrap(), nobody);
    }

    #[test]
    fn e2_a_ban_list_that_is_not_whole_is_refused() {
        for text in [
            "",
            "Securities in Ban For Trade Date 28-DEC-2026:\n1,ALPHA\n",
            "1,ALPHA\n2,BETA\n",
            "Securities in Ban For Trade Date 29-DEC-2026:\n",
            "Securities in Ban For Trade Date 29-DEC-2026:\n1,ALPHA\n2\n",
            "Securities in Ban For Trade Date 29-DEC-2026:\n1,ALPHA\n<html>\n",
        ] {
            assert!(ban_list(text.as_bytes(), DAY).is_err(), "{text:?}");
        }
    }

    #[test]
    fn r16_the_desk_can_ban_stocks_by_itself() {
        let of = |text: &str| own_bans(text.as_bytes()).map(|l| l.good.into_iter().flatten().collect::<Vec<_>>());
        assert_eq!(of("symbol\nbeta\nALPHA\nBETA\n").unwrap(), ["ALPHA", "BETA"]);
        assert!(of("symbol\n").unwrap().is_empty(), "nothing is banned any more");
        assert!(of("symbol,note\nALPHA,\n,why\n").is_err());
    }

    #[test]
    fn r23_open_interest_is_the_one_in_futures() {
        let text = "Date,ISIN,Scrip Name,NSE Symbol,MWPL,Open Interest,Future Equivalent Open Interest,Limit for Next Day\n\
                    28-DEC-2026,INE000000001,ALPHA LTD,ALPHA,\"8,000,000\",9000000,7600000.4,No Fresh Positions\n\
                    28-DEC-2026,INE000000002,BETA LTD,BETA,100,x,x,70\n\
                    28-DEC-2026,INE000000003,GAMMA LTD,GAMMA,0,1,1,70\n";
        let lines = market_open_interest(text.as_bytes()).unwrap();
        let alpha = MarketLine { symbol: "ALPHA".into(), quantity: 7_600_000, market_wide_limit: 8_000_000 };
        assert_eq!((&lines.good[..], lines.bad.total()), (&[alpha][..], 2));
    }

    #[test]
    fn r24_the_list_of_a_member_has_every_client() {
        let text = "a,b,c,d,e,f,g\n28-DEC-2026,M1,T1, c1 ,alpha,900,-1234.5\n28-DEC-2026,M1,T1,C2,BETA\n";
        let lines = delta_open_interest(text.as_bytes()).unwrap();
        let line = DeltaLine { trade_id: "C1".into(), symbol: "ALPHA".into(), quantity: dec!(-1234.5) };
        assert_eq!((&lines.good[..], lines.bad.total()), (&[line][..], 1));
    }
}
