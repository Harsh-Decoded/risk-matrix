//! The desk's list of what others call a symbol of the exchange.

use super::table::Table;
use super::{FileProblem, Lines, bad};
use crate::adapters::database::OtherName;

pub fn other_names(bytes: &[u8]) -> Result<Lines<OtherName>, FileProblem> {
    let t = Table::by_hand(bytes)?;
    let (segment, name, symbol) = (t.column("segment")?, t.column("name")?, t.column("symbol")?);
    let mut lines = t.read(|row| {
        let Ok(segment) = row.need(segment, "the segment")?.to_uppercase().parse() else {
            return bad("the segment is not one of NSECM, NSEFO, NSECD, BSECM, BSEFO, MCX");
        };
        let name = row.need(name, "the name")?.to_uppercase();
        Ok(OtherName { segment, name, symbol: row.need(symbol, "the symbol")?.to_uppercase() })
    });
    lines.refuse_repeats("the name stands on an earlier line too", |n| Some((n.segment, n.name.clone())));
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use kernel::Segment;

    use super::*;

    #[test]
    fn a_name_leads_to_one_symbol() {
        let text = "segment,name,symbol\nBSEFO,Bkx,BANKEX\nBSEFO,BKX,SENSEX\nBSE,X,Y\nNSEFO,BKX,Z\n";
        let lines = other_names(text.as_bytes()).unwrap();
        let bankex = OtherName { segment: Segment::BseFo, name: "BKX".into(), symbol: "BANKEX".into() };
        assert_eq!((&lines.good[0], lines.good.len(), lines.bad.total()), (&bankex, 2, 2));
    }

    #[test]
    fn the_template_for_the_desk_can_be_loaded() {
        let template = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/templates/other-names.csv"));
        let lines = other_names(template).unwrap();
        assert_eq!((lines.good.len(), lines.bad.total()), (3, 0));
    }
}
