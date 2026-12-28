//! Turns one line of an order system's file into a trade.

use jiff::civil::{Date, Time};
use kernel::Segment;
use reference::{Contract, Finder, Identity, in_words};
use rust_decimal::Decimal;

use crate::domain::columns::number;
use crate::domain::source::{Layout, Source, TermColumns, Unit};
use crate::domain::trade::Side;

/// The decimals of a price that the database keeps.
const STORED: u32 = 6;
/// No price comes near it, and the database has no room for more.
const TOO_HIGH: Decimal = Decimal::from_parts(1_000_000_000, 0, 0, false, 0);
/// Longer than the numbers and IDs of any exchange or order system.
const LONGEST_ID: usize = 100;
/// Of a line that nobody can read, this much is kept.
const KEPT: usize = 1000;

/// What a line says about a trade.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Reported {
    pub contract: i64,
    /// The exchange's number of the trade, if the file has it.
    pub trade_number: Option<String>,
    pub trade_id: String,
    pub side: Side,
    /// Counted as the exchange counts it, and above zero.
    pub quantity: i64,
    pub price: Decimal,
    /// In India. `None` when the file has no time or one that nobody can read: the trade counts all the same.
    pub at: Option<Time>,
}

/// Why a line did not become a trade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    pub reason: String,
    /// The trade ID of a line that lacks nothing but a contract we know. It is tried again after the next load.
    pub waits_as: Option<String>,
}

impl LeftOut {
    fn because(reason: impl Into<String>) -> Self {
        Self { reason: reason.into(), waits_as: None }
    }
}

/// What several lines of a file became, each with its number in the file.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Lines {
    pub trades: Vec<(i64, Reported)>,
    pub left_out: Vec<(i64, String, LeftOut)>,
}

impl Source {
    /// `first` is the number of the first line of `text` in the file.
    pub fn read_all(&self, text: &str, first: u64, day: Date, finder: &Finder) -> Lines {
        let lines = (first..).zip(text.lines());
        self.read_lines(lines.map(|(number, line)| (number.cast_signed(), line)), day, finder)
    }

    pub fn read_lines<'l>(&self, lines: impl Iterator<Item = (i64, &'l str)>, day: Date, finder: &Finder) -> Lines {
        let mut out = Lines::default();
        for (number, line) in lines {
            let line = if number == 1 { line.trim_start_matches('\u{feff}') } else { line };
            if number <= self.header_lines.cast_signed() || line.trim().is_empty() {
                continue;
            }
            match self.read(line, day, finder) {
                Ok(trade) => out.trades.push((number, trade)),
                Err(left_out) => {
                    let kept = if left_out.waits_as.is_some() { usize::MAX } else { KEPT };
                    out.left_out.push((number, line.chars().take(kept).collect(), left_out));
                }
            }
        }
        out
    }

    /// `day` is the trading day that the file belongs to.
    fn read(&self, line: &str, day: Date, finder: &Finder) -> Result<Reported, LeftOut> {
        let mut split = Vec::new();
        for layout in &self.layouts {
            let fields: Vec<&str> = line.split(layout.separator).collect();
            if fields.len() >= layout.fields {
                return self.trade(layout, &fields, day, finder);
            }
            split.push(format!("{} fields, needs {}", fields.len(), layout.fields));
        }
        Err(LeftOut::because(format!("the line has {}", split.join(", or "))))
    }

    fn trade(&self, layout: &Layout, fields: &[&str], day: Date, finder: &Finder) -> Result<Reported, LeftOut> {
        let trade_id = layout.trade_id.read(fields).ok_or_else(|| LeftOut::because("the trade ID is missing"))?;
        let trade_number = layout.trade_number.as_ref().and_then(|n| n.read(fields));
        for (what, text) in [("trade ID", Some(&trade_id)), ("trade number", trade_number.as_ref())] {
            if text.is_some_and(|t| t.len() > LONGEST_ID) {
                return Err(LeftOut::because(format!("the {what} is longer than {LONGEST_ID} characters")));
            }
        }
        let side = layout.side_of(fields).ok_or_else(|| {
            LeftOut::because(match layout.side.read(fields) {
                Some(text) => format!("{text:?} is neither buy nor sell"),
                None => "nothing says buy or sell".into(),
            })
        })?;
        let quantity = layout.quantity.read(fields).and_then(|q| number(&q)).filter(|q| *q > Decimal::ZERO);
        let quantity = quantity.ok_or_else(|| LeftOut::because("the quantity is not a number above zero"))?;
        let price = layout.price.read(fields).ok().flatten();
        let price = price.ok_or_else(|| LeftOut::because("the price is not a number"))?;
        if price.abs() >= TOO_HIGH {
            return Err(LeftOut::because(format!("the price {price} cannot be right")));
        }
        let (date, at) = layout.time.as_ref().map(|t| t.read(fields)).unwrap_or_default();
        if let Some(date) = date.filter(|d| *d != day) {
            return Err(LeftOut::because(format!("the trade is of {}, not of {}", in_words(date), in_words(day))));
        }
        let contract = find(layout, fields, self.segment, finder).map_err(|unknown| match unknown {
            Unknown::Unreadable(reason) => LeftOut::because(reason),
            Unknown::NotFound(name) => {
                let reason = format!("no contract of {} is {name}", self.segment);
                LeftOut { reason, waits_as: Some(trade_id.clone()) }
            }
        })?;
        let quantity = self.as_the_exchange_counts(quantity, contract)?;
        Ok(Reported {
            contract: contract.id,
            trade_number,
            trade_id,
            side,
            quantity,
            price: price.round_dp(STORED).normalize(),
            at,
        })
    }

    fn as_the_exchange_counts(&self, quantity: Decimal, contract: &Contract) -> Result<i64, LeftOut> {
        let each = match self.counts_in {
            Unit::AsExchange => Decimal::ONE,
            Unit::PriceUnits => contract.terms.multiplier,
            Unit::TradingUnits => contract.terms.units,
        };
        let counted = quantity / each;
        i64::try_from(counted).ok().filter(|_| counted.is_integer()).ok_or_else(|| {
            LeftOut::because(match self.counts_in {
                Unit::AsExchange => format!("the quantity {quantity} is not a whole number"),
                _ => format!("the quantity {quantity} is not whole lots of {}", each.normalize()),
            })
        })
    }
}

