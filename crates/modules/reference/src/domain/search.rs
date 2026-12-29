//! What somebody types to find contracts: `NIFTY 23 NOV call 25000`, `INE000A01010`, `500001`.

use rust_decimal::Decimal;

use super::contract::Side;

/// Every part narrows the search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContractSearch {
    /// In capitals. Each is the beginning of the symbol or the ISIN, or a part of the name.
    pub words: Vec<String>,
    /// Each is the strike or the token.
    pub numbers: Vec<Decimal>,
    pub day: Option<i8>,
    pub month: Option<i8>,
    pub year: Option<i16>,
    /// A future, or an option with this side.
    pub only: Option<Only>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Only {
    Futures,
    Options,
    Side(Side),
}

const MONTHS: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];

impl ContractSearch {
    /// The first word names the contract, so there `MAR` is the beginning of a symbol and not a month.
    pub fn read(text: &str) -> Self {
        let mut out = Self::default();
        let text = text.to_uppercase();
        for (at, word) in text.split_whitespace().enumerate() {
            let is_first = at == 0;
            if !(out.takes_date(word, is_first) || out.takes_number(word) || (!is_first && out.takes_kind(word))) {
                out.words.push(word.into());
            }
        }
        out
    }

    /// `23NOV`, `23NOV26`, `23NOV2026`, `23-11-2026` and `2026-11-23`; after the first word also `NOV` and `NOV26`.
    fn takes_date(&mut self, word: &str, is_first: bool) -> bool {
        let found = in_figures(word).or_else(|| with_month(word)).filter(|(day, ..)| day.is_some() || !is_first);
        let Some((day, month, year)) = found else { return false };
        // `23 NOV` comes as two words, and the first was taken for a number
        if day.is_none() && self.day.is_none() {
            let is_day = |n: &Decimal| n.is_integer() && (Decimal::ONE..=Decimal::from(31)).contains(n);
            if let Some(number) = self.numbers.pop_if(|n| is_day(n)) {
                self.day = i8::try_from(number).ok();
            }
        }
        (self.day, self.month, self.year) = (day.or(self.day), Some(month), year.or(self.year));
        true
    }

    fn takes_number(&mut self, word: &str) -> bool {
        let is_number = word.chars().all(|c| c.is_ascii_digit() || c == '.');
        let number: Option<Decimal> = is_number.then(|| word.parse().ok()).flatten();
        self.numbers.extend(number);
        number.is_some()
    }

    fn takes_kind(&mut self, word: &str) -> bool {
        let only = match word {
            "CE" | "CALL" | "CALLS" => Only::Side(Side::Call),
            "PE" | "PUT" | "PUTS" => Only::Side(Side::Put),
            "FUT" | "FUTURE" | "FUTURES" => Only::Futures,
            "OPT" | "OPTION" | "OPTIONS" => Only::Options,
            _ => return false,
        };
        self.only = Some(only);
        true
    }
}

type Expiry = (Option<i8>, i8, Option<i16>);

fn in_figures(word: &str) -> Option<Expiry> {
    let parts: Vec<&str> = word.split(['-', '/']).collect();
    let [first, month, last] = parts[..] else { return None };
    let (day, year) = if first.len() == 4 { (last, first) } else { (first, last) };
    checked(day, month.parse().ok()?, year)
}

fn with_month(word: &str) -> Option<Expiry> {
    let (at, month) = MONTHS.iter().zip(1..).find_map(|(name, month)| Some((word.find(name)?, month)))?;
    checked(&word[..at], month, &word[at + 3..])
}

/// `None` when it is no date. Day and year can be left out.
fn checked(day: &str, month: i8, year: &str) -> Option<Expiry> {
    let day = if day.is_empty() { None } else { Some(day.parse().ok().filter(|d| (1..=31).contains(d))?) };
    let year = match (year.len(), year.parse::<i16>()) {
        (0, _) => None,
        (2, Ok(year)) => Some(2000 + year),
        (4, Ok(year)) => Some(year),
        _ => return None,
    };
    (1..=12).contains(&month).then_some((day, month, year))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> ContractSearch {
        ContractSearch::read(text)
    }

    fn words(words: &[&str]) -> ContractSearch {
        ContractSearch { words: words.iter().map(ToString::to_string).collect(), ..ContractSearch::default() }
    }

    #[test]
    fn an_option_is_found_by_symbol_expiry_side_and_strike() {
        let whole = ContractSearch {
            numbers: vec![25_000.into()],
            day: Some(23),
            month: Some(11),
            year: Some(2026),
            only: Some(Only::Side(Side::Call)),
            ..words(&["INDEX"])
        };
        assert_eq!(read("index 23nov2026 ce 25000"), whole);
        assert_eq!(read("index 25000 call 23-11-2026"), whole);
        assert_eq!(read("index 2026-11-23 call 25000"), whole);
        assert_eq!(read("index 23 nov26 call 25000"), whole);
        assert_eq!(
            read("INDEX nov fut"),
            ContractSearch { month: Some(11), only: Some(Only::Futures), ..words(&["INDEX"]) }
        );
    }

    #[test]
    fn the_first_word_names_the_contract() {
        assert_eq!(read("mar"), words(&["MAR"]));
        assert_eq!(read("ce"), words(&["CE"]));
        assert_eq!(read("ONE MARINE works"), words(&["ONE", "MARINE", "WORKS"]));
    }

    #[test]
    fn symbols_may_begin_with_figures() {
        assert_eq!(read("3one"), words(&["3ONE"]));
        assert_eq!(read("500001"), ContractSearch { numbers: vec![500_001.into()], ..ContractSearch::default() });
        assert_eq!(read("  "), ContractSearch::default());
    }

    #[test]
    fn what_is_no_date_stays_a_word() {
        for word in ["32NOV", "23NOV026", "1-13-2026", "NOVEMBERS", "É", "A-B-C"] {
            assert_eq!(read(&format!("ONE {word}")), words(&["ONE", &word.to_uppercase()]), "{word}");
        }
    }
}
