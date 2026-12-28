//! Which fields of a line hold a value, and how the value is written there.

use std::fmt;
use std::str::FromStr;

use jiff::Span;
use jiff::civil::{Date, Time};
use jiff::fmt::strtime::{self, BrokenDownTime};
use rust_decimal::Decimal;

/// The columns of a value. The first one that is not empty counts, because some files keep the buyer and the seller in
/// different columns. A value can also be spread over several columns, such as a date and a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Columns {
    choices: Vec<Vec<usize>>,
    /// The value ends where this begins.
    before: Option<String>,
}

impl FromStr for Columns {
    type Err = String;

    /// `3`, `31 or 32`, `12 + 13`, `1 before _`. The first column is 1.
    fn from_str(text: &str) -> Result<Self, String> {
        let (text, before) = match text.split_once(" before ") {
            Some((text, before)) if !before.trim().is_empty() => (text, Some(before.trim().to_string())),
            _ => (text, None),
        };
        let column = |t: &str| match t.trim().parse::<usize>() {
            Ok(n) if n > 0 => Ok(n - 1),
            _ => Err(format!("{:?} is not the number of a column", t.trim())),
        };
        let joined = |t: &str| t.split('+').map(column).collect::<Result<Vec<_>, _>>();
        Ok(Self { choices: text.split(" or ").map(joined).collect::<Result<_, _>>()?, before })
    }
}

impl Columns {
    pub fn read(&self, fields: &[&str]) -> Option<String> {
        self.choices.iter().find_map(|joined| {
            let parts: Vec<&str> = joined.iter().filter_map(|at| fields.get(*at)).map(|f| f.trim()).collect();
            let text = parts.join(" ");
            let end = self.before.as_ref().and_then(|b| text.find(b.as_str())).unwrap_or(text.len());
            let text = text[..end].trim();
            (!text.is_empty()).then(|| text.to_string())
        })
    }

    /// The highest column that is needed, counted from 1.
    pub fn last(&self) -> usize {
        self.choices.iter().flatten().max().map_or(0, |at| at + 1)
    }
}

const FIRST_YEAR: i16 = 1900;

/// How a file writes a date or a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeForm {
    /// Such as `%d %b %Y %H:%M:%S`.
    Text(String),
    /// Seconds since 1 January of this year. Exchanges count them in India time.
    Seconds(i16),
}

impl FromStr for TimeForm {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let text = text.trim();
        if let Some(year) = text.strip_prefix("seconds since ") {
            return match year.trim().parse() {
                Ok(year @ FIRST_YEAR..=2100) => Ok(Self::Seconds(year)),
                _ => Err(format!("{year:?} is not a year")),
            };
        }
        // a form that cannot write a date cannot read one either
        let probe = Date::constant(2026, 12, 29).at(13, 5, 9, 0);
        match strtime::format(text, probe) {
            Ok(written) if text.contains('%') && strtime::parse(text, &written).is_ok() => Ok(Self::Text(text.into())),
            _ => Err(format!("{text:?} is not a way to write a date or a time")),
        }
    }
}

impl TimeForm {
    /// The date and the time in `text`, each if it is there.
    fn parts(&self, text: &str) -> Option<(Option<Date>, Option<Time>)> {
        match self {
            Self::Text(form) => {
                let read: BrokenDownTime = strtime::parse(form, text).ok()?;
                // %Y reads 26 as a year too, and another form may know better
                if read.year().is_some_and(|y| y < FIRST_YEAR) {
                    return None;
                }
                let has_time = read.hour().is_some();
                Some((read.to_date().ok(), if has_time { read.to_time().ok() } else { None }))
            }
            Self::Seconds(year) => {
                let seconds: i64 = text.parse().ok().filter(|s| *s > 0)?;
                let at = Date::new(*year, 1, 1).ok()?.at(0, 0, 0, 0);
                let at = at.checked_add(Span::new().try_seconds(seconds).ok()?).ok()?;
                Some((Some(at.date()), Some(at.time())))
            }
        }
    }
}

/// The columns of a date or a time, and the ways it can be written there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct When {
    pub columns: Columns,
    forms: Vec<TimeForm>,
}

impl FromStr for When {
    type Err = String;

    /// `5 as %d%b%Y` or `10 + 11 as %d/%m/%Y %H:%M:%S or %d-%m-%Y %H:%M:%S`.
    fn from_str(text: &str) -> Result<Self, String> {
        let (columns, forms) =
            text.split_once(" as ").ok_or("the way it is written is missing, such as 5 as %d%b%Y")?;
        Ok(Self { columns: columns.parse()?, forms: forms.split(" or ").map(str::parse).collect::<Result<_, _>>()? })
    }
}

