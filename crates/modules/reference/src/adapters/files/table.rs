//! Reading a CSV file by its column names, so that a file with its columns in another order still reads.

use std::borrow::Cow;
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

    pub fn unnamed(bytes: &[u8]) -> Result<Self, FileProblem> {
        let text = match String::from_utf8_lossy(bytes) {
            Cow::Borrowed(t) => t.trim_start_matches('\u{feff}').to_string(),
            Cow::Owned(t) => t,
        };
        if text.trim().is_empty() { Err(FileProblem::Empty) } else { Ok(Self { text, names: None }) }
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
                    out.add(line, read(&Row(&record)));
                }
                Err(_) => out.add(line, Err(Refusal::Bad("the line is not in the CSV format".into()))),
            }
        }
    }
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

pub fn decimal(text: &str) -> Option<Decimal> {
    Decimal::from_str(text).or_else(|_| Decimal::from_scientific(text)).ok()
}

/// Every way in which the exchanges write a date in full.
pub fn date(text: &str) -> Option<Date> {
    const FORMS: [&str; 6] = ["%Y-%m-%d", "%d-%b-%Y", "%d-%m-%Y", "%d%m%Y", "%d %b %Y", "%d/%m/%Y"];
    FORMS.iter().find_map(|form| Date::strptime(form, text).ok())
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
        for bad in ["", "31-02-2026", "2026", "tomorrow"] {
            assert_eq!(date(bad), None, "{bad}");
        }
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
    fn an_empty_file_is_a_problem() {
        assert!(matches!(Table::named(b" \n "), Err(FileProblem::Empty)));
    }
}