enum Unknown {
    /// The line itself is wrong.
    Unreadable(String),
    /// The name of a contract that the loaded day does not have.
    NotFound(String),
}

/// By the exchange's number, then by its name, then by the terms: the first that the loaded day has.
fn find<'f>(layout: &Layout, fields: &[&str], segment: Segment, finder: &'f Finder) -> Result<&'f Contract, Unknown> {
    let mut names = Vec::new();
    if let Some(token) = layout.token.as_ref().and_then(|t| t.read(fields)) {
        if let Some(found) = token.parse().ok().and_then(|t| finder.by_token(segment, t)) {
            return Ok(found);
        }
        names.push(format!("number {token}"));
    }
    if let Some(name) = layout.name.as_ref().and_then(|n| n.read(fields)) {
        if let Some(found) = finder.by_name(segment, &name) {
            return Ok(found);
        }
        names.push(name);
    }
    if let Some(terms) = &layout.terms {
        let identity = identity(terms, fields).map_err(Unknown::Unreadable)?;
        if let Some(found) = finder.by_identity(segment, &identity) {
            return Ok(found);
        }
        names.push(identity.to_string());
    }
    if names.is_empty() {
        return Err(Unknown::Unreadable("nothing says which contract it is".into()));
    }
    Err(Unknown::NotFound(names.join(" or ")))
}

