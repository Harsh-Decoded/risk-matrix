//! How the broker writes the opening positions, as the settings file of the desk says it, and what one line says.

use jiff::civil::Date;
use kernel::Segment;
use reference::Identity;
use rust_decimal::Decimal;
use trades::settings::{Amount, Columns, Entries, OptionColumns, Problem, Unit, When, Word};

/// No position of a client costs as much, and the database has room for the sum of many.
const TOO_MUCH: Decimal = Decimal::from_parts(0xA4C6_8000, 0x3_8D7E, 0, false, 0);
const CASH: [Segment; 2] = [Segment::NseCash, Segment::BseCash];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// The date in it is written as in `%Y%m%d`.
    file: String,
    pub header_lines: usize,
    pub separator: char,
    /// A line has at least so many.
    fields: usize,
    pub counts_in: Unit,
    /// The file does not name the segment. A contract is looked for in these, one after the other.
    segments: Vec<Segment>,
    client: Columns,
    symbol: Columns,
    series: Option<Columns>,
    expiry: When,
    /// What shares have as their expiry, when it is not empty.
    no_expiry: Option<Date>,
    /// An option type that says that a line is a share.
    share: Word,
    option: OptionColumns,
    bought: Amount,
    bought_value: Amount,
    sold: Amount,
    sold_value: Amount,
}

/// What a line says about a position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokerLine {
    pub number: u64,
    /// In capitals, like the codes of the client list.
    pub client: String,
    /// As the broker names it.
    pub contract: Identity,
    pub segments: Vec<Segment>,
    /// Below zero when sold, and counted as the broker counts it.
    pub quantity: Decimal,
    /// What was paid since the start of the month, less what was received.
    pub cost: Decimal,
}

struct Segments(Vec<Segment>);

impl std::str::FromStr for Segments {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let one = |code: &str| {
            let known = || Segment::ALL.map(Segment::code).join(", ");
            code.trim().parse().map_err(|_| format!("{:?} is not one of {}", code.trim(), known()))
        };
        text.split(',').map(one).collect::<Result<_, _>>().map(Self)
    }
}

struct Day(Date);

impl std::str::FromStr for Day {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        Date::strptime("%d-%m-%Y", text).map(Self).map_err(|_| format!("{text:?} is not a date such as 01-01-2000"))
    }
}

impl Layout {
    pub fn read(settings: &str) -> Result<Self, Vec<Problem>> {
        let (mut entries, mut problems) = Entries::read(settings);
        match Self::from_entries(&mut entries) {
            Ok(layout) => {
                problems.extend(entries.leftovers());
                if problems.is_empty() { Ok(layout) } else { Err(problems) }
            }
            Err(problem) => {
                problems.push(problem);
                Err(problems)
            }
        }
    }

    fn from_entries(e: &mut Entries) -> Result<Self, Problem> {
        let problem = |line: usize, what: &str| Err(Problem { line, what: what.into() });
        let file: String = e.need("file")?;
        if file.contains('/') || Date::constant(2026, 12, 29).strftime(&file).to_string() == file {
            return problem(
                e.line,
                "file: only the name, with the date of the day it opens, such as opening_%d%m%Y.csv",
            );
        }
        let segments = e.maybe("segments")?.map_or_else(|| Segment::ALL.to_vec(), |s: Segments| s.0);
        let Some(option) = OptionColumns::from_settings(e)? else {
            return problem(e.line, "option type is missing");
        };
        Ok(Self {
            file,
            header_lines: e.maybe("header lines")?.unwrap_or(0),
            separator: e.separator()?,
            fields: e.need("fields")?,
            counts_in: e.maybe("quantity in")?.unwrap_or_default(),
            segments,
            client: e.need("client")?,
            symbol: e.need("symbol")?,
            series: e.maybe("series")?,
            expiry: e.need("expiry")?,
            no_expiry: e.maybe("no expiry")?.map(|d: Day| d.0),
            share: e.maybe("share")?.unwrap_or_else(|| Word::OneOf(vec!["EQ".into()])),
            option,
            bought: e.need("bought")?,
            bought_value: e.need("bought value")?,
            sold: e.need("sold")?,
            sold_value: e.need("sold value")?,
        })
    }

    /// The day that a file of this name opens. `None` for any other file.
    pub fn day_of(&self, file_name: &str) -> Option<Date> {
        Date::strptime(&self.file, file_name).ok()
    }

    /// The error names what is wrong without the line's own values.
    pub fn line(&self, number: u64, fields: &[&str]) -> Result<BrokerLine, String> {
        if fields.len() < self.fields {
            return Err(format!("it has fewer than {} fields", self.fields));
        }
        let client = self.client.read(fields).ok_or("the client is missing")?.to_uppercase();
        let symbol = self.symbol.read(fields).ok_or("the symbol is missing")?.to_uppercase();
        let contract = self.contract(symbol, fields)?;
        let is_share = contract.expiry().is_none();
        let segments = self.segments.iter().copied().filter(|s| CASH.contains(s) == is_share).collect();
        let amount = |a: &Amount, what: &str| match a.read(fields).map(Option::unwrap_or_default) {
            Ok(found) if found.abs() < TOO_MUCH => Ok(found),
            Ok(_) => Err(format!("the {what} cannot be right")),
            Err(_) => Err(format!("the {what} is not a number")),
        };
        let quantity = amount(&self.bought, "bought quantity")? - amount(&self.sold, "sold quantity")?;
        let cost = amount(&self.bought_value, "bought value")? - amount(&self.sold_value, "sold value")?;
        Ok(BrokerLine { number, client, contract, segments, quantity, cost })
    }

