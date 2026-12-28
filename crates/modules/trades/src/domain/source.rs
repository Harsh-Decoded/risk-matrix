//! Where the order systems write their trades and how, as the settings file of the desk says it.

use std::str::FromStr;

use jiff::civil::Date;
use kernel::Segment;
use reference::{Identity, Side as OptionSide, Terms};
use rust_decimal::Decimal;

use crate::domain::columns::{Amount, Columns, When};
use crate::domain::entries::{Entries, Problem};
use crate::domain::trade::Side;

/// More than all shares of the largest company. Money that is counted from less than this always fits its columns.
const TOO_MANY: Decimal = Decimal::from_parts(0xD4A5_1000, 0xE8, 0, false, 0);

/// One order system's file of one segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub segment: Segment,
    /// Below the folder of all shares. The date in it is written as in `%Y%m%d`.
    pub file: String,
    /// Lines at the top of the file that are no trades.
    pub header_lines: u64,
    pub counts_in: Unit,
    /// A line is read with the first layout that splits it into enough fields.
    pub layouts: Vec<Layout>,
    /// Everything above in the words of the settings, to notice a change.
    pub settings: String,
}

/// What the quantities of a file count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Unit {
    /// Shares on NSE and BSE, lots on MCX, contracts in currency.
    #[default]
    AsExchange,
    /// What a price is for: on MCX 100 for one lot of gold, whose price is for 10 of its 1,000 grams.
    PriceUnits,
    /// What a lot is made of: on MCX 30 for one lot of 30 kg.
    TradingUnits,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub separator: char,
    /// A line has at least so many.
    pub fields: usize,
    pub trade_number: Option<Columns>,
    pub trade_id: Columns,
    pub side: Columns,
    pub buy: Word,
    pub sell: Word,
    pub quantity: Columns,
    pub price: Amount,
    pub time: Option<When>,
    pub token: Option<Columns>,
    /// The exchange's own name of a future or an option.
    pub name: Option<Columns>,
    pub terms: Option<TermColumns>,
}

/// What a contract is, one column for each term.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermColumns {
    pub symbol: Columns,
    pub series: Option<Columns>,
    pub expiry: Option<When>,
    pub option: Option<OptionColumns>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionColumns {
    pub strike: Amount,
    pub kind: Columns,
    pub call: Word,
    pub put: Word,
    /// An empty field means a future too.
    pub future: Word,
}

/// The texts that a column can have for one meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Word {
    /// Any text at all. Some files have one column for the buyer and one for the seller.
    Filled,
    Empty,
    OneOf(Vec<String>),
}

impl Word {
    pub fn fits(&self, text: Option<&str>) -> bool {
        match (self, text) {
            (Self::Filled, found) => found.is_some(),
            (Self::Empty, found) => found.is_none(),
            (Self::OneOf(_), None) => false,
            (Self::OneOf(words), Some(text)) => words.iter().any(|w| w.eq_ignore_ascii_case(text)),
        }
    }

    fn is_like(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::OneOf(a), Self::OneOf(b)) => a.iter().any(|w| b.iter().any(|v| v.eq_ignore_ascii_case(w))),
            (Self::Filled, Self::OneOf(_)) | (Self::OneOf(_), Self::Filled) => true,
            (a, b) => a == b,
        }
    }
}

impl FromStr for Word {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        Ok(match text {
            "filled" => Self::Filled,
            "empty" => Self::Empty,
            words => Self::OneOf(words.split(" or ").map(|w| w.trim().to_string()).collect()),
        })
    }
}

impl Source {
    /// The file of `day`, below the folder of all shares.
    pub fn file_of(&self, day: Date) -> String {
        day.strftime(&self.file).to_string()
    }

    /// Without a date in its name, a file is always the one of today.
    pub fn is_dated(&self) -> bool {
        self.file.contains('%')
    }
}

/// Reads the settings of all sources. The file is refused as a whole, because a source that is left out would mean
/// trades that nobody sees.
pub fn sources(text: &str) -> Result<Vec<Source>, Vec<Problem>> {
    let (blocks, mut problems) = blocks(text);
    let mut out: Vec<Source> = Vec::new();
    for mut block in blocks {
        let source = block.source();
        if source.is_ok() {
            problems.extend(block.leftovers());
        }
        match source {
            Ok(s) if out.iter().any(|o| o.name == s.name) => {
                problems.push(Problem { line: block.line, what: format!("{:?} is there twice", s.name) });
            }
            // its trades would count twice
            Ok(s) if out.iter().any(|o| o.file == s.file) => {
                problems.push(Problem { line: block.line, what: format!("another source reads {} already", s.file) });
            }
            Ok(s) => out.push(s),
            Err(found) => problems.extend(found),
        }
    }
    problems.sort_by_key(|p| p.line);
    problems.dedup();
    if problems.is_empty() { Ok(out) } else { Err(problems) }
}