impl When {
    /// The date and the time, each if it is there. Neither, when no form fits.
    pub fn read(&self, fields: &[&str]) -> (Option<Date>, Option<Time>) {
        let Some(text) = self.columns.read(fields) else { return (None, None) };
        self.forms.iter().find_map(|form| form.parts(&text)).unwrap_or_default()
    }
}

/// A price, and what it is divided by to give rupees: 100 when the file writes paise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Amount {
    pub columns: Columns,
    pub divisor: Decimal,
}

impl FromStr for Amount {
    type Err = String;

    /// `10` or `10 / 100`.
    fn from_str(text: &str) -> Result<Self, String> {
        let (columns, divisor) = text.split_once('/').unwrap_or((text, "1"));
        let divisor = number(divisor.trim()).filter(|d| *d > Decimal::ZERO);
        Ok(Self { columns: columns.parse()?, divisor: divisor.ok_or("a price can be divided by a number only")? })
    }
}

impl Amount {
    pub fn read(&self, fields: &[&str]) -> Result<Option<Decimal>, NotANumber> {
        let Some(text) = self.columns.read(fields) else { return Ok(None) };
        number(&text).map(|n| Some(n / self.divisor)).ok_or(NotANumber)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct NotANumber;

impl fmt::Display for NotANumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("is not a number")
    }
}

/// Files write numbers with and without commas between the thousands, and very large ones as 1.2E+07.
pub fn number(text: &str) -> Option<Decimal> {
    let plain = text.replace(',', "");
    Decimal::from_str(&plain).or_else(|_| Decimal::from_scientific(&plain)).ok()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::dec;

    use super::*;

    const FIELDS: [&str; 5] = ["7", " ", "B2", "29 Dec 2026", "09:15:01"];

    #[test]
    fn the_first_column_that_is_not_empty_counts_and_columns_can_be_joined() {
        let read = |text: &str| text.parse::<Columns>().unwrap().read(&FIELDS);
        assert_eq!(read("1").as_deref(), Some("7"));
        assert_eq!(read("2 or 3").as_deref(), Some("B2"));
        assert_eq!(read("4 + 5").as_deref(), Some("29 Dec 2026 09:15:01"));
        assert_eq!((read("2"), read("9")), (None, None));
        for bad in ["", "0", "one", "1,2", "1 or"] {
            assert!(bad.parse::<Columns>().is_err(), "{bad}");
        }
    }

    #[test]
    fn a_value_can_end_before_a_sign() {
        let read = |text: &str, field: &str| text.parse::<Columns>().unwrap().read(&[field]);
        assert_eq!(read("1 before _", "4711_2").as_deref(), Some("4711"));
        assert_eq!(read("1 before _", "4711").as_deref(), Some("4711"));
        assert_eq!(read("1 before _", "_2"), None);
    }

    #[test]
    fn a_date_and_a_time_are_read_as_text_or_as_seconds() {
        let (day, time) = (date(2026, 12, 29), Time::constant(9, 15, 1, 0));
        let read = |forms: &str, text: &str| format!("1 as {forms}").parse::<When>().unwrap().read(&[text]);
        assert_eq!(read("%d %b %Y %H:%M:%S", "29 DEC 2026 09:15:01"), (Some(day), Some(time)));
        assert_eq!(read("%d%b%Y or %d-%b-%y", "29-Dec-26"), (Some(day), None));
        assert_eq!(read("%H:%M:%S", "09:15:01"), (None, Some(time)));
        assert_eq!(read("%I:%M:%S %p", "09:15:01 AM"), (None, Some(time)));
        assert_eq!(read("seconds since 1980", "1483002901"), (Some(day), Some(time)));
        assert_eq!(read("%H:%M:%S", "later"), (None, None));
        for bad in ["1", "1 as", "1 as dd/MM/yyyy", "1 as %Q", "1 as seconds since then", "x as %H"] {
            assert!(bad.parse::<When>().is_err(), "{bad}");
        }
    }

    #[test]
    fn a_price_can_be_in_paise() {
        let amount: Amount = "1 / 100".parse().unwrap();
        assert_eq!(amount.read(&["1,23,455"]), Ok(Some(dec!(1234.55))));
        assert_eq!((amount.read(&["-"]), amount.read(&[""])), (Err(NotANumber), Ok(None)));
        assert!("1 / 0".parse::<Amount>().is_err());
    }
}