    fn contract(&self, symbol: String, fields: &[&str]) -> Result<Identity, String> {
        let share = |symbol| {
            let series = self.series.as_ref().and_then(|s| s.read(fields)).map(|s| s.to_uppercase());
            Ok(Identity::Cash { symbol, series })
        };
        if self.expiry.columns.read(fields).is_none() || self.share.fits(self.option.kind.read(fields).as_deref()) {
            return share(symbol);
        }
        match self.expiry.read(fields).0 {
            None => Err("the expiry is not a date".into()),
            found if found == self.no_expiry => share(symbol),
            Some(expiry) => self.option.read(symbol, expiry, fields),
        }
    }
}

#[cfg(test)]
pub mod tests {
    use jiff::civil::date;
    use reference::Side;
    use rust_decimal::dec;

    use super::*;

    /// Made up.
    pub const SETTINGS: &str = "
        file = open_%d%m%Y.csv
        fields = 10
        quantity in = price units
        segments = NSEFO, NSECM, BSECM, MCX, NSECD
        client = 1
        symbol = 2
        series = 3
        expiry = 4 as %b %d %Y or %d-%b-%y
        no expiry = 01-01-2000
        strike = 5
        option type = 6
        bought = 7
        bought value = 8
        sold = 9
        sold value = 10";

    pub fn line(text: &str) -> Result<BrokerLine, String> {
        Layout::read(SETTINGS).unwrap().line(1, &text.split(',').collect::<Vec<_>>())
    }

    #[test]
    fn o1_the_name_of_the_file_carries_the_day_it_opens() {
        let layout = Layout::read(SETTINGS).unwrap();
        assert_eq!(layout.day_of("open_29122026.csv"), Some(date(2026, 12, 29)));
        assert_eq!((layout.day_of("open.csv"), layout.day_of("open_29122026.csv.bak")), (None, None));
    }

    #[test]
    fn a_line_says_who_holds_what_and_what_it_cost() {
        let found = line("c1,nifty,,DEC 29 2026,25000,CE,100,1500.50,30,600").unwrap();
        let contract = Identity::Option {
            symbol: "NIFTY".into(),
            expiry: date(2026, 12, 29),
            strike: dec!(25000),
            side: Side::Call,
        };
        let segments = vec![Segment::NseFo, Segment::Mcx, Segment::NseCurrency];
        let expected =
            BrokerLine { number: 1, client: "C1".into(), contract, segments, quantity: dec!(70), cost: dec!(900.50) };
        assert_eq!(found, expected);
        let saved_by_a_spreadsheet = line("C1,GOLD,,29-Dec-26,,,0,0,5,\"").unwrap_err();
        assert_eq!(saved_by_a_spreadsheet, "the sold value is not a number");
        let future = line("C1,GOLD,,29-Dec-26,,,,,5,600").unwrap();
        assert_eq!(future.contract, Identity::Future { symbol: "GOLD".into(), expiry: date(2026, 12, 29) });
        assert_eq!((future.quantity, future.cost), (dec!(-5), dec!(-600)));
    }

    #[test]
    fn a_line_without_an_expiry_is_a_share() {
        for text in
            ["C1,ACME,eq,,,,5,100,,", "C1,ACME,EQ,JAN 01 2000,,XX,5,100,,", "C1,ACME,EQ,DEC 29 2026,,EQ,5,100,,"]
        {
            let found = line(text).unwrap();
            assert_eq!(found.contract, Identity::Cash { symbol: "ACME".into(), series: Some("EQ".into()) }, "{text}");
            assert_eq!(found.segments, CASH);
        }
    }

    #[test]
    fn a_line_that_cannot_be_read_says_why_without_its_values() {
        for (text, reason) in [
            ("C1,X", "it has fewer than 10 fields"),
            (",X,,,,,1,1,,", "the client is missing"),
            ("C1,,,,,,1,1,,", "the symbol is missing"),
            ("C1,X,,soon,,,1,1,,", "the expiry is not a date"),
            ("C1,X,,,,,one,1,,", "the bought quantity is not a number"),
            ("C1,X,,,,,1,1000000000000000,,", "the bought value cannot be right"),
        ] {
            assert_eq!(line(text).unwrap_err(), reason);
        }
    }

    #[test]
    fn the_template_for_the_desk_can_be_read() {
        let layout = Layout::read(include_str!("../../../../../docs/templates/opening-file.txt")).unwrap();
        assert_eq!(layout.day_of("opening_29122026.csv"), Some(date(2026, 12, 29)));
        for expiry in ["29-Dec-2026", "29-Dec-26", "29/12/2026"] {
            let fields = ["C1", "GOLD", "", expiry, "", "", "1", "100", "", ""];
            assert_eq!(layout.line(2, &fields).unwrap().contract.expiry(), Some(date(2026, 12, 29)), "{expiry}");
        }
    }

    #[test]
    fn settings_that_cannot_be_used_say_where() {
        let problems =
            |text: &str| -> Vec<String> { Layout::read(text).unwrap_err().iter().map(ToString::to_string).collect() };
        let changed = |from: &str, to: &str| problems(&SETTINGS.replace(from, to));
        assert_eq!(changed("symbol = 2", "symbols = 2"), ["line 1: symbol is missing"]);
        assert_eq!(changed("series = 3", "serie = 3"), ["line 8: \"serie\" means nothing here"]);
        assert!(changed("open_%d%m%Y.csv", "open.csv")[0].contains("only the name, with the date"));
        assert!(changed("NSECM,", "NSE,")[0].contains("\"NSE\" is not one of"));
        assert!(changed("01-01-2000", "never")[0].contains("\"never\" is not a date"));
    }
}
