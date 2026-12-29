//! Reading a CSV file by its column names, so that a file with its columns in another order still reads.

use std::str::FromStr;

use csv::StringRecord;
use jiff::Span;
use jiff::civil::Date;
use rust_decimal::Decimal;

use super::{FileProblem, Lines, Refusal};

const SECONDS_OF_A_DAY: i64 = 86_400;

/// Position of a column. `None` when the file does not have it.
#[derive(Clone, Copy)]
pub struct Column(Option<usize>);

impl Column {
    /// For files without column names. The first column is 1.
    pub const fn number(n: usize) -> Self {
        Self(Some(n - 1))
    }
}

pub struct Table {
    text: String,
    names: Option<Vec<String>>,
    /// Refuses a line with more fields than there are names.
    has_no_more: bool,
}

impl Table {
    /// The names of the columns are in the first line.
    pub fn named(bytes: &[u8]) -> Result<Self, FileProblem> {
        let mut table = Self::unnamed(bytes)?;
        let names = table.reader(false).into_records().next().ok_or(FileProblem::Empty)?;
        let names = names.map_err(|e| FileProblem::Unreadable(e.to_string()))?;
        table.names = Some(names.iter().map(|n| n.trim().to_string()).collect());
        Ok(table)
    }

    /// The same for a list that people write. One comma too many moves what follows into other columns, and nobody would
    /// notice.
    pub fn by_hand(bytes: &[u8]) -> Result<Self, FileProblem> {
        Ok(Self { has_no_more: true, ..Self::named(bytes)? })
    }

    pub fn unnamed(bytes: &[u8]) -> Result<Self, FileProblem> {
        let text = text(bytes);
        if text.trim().is_empty() {
            return Err(FileProblem::Empty);
        }
        Ok(Self { text, names: None, has_no_more: false })
    }

    pub fn column(&self, name: &str) -> Result<Column, FileProblem> {
        match self.optional(name) {
            Column(None) => Err(FileProblem::NoColumn(name.to_string())),
            found => Ok(found),
        }
    }

    pub fn optional(&self, name: &str) -> Column {
        Column(self.names.iter().flatten().position(|n| n.eq_ignore_ascii_case(name)))
    }

    /// Lines may have more or fewer fields than the first one: some exchange files end every line with extra commas.
    fn reader(&self, has_names: bool) -> csv::Reader<&[u8]> {
        csv::ReaderBuilder::new().has_headers(has_names).flexible(true).from_reader(self.text.as_bytes())
    }

    pub fn read<T>(&self, mut read: impl FnMut(&Row) -> Result<T, Refusal>) -> Lines<T> {
        let mut out = Lines::default();
        let mut reader = self.reader(self.names.is_some());
        let mut record = StringRecord::new();
        loop {
            let line = reader.position().line();
            match reader.read_record(&mut record) {
                Ok(false) => return out,
                Ok(true) => {
                    let line = record.position().map_or(line, csv::Position::line);
                    let known = self.names.as_ref().filter(|_| self.has_no_more).map_or(usize::MAX, Vec::len);
                    let has_more = record.iter().skip(known).any(|field| !field.trim().is_empty());
                    out.add(line, if has_more { Err(more_fields()) } else { read(&Row(&record)) });
                }
                Err(_) => out.add(line, Err(Refusal::Bad("the line is not in the CSV format".into()))),
            }
        }
    }
}

fn more_fields() -> Refusal {
    let reason =
        "it has more fields than the first line has names; a number or a text with a comma needs quotation marks";
    Refusal::Bad(reason.into())
}

pub struct Row<'r>(&'r StringRecord);

impl Row<'_> {
    pub fn fields(&self) -> usize {
        self.0.len()
    }

    /// `None` when the field is empty or not there.
    pub fn text(&self, column: Column) -> Option<&str> {
        column.0.and_then(|at| self.0.get(at)).map(str::trim).filter(|t| !t.is_empty())
    }

    /// `what` names the value in words, such as "the symbol".
    pub fn need(&self, column: Column, what: &str) -> Result<&str, Refusal> {
        self.text(column).ok_or_else(|| Refusal::Bad(format!("{what} is missing")))
    }

    pub fn decimal(&self, column: Column) -> Option<Decimal> {
        self.text(column).and_then(decimal)
    }

    /// `None` for zero and less, which exchanges write when they have no value.
    pub fn above_zero(&self, column: Column) -> Option<Decimal> {
        self.decimal(column).filter(|d| *d > Decimal::ZERO)
    }

    pub fn integer(&self, column: Column) -> Option<i64> {
        let text = self.text(column)?;
        // some files write whole numbers as 1.441000E+03
        text.parse().ok().or_else(|| decimal(text).filter(Decimal::is_integer)?.try_into().ok())
    }

    pub fn token(&self, column: Column) -> Result<i64, Refusal> {
        self.need(column, "the token")?;
        self.integer(column).filter(|t| *t > 0).ok_or_else(|| Refusal::Bad("the token is not a number".into()))
    }

    /// The quantity of one lot. A file that leaves it empty means 1.
    pub fn lot(&self, column: Column) -> Result<i64, Refusal> {
        match self.text(column) {
            None => Ok(1),
            Some(_) => self
                .integer(column)
                .filter(|l| *l > 0)
                .ok_or_else(|| Refusal::Bad("the lot size is not a number".into())),
        }
    }

    pub fn date(&self, column: Column, what: &str) -> Result<Date, Refusal> {
        date(self.need(column, what)?).ok_or_else(|| Refusal::Bad(format!("{what} is not a date")))
    }

    /// A moment given as seconds since 1 January of `year`. Exchanges write India time as if it were UTC, so the date
    /// is the one in UTC.
    pub fn date_from_seconds(&self, column: Column, year: i16, what: &str) -> Result<Date, Refusal> {
        self.need(column, what)?;
        self.integer(column)
            .filter(|s| *s > 0)
            .and_then(|s| Span::new().try_days(s / SECONDS_OF_A_DAY).ok())
            .and_then(|days| jiff::civil::date(year, 1, 1).checked_add(days).ok())
            .ok_or_else(|| Refusal::Bad(format!("{what} is not a date")))
    }
}