fn identity(terms: &TermColumns, fields: &[&str]) -> Result<Identity, String> {
    let symbol = terms.symbol.read(fields).ok_or("the symbol is missing")?.to_uppercase();
    let Some(expiry) = &terms.expiry else {
        return Ok(Identity::Cash { symbol, series: terms.series.as_ref().and_then(|s| s.read(fields)) });
    };
    let expiry = expiry.read(fields).0.ok_or("the expiry is not a date")?;
    let Some(option) = &terms.option else { return Ok(Identity::Future { symbol, expiry }) };
    let Some(side) = option.side_of(fields)? else { return Ok(Identity::Future { symbol, expiry }) };
    let strike = option.strike.read(fields).ok().flatten().filter(|s| *s > Decimal::ZERO);
    let strike = strike.ok_or("the strike is not a number above zero")?;
    Ok(Identity::Option { symbol, expiry, strike: strike.normalize(), side })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use jiff::civil::date;
    use reference::{DayState, SegmentDay, Side as OptionSide, Snapshot, Terms};
    use rust_decimal::dec;

    use super::*;
    use crate::domain::source::sources;

    const DAY: Date = date(2026, 12, 29);

    fn contract(id: i64, name: &str, identity: Identity) -> Contract {
        let terms = Terms {
            token: id * 10,
            name: Some(name.into()),
            lot_size: 1,
            multiplier: dec!(100),
            tick_size: None,
            units: dec!(30),
            asset_code: None,
        };
        Contract { id, identity, terms, underlying_id: 1, closing: None }
    }

    fn finder() -> Finder {
        let expiry = date(2026, 12, 31);
        let option = Identity::Option { symbol: "INDEX".into(), expiry, strike: dec!(250), side: OptionSide::Call };
        let contracts = vec![
            contract(1, "INDEX26DECFUT", Identity::Future { symbol: "INDEX".into(), expiry }),
            contract(2, "INDEX26DEC250CE", option),
        ];
        let share = contract(3, "One Ltd", Identity::Cash { symbol: "ONE".into(), series: Some("BE".into()) });
        let day = |contracts| SegmentDay::new(DAY, DayState::Ready, contracts);
        let days = [(Segment::NseFo, day(contracts)), (Segment::NseCash, day(vec![share]))].into();
        Finder::new(Arc::new(Snapshot { days, ..Snapshot::default() }))
    }

    const FO: &str = "
        [F&O]
        segment = NSEFO
        file = a/b
        fields = 10
        trade number = 1 before _
        trade id = 2
        side = 3
        buy = 1
        sell = 2
        quantity = 4
        price = 5 / 100
        time = 6 as %d %b %Y %H:%M:%S
        symbol = 7
        expiry = 8 as %d%b%Y
        strike = 9 / 100
        option type = 10";

    fn read_with(settings: &str, line: &str) -> Result<Reported, LeftOut> {
        sources(settings).unwrap()[0].read(line, DAY, &finder())
    }

    fn read(line: &str) -> Result<Reported, LeftOut> {
        read_with(FO, line)
    }

    fn reason(found: Result<Reported, LeftOut>) -> String {
        found.unwrap_err().reason
    }

    const LINE: &str = "77_1,T1,2,50,12345,29 Dec 2026 09:15:01,index,31Dec2026,25000,CE";

    #[test]
    fn t1_a_line_becomes_a_trade_with_everything_it_says() {
        let expected = Reported {
            contract: 2,
            trade_number: Some("77".into()),
            trade_id: "T1".into(),
            side: Side::Sell,
            quantity: 50,
            price: dec!(123.45),
            at: Some(Time::constant(9, 15, 1, 0)),
        };
        assert_eq!(read(LINE), Ok(expected));
        assert_eq!(read(&LINE.replace("25000,CE", ",")).unwrap().contract, 1);
        assert_eq!(read(&LINE.replace("25000,CE", "-1,XX")).unwrap().contract, 1);
    }

    #[test]
    fn t1_a_line_that_is_no_trade_has_its_reason() {
        let changed = |from: &str, to: &str| reason(read(&LINE.replace(from, to)));
        assert_eq!(reason(read("a,b")), "the line has 2 fields, needs 10");
        assert_eq!(changed(",T1,", ", ,"), "the trade ID is missing");
        assert_eq!(changed(",2,", ",3,"), "\"3\" is neither buy nor sell");
        assert_eq!(changed(",2,", ",,"), "nothing says buy or sell");
        assert_eq!(changed(",50,", ",0,"), "the quantity is not a number above zero");
        assert_eq!(changed(",50,", ",0.5,"), "the quantity 0.5 is not a whole number");
        assert_eq!(changed("12345", "x"), "the price is not a number");
        assert_eq!(changed("12345", "123456789012"), "the price 1234567890.12 cannot be right");
        assert_eq!(changed("77", &"7".repeat(101)), "the trade number is longer than 100 characters");
        assert_eq!(changed("31Dec2026", "soon"), "the expiry is not a date");
        assert_eq!(changed("25000,CE", "0,CE"), "the strike is not a number above zero");
        assert_eq!(changed("CE", "AB"), "the option type \"AB\" is not known");
    }

    #[test]
    fn t1_every_line_is_a_trade_or_left_out_under_its_number() {
        let source = &sources(&FO.replace("fields = 10", "fields = 10\nheader lines = 2")).unwrap()[0];
        let text = format!("\u{feff}the names\nof the columns\n{LINE}\r\n\n  \nwrong\n{LINE}\n");
        let all = source.read_all(&text, 1, DAY, &finder());
        assert_eq!(all.trades.iter().map(|t| t.0).collect::<Vec<_>>(), [3, 7]);
        assert_eq!(all.left_out.iter().map(|l| (l.0, l.1.as_str())).collect::<Vec<_>>(), [(6, "wrong")]);
        let later = source.read_all(&text, 11, DAY, &finder());
        assert_eq!((later.trades.len(), later.left_out.len()), (2, 3), "the header stands at the top only");
    }

    #[test]
    fn t2_a_trade_of_another_day_is_left_out() {
        let found = reason(read(&LINE.replace("29 Dec 2026", "28 Dec 2026")));
        assert_eq!(found, "the trade is of 28 Dec 2026, not of 29 Dec 2026");
    }

    #[test]
    fn t7_a_line_waits_when_only_its_contract_is_unknown() {
        let found = read(&LINE.replace("25000,CE", "26000,PE")).unwrap_err();
        assert_eq!(found.reason, "no contract of NSE F&O is INDEX 31 Dec 2026 260 put");
        assert_eq!(found.waits_as.as_deref(), Some("T1"));
        assert_eq!(read("a,b").unwrap_err().waits_as, None);
    }

    #[test]
    fn t9_a_trade_without_a_readable_time_counts() {
        assert_eq!(read(&LINE.replace("29 Dec 2026 09:15:01", "")).unwrap().at, None);
        assert_eq!(read(&LINE.replace("29 Dec 2026 09:15:01", "yes")).unwrap().at, None);
    }

    #[test]
    fn t10_each_line_is_read_with_the_first_layout_that_fits_it() {
        let two = format!(
            "{FO}\nor\nseparator = pipe\nfields = 6\ntrade id = 1 or 2\nside = 1\nbuy = filled\nsell = empty\n\
             quantity = 3\nprice = 4\ntoken = 5\nname = 6"
        );
        let read = |line: &str| read_with(&two, line);
        assert_eq!(read(LINE).unwrap().trade_id, "T1");
        let bought = read("T8||5|1.5|20|").unwrap();
        assert_eq!((bought.trade_id.as_str(), bought.side, bought.contract), ("T8", Side::Buy, 2));
        let sold = read("|T9|5|1.5|999|index26decfut").unwrap();
        assert_eq!((sold.trade_id.as_str(), sold.side, sold.contract), ("T9", Side::Sell, 1));
        assert_eq!(reason(read("|T9|5|1.5||")), "nothing says which contract it is");
        assert_eq!(reason(read("|T9|5|1.5|999|X")), "no contract of NSE F&O is number 999 or X");
        assert_eq!(reason(read("a|b")), "the line has 1 fields, needs 10, or 2 fields, needs 6");
    }

    #[test]
    fn quantities_can_be_counted_in_three_ways() {
        let quantity = |unit: &str, quantity: &str| {
            let settings = FO.replace("fields = 10", &format!("fields = 10\nquantity in = {unit}"));
            read_with(&settings, &LINE.replace(",50,", &format!(",{quantity},"))).map(|t| t.quantity)
        };
        assert_eq!(quantity("price units", "200"), Ok(2));
        assert_eq!(quantity("trading units", "60"), Ok(2));
        assert_eq!(quantity("trading units", "50").unwrap_err().reason, "the quantity 50 is not whole lots of 30");
    }

    #[test]
    fn a_share_is_found_by_its_symbol_and_series() {
        let cash = "[Cash]\nsegment = NSECM\nfile = a/b\nfields = 6\ntrade id = 1\nside = 2\nbuy = B\nsell = S\n\
                    quantity = 3\nprice = 4\nsymbol = 5\nseries = 6";
        assert_eq!(read_with(cash, "T1,B,5,10,ONE,BE").unwrap().contract, 3);
        assert_eq!(read_with(cash, "T1,B,5,10,ONE,").unwrap().contract, 3);
        assert_eq!(reason(read_with(cash, "T1,B,5,10,ONE,SM")), "no contract of NSE cash is ONE SM");
    }
}
