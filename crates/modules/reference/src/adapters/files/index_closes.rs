//! Closing values of indices: NSE's daily list and MCX's.

use kernel::Exchange;

use super::table::Table;
use super::{FileProblem, Lines, bad};
use crate::domain::closing::IndexLine;

pub fn index_closes(bytes: &[u8], exchange: Exchange) -> Result<Lines<IndexLine>, FileProblem> {
    let t = Table::named(bytes)?;
    let (name, date) = (t.column("Index Name")?, t.column("Index Date")?);
    let close = match exchange {
        Exchange::Mcx => t.column("Closing Value")?,
        Exchange::Nse | Exchange::Bse => t.column("Closing Index Value")?,
    };
    let mut lines = t.read(|row| {
        let name = row.need(name, "the name of the index")?.to_string();
        let date = row.date(date, "the date")?;
        // an index without a value has a dash
        match row.above_zero(close) {
            Some(close) => Ok(IndexLine { date, name, close }),
            None => bad("the closing value is missing"),
        }
    });
    lines.refuse_repeats("the index stands on an earlier line too", |l| Some(l.name.clone()));
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::dec;

    use super::*;

    #[test]
    fn nse_and_mcx_values_are_read_and_a_dash_is_not_a_value() {
        let nse = "Index Name,Index Date,Open Index Value,High Index Value,Low Index Value,Closing Index Value\n\
                   Nifty 50,23-10-2026,22742.2,22787.25,22372,22600.0\n\
                   Nifty New,23-10-2026,-,-,-,-\n";
        let lines = index_closes(nse.as_bytes(), Exchange::Nse).unwrap();
        assert_eq!(lines.good, [IndexLine { date: date(2026, 10, 23), name: "Nifty 50".into(), close: dec!(22600) }]);
        assert_eq!(lines.bad.total(), 1);

        let mcx = "Index Name,Index Date,Open Value,High Value,Low Value,Closing Value,Previous Close Value\n\
                   MCXBULLDEX,23102026,1,1,1,30123.45,1\n";
        let lines = index_closes(mcx.as_bytes(), Exchange::Mcx).unwrap();
        assert_eq!((lines.good[0].date, lines.good[0].close), (date(2026, 10, 23), dec!(30123.45)));
    }
}