struct Block {
    line: usize,
    name: String,
    /// The entries of each layout. Those of the first one also say where the file is.
    parts: Vec<Entries>,
}

fn blocks(text: &str) -> (Vec<Block>, Vec<Problem>) {
    let (mut out, mut problems): (Vec<Block>, _) = (Vec::new(), Vec::new());
    for (at, raw) in text.lines().enumerate() {
        let (line, raw) = (at + 1, raw.trim().trim_start_matches('\u{feff}'));
        if raw.is_empty() || raw.starts_with('#') {
            continue;
        }
        if let Some(name) = raw.strip_prefix('[').and_then(|r| r.strip_suffix(']')).map(str::trim) {
            if name.is_empty() {
                problems.push(Problem { line, what: "the source has no name".into() });
            }
            out.push(Block { line, name: name.into(), parts: vec![Entries::new(line)] });
            continue;
        }
        let Some(block) = out.last_mut() else {
            problems
                .push(Problem { line, what: "a source starts with its name in brackets, such as [Dealers]".into() });
            continue;
        };
        if raw == "or" {
            block.parts.push(Entries::new(line));
            continue;
        }
        let part = block.parts.last_mut().expect("a block starts with one part");
        problems.extend(part.add(line, raw).err());
    }
    (out, problems)
}

impl Layout {
    fn from_settings(part: &mut Entries, segment: Segment) -> Result<Self, Problem> {
        let out = Self {
            separator: part.separator()?,
            fields: part.need("fields")?,
            trade_number: part.maybe("trade number")?,
            trade_id: part.need("trade id")?,
            side: part.need("side")?,
            buy: part.need("buy")?,
            sell: part.need("sell")?,
            quantity: part.need("quantity")?,
            price: part.need("price")?,
            time: part.maybe("time")?,
            token: part.maybe("token")?,
            name: part.maybe("name")?,
            terms: TermColumns::from_settings(part, segment)?,
        };
        let problem = |what: String| Err(Problem { line: part.line, what });
        if out.buy.is_like(&out.sell) {
            return problem("buy and sell mean the same".into());
        }
        if out.token.is_none() && out.name.is_none() && out.terms.is_none() {
            return problem("nothing says which contract it is: token, name or symbol".into());
        }
        let last = out.last_column();
        if last > out.fields {
            return problem(format!("column {last} is used, and a line may have only {} fields", out.fields));
        }
        Ok(out)
    }
}

impl TermColumns {
    fn from_settings(part: &mut Entries, segment: Segment) -> Result<Option<Self>, Problem> {
        let Some(symbol) = part.maybe("symbol")? else { return Ok(None) };
        if matches!(segment, Segment::NseCash | Segment::BseCash) {
            return Ok(Some(Self { symbol, series: part.maybe("series")?, expiry: None, option: None }));
        }
        let expiry = Some(part.need("expiry")?);
        Ok(Some(Self { symbol, series: None, expiry, option: OptionColumns::from_settings(part)? }))
    }
}

