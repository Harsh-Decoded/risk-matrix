//! The desk's list of limits as a CSV file.

use std::collections::HashSet;

use reference::files::table::Table;
use reference::files::{FileProblem, Lines, Refusal};

use crate::domain::limit::Limited;
use crate::domain::limit_line::LimitLine;

pub fn read(bytes: &[u8]) -> Result<Lines<LimitLine>, FileProblem> {
    let t = Table::by_hand(bytes)?;
    let mut columns = Vec::new();
    for name in
        ["client", "broker_account", "segment", "warn_percent"].into_iter().chain(Limited::ALL.map(Limited::field))
    {
        columns.push((name, t.column(name)?));
    }
    let mut seen = HashSet::new();
    Ok(t.read(|row| {
        let field = |name: &str| columns.iter().find(|(n, _)| *n == name).and_then(|(_, column)| row.text(*column));
        let line = LimitLine::read(field).map_err(|f| Refusal::Bad(format!("{}: {}", f.field, f.reason)))?;
        if !seen.insert((line.scope.clone(), line.segment)) {
            return Err(Refusal::Bad("an earlier line is for the same".into()));
        }
        Ok(line)
    }))
}

#[cfg(test)]
mod tests {
    use kernel::Segment;
    use rust_decimal::dec;

    use super::*;
    use crate::domain::limit::{Limit, Scope};

    const NAMES: &str = "client,broker_account,segment,margin_used_percent,loss_percent,gross_exposure,net_exposure,\
                         position,open_interest,delta_open_interest,warn_percent\n";

    #[test]
    fn a_line_sets_the_limits_whose_fields_are_filled() {
        let text = format!("{NAMES},,,80,10,,,,,,\nc1,,nsefo,,5,,,1000,,,90\n,b1,,,,1E+07,,,,,0\n");
        let lines = read(text.as_bytes()).unwrap();
        let all: Vec<Limit> = lines.good.iter().flat_map(LimitLine::limits).collect();
        let short = |l: &Limit| (l.scope.clone(), l.segment, l.limited, l.amount, l.warn_percent);
        let (client, fo) = (Scope::Client("C1".into()), Some(Segment::NseFo));
        assert_eq!(
            all.iter().map(short).collect::<Vec<_>>(),
            [
                (Scope::Everyone, None, Limited::MarginUsed, dec!(80), dec!(80)),
                (Scope::Everyone, None, Limited::Loss, dec!(10), dec!(80)),
                (client.clone(), fo, Limited::Loss, dec!(5), dec!(90)),
                (client, fo, Limited::Position, dec!(1000), dec!(90)),
                (Scope::BrokerAccount("B1".into()), None, Limited::GrossExposure, dec!(10000000), dec!(0)),
            ]
        );
    }

    #[test]
    fn e2_a_line_that_says_nothing_clear_is_bad() {
        let text = format!(
            "{NAMES}C1,B1,,80,,,,,,,\nC1,,NSE,,5,,,,,,\nC1,,,ten,,,,,,,\nC1,,,-1,,,,,,,\nC1,,NSEFO,80,,,,,,,\n\
             C1,,,,,,,,,,\nC1,,,80,,,,,,,101\nC1,,,80,,,,,,,\nC1,,,70,,,,,,,\n"
        );
        let lines = read(text.as_bytes()).unwrap();
        assert_eq!((lines.good.len(), lines.bad.total(), lines.bad.reasons().count()), (1, 8, 8));
    }

    #[test]
    fn the_template_for_the_desk_can_be_loaded() {
        let template = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/templates/limits.csv"));
        let lines = read(template).unwrap();
        assert_eq!((lines.good.len(), lines.bad.total()), (4, 0));
    }
}
