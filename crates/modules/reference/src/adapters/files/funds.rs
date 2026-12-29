//! The desk's list of what the clients have with the broker on a day.

use rust_decimal::{Decimal, dec};

use super::table::{Column, Row, Table};
use super::{FileProblem, Lines, Refusal};
use crate::domain::funds::{ClientFunds, FundsLine};

pub fn funds(bytes: &[u8]) -> Result<Lines<FundsLine>, FileProblem> {
    let t = Table::by_hand(bytes)?;
    let (code, ledger, ad_hoc) = (t.column("code")?, t.column("ledger")?, t.column("ad_hoc")?);
    let mut lines = t.read(|row| {
        let client = row.need(code, "the code")?.to_uppercase();
        row.need(ledger, "the ledger balance")?;
        let ledger = amount(row, ledger, "the ledger balance")?;
        Ok(FundsLine { client, funds: ClientFunds { ledger, ad_hoc: amount(row, ad_hoc, "the ad hoc amount")? } })
    });
    lines.refuse_repeats("the client stands on an earlier line too", |l| Some(l.client.clone()));
    Ok(lines)
}

/// More rupees than any client has. The database holds a little more.
const LARGEST: Decimal = dec!(1_000_000_000_000_000);

/// An empty field is zero. One that is no number is a fault and never zero.
fn amount(row: &Row, column: Column, what: &str) -> Result<Decimal, Refusal> {
    match row.text(column) {
        None => Ok(Decimal::ZERO),
        Some(_) => match row.decimal(column) {
            None => Err(Refusal::Bad(format!("{what} is not a number"))),
            Some(amount) if amount.abs() > LARGEST => Err(Refusal::Bad(format!("{what} is too large"))),
            Some(amount) => Ok(amount),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r1_funds_are_the_ledger_balance_and_the_ad_hoc_amount() {
        let text = "code,ledger,ad_hoc\nc1,100000.50,25000\nC2,-5000,\nC3,,1\nC4,1 lakh,\nC1,5,\nC5,1E16,\n";
        let lines = funds(text.as_bytes()).unwrap();
        let totals: Vec<_> = lines.good.iter().map(|l| (l.client.as_str(), l.funds.total())).collect();
        assert_eq!(totals, [("C1", dec!(125000.50)), ("C2", dec!(-5000))]);
        let reasons: Vec<&str> = lines.bad.reasons().map(|(r, _)| r).collect();
        assert_eq!(
            reasons,
            [
                "the client stands on an earlier line too",
                "the ledger balance is missing",
                "the ledger balance is not a number",
                "the ledger balance is too large"
            ]
        );
    }

    #[test]
    fn the_template_for_the_desk_can_be_loaded() {
        let template = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/templates/funds.csv"));
        let lines = funds(template).unwrap();
        assert_eq!((lines.good.len(), lines.bad.total()), (2, 0));
    }
}