impl Block {
    fn source(&mut self) -> Result<Source, Vec<Problem>> {
        let first = &mut self.parts[0];
        let head = (|| {
            let segment = first.need("segment").map_err(|mut p| {
                p.what += &format!(" (one of {})", Segment::ALL.map(Segment::code).join(", "));
                p
            })?;
            let file: String = first.need("file")?;
            Self::check_file(&file).map_err(|what| Problem { line: first.line, what })?;
            Ok((
                segment,
                file,
                first.maybe("header lines")?.unwrap_or(0),
                first.maybe("quantity in")?.unwrap_or_default(),
            ))
        })();
        let (segment, file, header_lines, counts_in) = head.map_err(|p| vec![p])?;
        let mut problems = Vec::new();
        let mut layouts = Vec::new();
        for part in &mut self.parts {
            match Layout::from_settings(part, segment) {
                Ok(layout) => layouts.push(layout),
                Err(p) => problems.push(p),
            }
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        let settings = self.words();
        Ok(Source { name: self.name.clone(), segment, file, header_lines, counts_in, layouts, settings })
    }

    /// A path from the desk must stay inside the folder of the shares.
    fn check_file(file: &str) -> Result<(), String> {
        let outside = |part: &str| part.is_empty() || part == "." || part == "..";
        if file.contains('\\') || file.split('/').any(outside) || !file.contains('/') {
            return Err(format!("file: {file:?} must be the name of a folder in APP_FOLDERS, then / and the file"));
        }
        let written = jiff::fmt::strtime::format(file, Date::constant(2026, 12, 29));
        written.map(|_| ()).map_err(|_| format!("file: the date in {file:?} cannot be written"))
    }

    /// All but the name, which changes nothing in what is read.
    fn words(&self) -> String {
        self.parts.iter().map(Entries::words).collect::<Vec<_>>().join("\nor\n")
    }

    /// A misspelled name must not go unnoticed.
    fn leftovers(&self) -> Vec<Problem> {
        self.parts.iter().flat_map(Entries::leftovers).collect()
    }
}

impl Unit {
    /// The quantity as the exchange counts it. The error says why there is none.
    pub fn to_exchange(self, quantity: Decimal, terms: &Terms) -> Result<i64, String> {
        let each = match self {
            Self::AsExchange => Decimal::ONE,
            Self::PriceUnits => terms.multiplier,
            Self::TradingUnits => terms.units,
        };
        let counted = quantity / each;
        if counted.abs() >= TOO_MANY {
            return Err(format!("the quantity {quantity} cannot be right"));
        }
        i64::try_from(counted).ok().filter(|_| counted.is_integer()).ok_or_else(|| match self {
            Self::AsExchange => format!("the quantity {quantity} is not a whole number"),
            _ => format!("the quantity {quantity} is not whole lots of {}", each.normalize()),
        })
    }
}

impl FromStr for Unit {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text {
            "price units" => Ok(Self::PriceUnits),
            "trading units" => Ok(Self::TradingUnits),
            _ => Err("only price units or trading units; without this line it is what the exchange counts".into()),
        }
    }
}

impl Layout {
    fn last_column(&self) -> usize {
        let terms = self.terms.as_ref();
        let option = terms.and_then(|t| t.option.as_ref());
        [
            self.trade_number.as_ref(),
            Some(&self.trade_id),
            Some(&self.side),
            Some(&self.quantity),
            Some(&self.price.columns),
            self.time.as_ref().map(|t| &t.columns),
            self.token.as_ref(),
            self.name.as_ref(),
            terms.map(|t| &t.symbol),
            terms.and_then(|t| t.series.as_ref()),
            terms.and_then(|t| t.expiry.as_ref()).map(|e| &e.columns),
            option.map(|o| &o.strike.columns),
            option.map(|o| &o.kind),
        ]
        .into_iter()
        .flatten()
        .map(Columns::last)
        .max()
        .unwrap_or(0)
    }

    pub fn side_of(&self, fields: &[&str]) -> Option<Side> {
        let text = self.side.read(fields);
        let is = |word: &Word| word.fits(text.as_deref());
        if is(&self.buy) { Some(Side::Buy) } else { is(&self.sell).then_some(Side::Sell) }
    }
}

impl OptionColumns {
    /// `None` when the settings have no column for the option type.
    pub fn from_settings(part: &mut Entries) -> Result<Option<Self>, Problem> {
        let Some(kind) = part.maybe("option type")? else { return Ok(None) };
        let mut words = |key: &str, usual: &str| -> Result<Word, Problem> {
            Ok(part.maybe(key)?.unwrap_or_else(|| Word::OneOf(vec![usual.into()])))
        };
        let (call, put, future) = (words("call", "CE")?, words("put", "PE")?, words("future", "XX")?);
        Ok(Some(Self { strike: part.need("strike")?, kind, call, put, future }))
    }

    /// The future or the option that the fields name.
    pub fn read(&self, symbol: String, expiry: Date, fields: &[&str]) -> Result<Identity, String> {
        let Some(side) = self.side_of(fields)? else { return Ok(Identity::Future { symbol, expiry }) };
        let strike = self.strike.read(fields).ok().flatten().filter(|s| *s > Decimal::ZERO);
        let strike = strike.ok_or("the strike is not a number above zero")?;
        Ok(Identity::Option { symbol, expiry, strike: strike.normalize(), side })
    }