/// Most files are in UTF-8. A line that is not comes from a program that writes one byte for each character, and a space
/// that does not break is a space. Every line ends in one character, because the CSV reader counts lines wrongly otherwise.
pub fn text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix("\u{feff}".as_bytes()).unwrap_or(bytes);
    let mut out = String::with_capacity(bytes.len());
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        match std::str::from_utf8(line) {
            Ok(line) => out.push_str(line),
            Err(_) => out.extend(line.iter().map(|b| char::from(*b))),
        }
    }
    out.replace('\u{a0}', " ").replace("\r\n", "\n")
}

pub fn decimal(text: &str) -> Option<Decimal> {
    Decimal::from_str(text).or_else(|_| Decimal::from_scientific(text)).ok()
}

/// Every way in which the exchanges write a date in full.
pub fn date(text: &str) -> Option<Date> {
    const FORMS: [&str; 6] = ["%Y-%m-%d", "%d-%b-%Y", "%d-%m-%Y", "%d%m%Y", "%d %b %Y", "%d/%m/%Y"];
    // %Y reads 26 as a year too
    FORMS.iter().find_map(|form| Date::strptime(form, text).ok()).filter(|d| d.year() >= 1900)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date as day;
    use rust_decimal::dec;

    use super::*;

    #[test]
    fn dates_are_read_in_every_form_the_exchanges_use() {
        for text in ["2026-12-31", "31-DEC-2026", "31-Dec-2026", "31-12-2026", "31122026", "31 Dec 2026", "31/12/2026"]
        {
            assert_eq!(date(text), Some(day(2026, 12, 31)), "{text}");
        }
        for bad in ["", "31-02-2026", "31-12-26", "2026", "tomorrow"] {
            assert_eq!(date(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_line_in_an_old_character_set_does_not_lose_its_names() {
        assert_eq!(text(b"\xef\xbb\xbfACME\xa0,1\nCAF\xc9,2\n"), "ACME ,1\nCAF\u{c9},2\n");
        assert_eq!(text("\u{feff}ACME\u{a0},1\nCAF\u{c9},2\n".as_bytes()), "ACME ,1\nCAF\u{c9},2\n");
    }

    #[test]
    fn numbers_are_exact() {
        assert_eq!(decimal("1.000000E+12"), Some(dec!(1000000000000)));
        assert_eq!(decimal("0.0025"), Some(dec!(0.0025)));
        assert_eq!(decimal("1,000"), None);
    }

    #[test]
    fn every_line_is_counted_once_and_a_fault_names_its_first_line() {
        let table = Table::named(b"\xef\xbb\xbfa,b\n1,x\n,y\n3\n,z\n").unwrap();
        let (a, b) = (table.column("A").unwrap(), table.optional("b"));
        assert!(table.column("c").is_err());
        let lines = table.read(|row| {
            row.need(a, "the number")?;
            row.text(b).map(String::from).ok_or_else(|| Refusal::LeftOut("no letter".into()))
        });
        assert_eq!((lines.good.len(), lines.left_out.total(), lines.bad.total(), lines.total()), (1, 1, 2, 4));
        let (reason, count) = lines.bad.reasons().next().unwrap();
        assert_eq!((reason, count.lines, count.first_line), ("the number is missing", 2, 3));
    }

    #[test]
    fn a_comma_too_many_in_a_list_that_people_write_is_a_fault() {
        let read = |table: Table| {
            let b = table.column("b").unwrap();
            table.read(|row| Ok(row.text(b).map(String::from)))
        };
        let text = b"a,b\n1,\"5,00,000\"\n1,2, ,\n1,5,00,000\n";
        let by_hand = read(Table::by_hand(text).unwrap());
        assert_eq!(by_hand.good, [Some("5,00,000".to_string()), Some("2".to_string())]);
        let (reason, count) = by_hand.bad.reasons().next().unwrap();
        assert!(reason.contains("needs quotation marks"), "{reason}");
        assert_eq!((count.lines, count.first_line), (1, 4));
        assert_eq!(read(Table::named(text).unwrap()).good.len(), 3);
    }

    #[test]
    fn an_empty_file_is_a_problem() {
        assert!(matches!(Table::named(b" \n "), Err(FileProblem::Empty)));
    }
}
