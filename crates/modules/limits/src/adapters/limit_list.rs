//! The desk's list of limits. Each line is for one client, one broker account or everyone.

use std::collections::HashSet;

use reference::files::table::Table;
use reference::files::{FileProblem, Lines, Refusal};
use rust_decimal::Decimal;

use crate::domain::limit::{Limit, Limited, Scope, USUAL_WARNING};

const COLUMNS: [(&str, Limited); 7] = [
    ("margin_used_percent", Limited::MarginUsed),
    ("loss_percent", Limited::Loss),
    ("gross_exposure", Limited::GrossExposure),
    ("net_exposure", Limited::NetExposure),
    ("position", Limited::Position),
    ("open_interest", Limited::OpenInterest),
    ("delta_open_interest", Limited::DeltaOpenInterest),
];

fn bad<T>(reason: impl Into<String>) -> Result<T, Refusal> {
    Err(Refusal::Bad(reason.into()))
}

/// Every line gives all limits that it sets.
pub fn read(bytes: &[u8]) -> Result<Lines<Vec<Limit>>, FileProblem> {
    let t = Table::named(bytes)?;
    let (client, account, segment) = (t.column("client")?, t.column("broker_account")?, t.column("segment")?);
    let warning = t.column("warn_percent")?;
    let mut columns = Vec::with_capacity(COLUMNS.len());
    for (name, limited) in COLUMNS {
        columns.push((t.column(name)?, name, limited));
    }
    let mut seen = HashSet::new();
    Ok(t.read(|row| {
        let scope = match (row.text(client), row.text(account)) {
            (Some(_), Some(_)) => return bad("it names a client and a broker account"),
            (Some(code), None) => Scope::Client(code.to_uppercase()),
            (None, Some(code)) => Scope::BrokerAccount(code.to_uppercase()),
            (None, None) => Scope::Everyone,
        };
        let segment = match row.text(segment).map(|s| s.to_uppercase().parse()) {
            Some(Err(_)) => return bad("the segment is not one of NSECM, NSEFO, NSECD, BSECM, BSEFO, MCX"),
            Some(Ok(segment)) => Some(segment),
            None => None,
        };
        let number = |column, name: &str| match row.text(column) {
            None => Ok(None),
            Some(_) => match row.decimal(column).filter(|d| *d >= Decimal::ZERO) {
                None => bad(format!("{name} is not a number of zero or more")),
                found => Ok(found),
            },
        };
        let warn_percent = number(warning, "warn_percent")?.unwrap_or(USUAL_WARNING);
        if warn_percent > Decimal::ONE_HUNDRED {
            return bad("warn_percent is more than 100");
        }
        let mut limits = Vec::new();
        for (column, name, limited) in &columns {
            let Some(amount) = number(*column, name)? else { continue };
            if segment.is_some() && !limited.is_for_segments() {
                return bad(format!("{name} cannot be limited for one segment"));
            }
            limits.push(Limit { scope: scope.clone(), segment, limited: *limited, amount, warn_percent });
        }
        if limits.is_empty() {
            return bad("it sets no limit");
        }
        if !seen.insert((scope, segment)) {
            return bad("an earlier line is for the same");
        }
        Ok(limits)
    }))
}

#[cfg(test)]
mod tests {
    use kernel::Segment;
    use rust_decimal::dec;

    use super::*;

    const NAMES: &str = "client,broker_account,segment,margin_used_percent,loss_percent,gross_exposure,net_exposure,\
                         position,open_interest,delta_open_interest,warn_percent\n";

    #[test]
    fn a_line_sets_the_limits_whose_fields_are_filled() {
        let text = format!("{NAMES},,,80,10,,,,,,\nc1,,nsefo,,5,,,1000,,,90\n,b1,,,,1E+07,,,,,0\n");
        let lines = read(text.as_bytes()).unwrap();
        let all: Vec<&Limit> = lines.good.iter().flatten().collect();
        let short = |l: &Limit| (l.scope.clone(), l.segment, l.limited, l.amount, l.warn_percent);
        let (client, fo) = (Scope::Client("C1".into()), Some(Segment::NseFo));
        assert_eq!(
            all.into_iter().map(short).collect::<Vec<_>>(),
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
        assert_eq!((lines.good.len(), lines.bad.total(), lines.bad.reasons().count()), (1, 8, 7));
    }

    #[test]
    fn the_template_for_the_desk_can_be_loaded() {
        let template = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/templates/limits.csv"));
        let lines = read(template).unwrap();
        assert_eq!((lines.good.len(), lines.bad.total()), (4, 0));
    }
}
