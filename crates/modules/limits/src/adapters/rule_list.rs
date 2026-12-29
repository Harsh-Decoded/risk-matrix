//! The desk's list of rules as a CSV file.

use std::collections::HashSet;

use reference::files::table::Table;
use reference::files::{FileProblem, Lines, Refusal};

use super::whole_list::whole;
use crate::domain::rule::line::RuleLine;

/// It counts as one line: nobody would notice that a rule is not there.
pub fn read(bytes: &[u8]) -> Result<Lines<Vec<RuleLine>>, FileProblem> {
    let t = Table::by_hand(bytes)?;
    let mut columns = Vec::new();
    for name in RuleLine::FIELDS {
        columns.push((name, t.column(name)?));
    }
    let mut seen = HashSet::new();
    whole(t.read(|row| {
        let field = |name: &str| columns.iter().find(|(n, _)| *n == name).and_then(|(_, column)| row.text(*column));
        let line = RuleLine::read(field).map_err(|f| Refusal::Bad(format!("{}: {}", f.field, f.reason)))?;
        if !seen.insert(line.name.to_lowercase()) {
            return Err(Refusal::Bad("an earlier line has the same name".into()));
        }
        Ok(line)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: &str = "name,figure,condition,severity,clients,broker_accounts,underlyings,message\n";

    #[test]
    fn e2_one_bad_line_stops_the_whole_list() {
        let read = |lines: &str| read(format!("{NAMES}{lines}").as_bytes());
        let good = read("Loss,mtm,\"< -5,00,000\",breach,c2 c1,,,Call\nDelta,underlying_delta,> 5000,,,,nifty,\n");
        let good = good.unwrap().good.concat();
        let conditions: Vec<String> = good.iter().map(|l| l.condition.to_string()).collect();
        assert_eq!(conditions, ["< -500000", "> 5000"]);
        assert_eq!((good[0].clients.concat(), good[1].underlyings.concat()), ("C1C2".into(), "NIFTY".into()));
        assert_eq!(read("").unwrap().good, [vec![]], "the desk can take back all of them");
        for (lines, reason) in [
            ("Loss,mtm,< 0,,,,,\nLOSS,mtm,< 1,,,,,\n", "line 3: an earlier line has the same name"),
            ("Loss,mtm,0,,,,,\n", "line 2: condition: write it like"),
            ("Loss,mtm,< 0,,,,,Call, then wait\n", "line 2: it has more fields than"),
        ] {
            let problem = read(lines).unwrap_err().to_string();
            assert!(problem.contains(reason), "{problem}");
        }
    }

    #[test]
    fn the_template_for_the_desk_can_be_loaded() {
        let template = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/templates/rules.csv"));
        assert_eq!(read(template).unwrap().good.concat().len(), 5);
    }
}