    /// `Ok(None)` for a future.
    fn side_of(&self, fields: &[&str]) -> Result<Option<OptionSide>, String> {
        let text = self.kind.read(fields);
        let text = text.as_deref();
        match text {
            _ if self.call.fits(text) => Ok(Some(OptionSide::Call)),
            _ if self.put.fits(text) => Ok(Some(OptionSide::Put)),
            None => Ok(None),
            _ if self.future.fits(text) => Ok(None),
            Some(other) => Err(format!("the option type {other:?} is not known")),
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    /// Made up. One layout for each way a file can say something.
    pub const SETTINGS: &str = "
# two order systems
[Dealers F&O]
segment      = NSEFO
file         = dealers/fo/%Y%m%d.txt
header lines = 1
fields       = 9
trade number = 1 before _
trade id     = 2
side         = 3
buy          = B
sell         = S
quantity     = 4
price        = 5 / 100
time         = 6 as %d %b %Y %H:%M:%S
name         = 7
symbol       = 8
expiry       = 9 as %d%b%Y
or
separator    = pipe
fields       = 6
trade id     = 1 or 2
side         = 1
buy          = filled
sell         = empty
quantity     = 3
price        = 4
token        = 5

[Commodities]
segment      = MCX
file         = dealers/mcx.txt
quantity in  = trading units
fields       = 5
trade id     = 1
side         = 2
buy          = 1
sell         = 2
quantity     = 3
price        = 4
token        = 5
";

    fn what(text: &str) -> Vec<String> {
        sources(text).unwrap_err().iter().map(Problem::to_string).collect()
    }

    #[test]
    fn c6_every_source_is_described_in_the_settings_file() {
        let all = sources(SETTINGS).unwrap();
        let [fo, mcx] = &all[..] else { panic!("{all:?}") };
        assert_eq!((fo.name.as_str(), fo.segment, fo.header_lines), ("Dealers F&O", Segment::NseFo, 1));
        assert_eq!(fo.file_of(date(2026, 12, 29)), "dealers/fo/20261229.txt");
        assert_eq!((fo.is_dated(), mcx.is_dated()), (true, false));
        assert_eq!(fo.layouts.iter().map(|l| (l.separator, l.fields)).collect::<Vec<_>>(), [(',', 9), ('|', 6)]);
        assert_eq!((fo.counts_in, mcx.counts_in), (Unit::AsExchange, Unit::TradingUnits));
        assert_ne!(fo.settings, mcx.settings);
        assert_eq!(sources("# nothing yet\n"), Ok(vec![]));
    }

    #[test]
    fn a_mistake_in_the_settings_is_named_with_its_line() {
        assert_eq!(what("segment = MCX"), ["line 1: a source starts with its name in brackets, such as [Dealers]"]);
        let changed = |from: &str, to: &str| what(&SETTINGS.replacen(from, to, 1));
        assert_eq!(
            changed("quantity     = 4", "quantity = four"),
            ["line 13: quantity: \"four\" is not the number of a column"]
        );
        assert_eq!(changed("price        = 5 / 100", "")[0], "line 3: price is missing");
        assert_eq!(changed("header lines", "head lines"), ["line 6: \"head lines\" means nothing here"]);
        assert_eq!(changed("sell         = S", "sell = b"), ["line 3: buy and sell mean the same"]);
        assert_eq!(
            changed("token        = 5\n", ""),
            ["line 19: nothing says which contract it is: token, name or symbol"]
        );
        assert_eq!(
            changed("fields       = 9", "fields = 8"),
            ["line 3: column 9 is used, and a line may have only 8 fields"]
        );
        assert_eq!(changed("[Commodities]", "[Dealers F&O]"), ["line 30: \"Dealers F&O\" is there twice"]);
        assert_eq!(
            changed("dealers/mcx.txt", "dealers/fo/%Y%m%d.txt"),
            ["line 30: another source reads dealers/fo/%Y%m%d.txt already"]
        );
        assert!(
            changed("segment      = MCX", "segment = Mcx")[0]
                .ends_with("(one of NSECM, NSEFO, NSECD, BSECM, BSEFO, MCX)")
        );
        for outside in ["/etc/passwd", "../secrets", "dealers/../../x", "trades.txt", "dealers\\x", "dealers/%!"] {
            assert!(changed("dealers/mcx.txt", outside)[0].contains("file: "), "{outside}");
        }
    }

    #[test]
    fn the_template_for_the_desk_can_be_used_as_it_is() {
        let found = sources(include_str!("../../../../../docs/templates/oms-sources.txt")).unwrap();
        let names: Vec<_> = found.iter().map(|s| (s.name.as_str(), s.segment, s.layouts.len())).collect();
        let (fo, cash) = (Segment::NseFo, Segment::NseCash);
        let expected =
            [("Dealers futures and options", fo, 1), ("Dealers cash", cash, 1), ("Commodities", Segment::Mcx, 2)];
        assert_eq!(names, expected);
        assert_eq!(found[2].file_of(Date::constant(2026, 12, 29)), "oms-2/MCX_29122026.csv");
    }
}
