//! Where the order systems write their trades and how, as the settings file of the desk says it.

use std::fmt;
use std::str::FromStr;

use jiff::civil::Date;
use kernel::Segment;
use reference::Side as OptionSide;

use crate::domain::columns::{Amount, Columns, When};
use crate::domain::trade::Side;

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

/// Something in the settings that cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub what: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.what)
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

struct Entry {
    line: usize,
    key: String,
    value: String,
    used: bool,
}

/// The entries of one layout. Those of the first one also say where the file is.
struct Part {
    line: usize,
    entries: Vec<Entry>,
}

struct Block {
    line: usize,
    name: String,
    parts: Vec<Part>,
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
            out.push(Block { line, name: name.into(), parts: vec![Part { line, entries: Vec::new() }] });
            continue;
        }
        let Some(block) = out.last_mut() else {
            problems
                .push(Problem { line, what: "a source starts with its name in brackets, such as [Dealers]".into() });
            continue;
        };
        if raw == "or" {
            block.parts.push(Part { line, entries: Vec::new() });
            continue;
        }
        let part = block.parts.last_mut().expect("a block starts with one part");
        match raw.split_once('=').map(|(key, value)| (key.trim().to_string(), value.trim().to_string())) {
            Some((_, value)) if value.is_empty() => {
                problems.push(Problem { line, what: "the value is missing".into() })
            }
            Some((key, _)) if part.entries.iter().any(|e| e.key == key) => {
                problems.push(Problem { line, what: format!("{key} is there twice") });
            }
            Some((key, value)) => part.entries.push(Entry { line, key, value, used: false }),
            None => problems.push(Problem { line, what: format!("{raw:?} is not a name, = and a value") }),
        }
    }
    (out, problems)
}

impl Part {
    fn text(&mut self, key: &str) -> Option<(usize, String)> {
        let entry = self.entries.iter_mut().find(|e| e.key == key)?;
        entry.used = true;
        Some((entry.line, entry.value.clone()))
    }

    fn maybe<T: FromStr<Err: fmt::Display>>(&mut self, key: &str) -> Result<Option<T>, Problem> {
        let Some((line, text)) = self.text(key) else { return Ok(None) };
        text.parse().map(Some).map_err(|e: T::Err| Problem { line, what: format!("{key}: {e}") })
    }

    fn need<T: FromStr<Err: fmt::Display>>(&mut self, key: &str) -> Result<T, Problem> {
        self.maybe(key)?.ok_or_else(|| Problem { line: self.line, what: format!("{key} is missing") })
    }

    fn separator(&mut self) -> Result<char, Problem> {
        let (line, text) = self.text("separator").unwrap_or((self.line, "comma".into()));
        match text.as_str() {
            "comma" => Ok(','),
            "semicolon" => Ok(';'),
            "tab" => Ok('\t'),
            "pipe" => Ok('|'),
            one => one.parse().map_err(|_| {
                let what = "separator: comma, semicolon, tab, pipe or one character".into();
                Problem { line, what }
            }),
        }
    }

    fn layout(&mut self, segment: Segment) -> Result<Layout, Problem> {
        let out = Layout {
            separator: self.separator()?,
            fields: self.need("fields")?,
            trade_number: self.maybe("trade number")?,
            trade_id: self.need("trade id")?,
            side: self.need("side")?,
            buy: self.need("buy")?,
            sell: self.need("sell")?,
            quantity: self.need("quantity")?,
            price: self.need("price")?,
            time: self.maybe("time")?,
            token: self.maybe("token")?,
            name: self.maybe("name")?,
            terms: self.terms(segment)?,
        };
        let problem = |what: String| Err(Problem { line: self.line, what });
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

    fn terms(&mut self, segment: Segment) -> Result<Option<TermColumns>, Problem> {
        let Some(symbol) = self.maybe("symbol")? else { return Ok(None) };
        if matches!(segment, Segment::NseCash | Segment::BseCash) {
            return Ok(Some(TermColumns { symbol, series: self.maybe("series")?, expiry: None, option: None }));
        }
        let expiry = Some(self.need("expiry")?);
        let option = match self.maybe("option type")? {
            None => None,
            Some(kind) => Some(OptionColumns {
                strike: self.need("strike")?,
                kind,
                call: self.maybe("call")?.unwrap_or_else(|| Word::OneOf(vec!["CE".into()])),
                put: self.maybe("put")?.unwrap_or_else(|| Word::OneOf(vec!["PE".into()])),
                future: self.maybe("future")?.unwrap_or_else(|| Word::OneOf(vec!["XX".into()])),
            }),
        };
        Ok(Some(TermColumns { symbol, series: None, expiry, option }))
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
            match part.layout(segment) {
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
        let part = |p: &Part| {
            let mut lines: Vec<String> = p.entries.iter().map(|e| format!("{}={}", e.key, e.value)).collect();
            lines.sort();
            lines.join("\n")
        };
        self.parts.iter().map(part).collect::<Vec<_>>().join("\nor\n")
    }

    /// A misspelled name must not go unnoticed.
    fn leftovers(&self) -> Vec<Problem> {
        let entries = self.parts.iter().flat_map(|p| &p.entries).filter(|e| !e.used);
        entries.map(|e| Problem { line: e.line, what: format!("{:?} means nothing here", e.key) }).collect()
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
    /// `Ok(None)` for a future.
    pub fn side_of(&self, fields: &[&str]) -> Result<Option<OptionSide>, String> {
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
