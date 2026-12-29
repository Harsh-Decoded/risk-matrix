//! The desk's limits on index options, and the clearing corporation's file of volatilities.

use std::collections::HashSet;

use reference::files::table::{Column, Table};
use reference::files::{FileProblem, Lines, Refusal};

use crate::domain::index_options::limits::IndexLimitLine;

/// The desk's list. It counts as one line: without one of its limits a position could be larger than the desk wants. It
/// can be empty.
pub fn index_limits(bytes: &[u8]) -> Result<Lines<Vec<IndexLimitLine>>, FileProblem> {
    let t = Table::named(bytes)?;
    let mut columns = Vec::new();
    for name in ["client", "broker_account", "index"].into_iter().chain(IndexLimitLine::FIELDS) {
        columns.push((name, t.column(name)?));
    }
    let mut seen = HashSet::new();
    let lines = t.read(|row| {
        let field = |name: &str| columns.iter().find(|(n, _)| *n == name).and_then(|(_, column)| row.text(*column));
        let line = IndexLimitLine::read(field).map_err(|f| Refusal::Bad(format!("{}: {}", f.field, f.reason)))?;
        if !seen.insert((line.scope.clone(), line.index.clone())) {
            return Err(Refusal::Bad("an earlier line is for the same".into()));
        }
        Ok(line)
    });
    if let Some((reason, at)) = lines.bad.reasons().next() {
        return Err(FileProblem::Unreadable(format!("line {}: {reason}", at.first_line)));
    }
    let mut out = Lines::default();
    out.add(1, Ok(lines.good));
    Ok(out)
}

/// `FOVOLT`: the volatility of every underlying at the end of a day, by its symbol. 0.12 is 12 % a year.
pub fn volatility(bytes: &[u8]) -> Result<Lines<(String, f64)>, FileProblem> {
    // The column that counts has a formula for a name. It is the last one, after both volatilities that it is the
    // higher one of
    const PER_YEAR: Column = Column::number(16);
    const HIGHEST: f64 = 5.0;
    let t = Table::named(bytes)?;
    let symbol = t.column("Symbol")?;
    let mut seen = HashSet::new();
    Ok(t.read(|row| {
        let symbol = row.need(symbol, "the symbol")?.to_uppercase();
        let per_year = row.text(PER_YEAR).and_then(|v| v.parse::<f64>().ok()).filter(|v| *v > 0.0 && *v <= HIGHEST);
        let per_year = per_year.ok_or_else(|| Refusal::Bad("the volatility is not a number that can be".into()))?;
        if !seen.insert(symbol.clone()) {
            return Err(Refusal::Bad("an earlier line has the same symbol".into()));
        }
        Ok((symbol, per_year))
    }))
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;
    use crate::domain::limit::Scope;

    const NAMES: &str =
        "client,broker_account,index,net_crore,gross_crore,end_of_day_net_crore,end_of_day_gross_crore\n";

    #[test]
    fn e2_one_bad_line_stops_the_whole_list() {
        let read = |lines: &str| index_limits(format!("{NAMES}{lines}").as_bytes());
        let good = read("c1,,nifty,3000,,1000,\n,,,,8000,,\n").unwrap().good.concat();
        assert_eq!((good.len(), &good[0].scope), (2, &Scope::Client("C1".into())));
        assert_eq!(good[0].crores, [Some(dec!(3000)), None, Some(dec!(1000)), None]);
        assert_eq!(read("").unwrap().good, [vec![]], "the desk can take back all of them");
        for (lines, reason) in [
            ("c1,,,3000,,,\nC1,,,2000,,,\n", "line 3: an earlier line is for the same"),
            ("c1,b1,,3000,,,\n", "line 2: broker_account: a line is for a client or for a broker account"),
            (",,,6000,,,\n", "line 2: net_crore: it is more than the 5000 that the exchanges allow"),
        ] {
            let problem = read(lines).unwrap_err().to_string();
            assert!(problem.contains(reason), "{problem}");
        }
    }

    #[test]
    fn the_template_for_the_desk_can_be_loaded() {
        let template = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/templates/index-limits.csv"));
        assert_eq!(index_limits(template).unwrap().good.concat().len(), 3);
    }

    #[test]
    fn r25_the_higher_volatility_of_index_and_future_counts() {
        let names = "Date, Symbol, Close (A), Before (B), C = LN(A/B), D, E, F = E*sqrt(365), G, H, I = LN(G/H), J, \
                     K, L = K*sqrt(365), M = Max (E or K), Applicable Annualised Volatility (N) = Max (F or L)\n";
        let line = |symbol: &str, n: &str| {
            format!("28-Dec-26,{symbol},1,1,0,0.01,0.01, 0.18,1,1,0,0.01,0.01, 0.19, 0.0099, {n}\n")
        };
        let text = format!("{names}{}{}{}", line("NIFTY", " 0.19000000"), line("SENSEX", "x"), line("NIFTY", "0.2"));
        let lines = volatility(text.as_bytes()).unwrap();
        assert_eq!(lines.good, [("NIFTY".to_string(), 0.19)]);
        assert_eq!(lines.bad.total(), 2);
    }
}
