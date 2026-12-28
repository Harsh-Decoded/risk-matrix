//! MCX's contract file, `MCXScrips.bcp`: no column names, more than a hundred fields in fixed places. What each field
//! means was worked out by comparing the file with MCX's closing prices of the same day.

use rust_decimal::{Decimal, dec};

use super::nse::side;
use super::table::{Column, Table};
use super::{FileProblem, Lines, Refusal, bad};
use crate::domain::contract::{ContractLine, Identity, Terms, UnderlyingKind, UnderlyingName};

const TOKEN: Column = Column::number(6);
const SYMBOL: Column = Column::number(7);
/// In trading units, such as 100 barrels.
const LOT: Column = Column::number(21);
const NAME: Column = Column::number(40);
const KIND: Column = Column::number(54);
const EXPIRY: Column = Column::number(55);
const STRIKE: Column = Column::number(56);
const SIDE: Column = Column::number(57);
/// The quantity a price is for, such as 10 for a price per 10 grams.
const PRICE_QUANTITY: Column = Column::number(63);
/// How many price units make a trading unit, such as 1000 grams for a kilogram.
const UNITS: Column = Column::number(78);
const FIELDS: usize = 78;

const PAISE: Decimal = dec!(100);

/// Quantities are lots, so a lot is 1 and the multiplier carries its size: for GOLD 1000 g ÷ 10 g × 1 kg = 100.
pub fn contracts(bytes: &[u8]) -> Result<Lines<ContractLine>, FileProblem> {
    let t = Table::unnamed(bytes)?;
    Ok(t.read(|row| {
        if row.fields() < FIELDS {
            return bad("the line is too short");
        }
        let (is_option, kind) = match row.need(KIND, "the kind of contract")? {
            "FUTCOM" => (false, UnderlyingKind::Commodity),
            "FUTIDX" => (false, UnderlyingKind::Index),
            "OPTFUT" | "OPTCOM" => (true, UnderlyingKind::Commodity),
            "OPTIDX" => (true, UnderlyingKind::Index),
            "COM" => return Err(Refusal::LeftOut("a spot price, not a contract".into())),
            _ => return bad("the kind of contract is not known"),
        };
        let symbol = row.need(SYMBOL, "the symbol")?.to_string();
        let expiry = row.date_from_seconds(EXPIRY, 1970, "the expiry")?;
        let (Some(lot), Some(units), Some(price_quantity)) =
            (row.above_zero(LOT), row.above_zero(UNITS), row.above_zero(PRICE_QUANTITY))
        else {
            return bad("the size of a lot is missing");
        };
        let underlying = UnderlyingName::Other { kind, symbol: symbol.clone() };
        let identity = if is_option {
            let Some(strike) = row.above_zero(STRIKE) else { return bad("the strike is missing") };
            Identity::Option { symbol, expiry, strike: strike / PAISE, side: side(row, SIDE)? }
        } else {
            Identity::Future { symbol, expiry }
        };
        Ok(ContractLine {
            identity,
            terms: Terms {
                token: row.token(TOKEN)?,
                name: row.text(NAME).map(String::from),
                lot_size: 1,
                multiplier: (units / price_quantity * lot).normalize(),
                tick_size: None,
                units: lot,
                asset_code: None,
            },
            underlying,
        })
    }))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::domain::contract::Side;

    /// A line with only the fields that are read.
    fn line(fields: &[(usize, &str)]) -> String {
        let mut out = vec![""; 118];
        for (at, value) in fields {
            out[at - 1] = value;
        }
        out.join(",")
    }

    const GOLD: [(usize, &str); 7] = [
        (6, "560178"),
        (7, "GOLD         "),
        (21, "1"),
        (40, "GOLD 995   "),
        (55, "1798761599"),
        (63, "10"),
        (78, "1000.0000"),
    ];

    #[test]
    fn a_gold_option_moves_a_hundred_rupees_for_each_rupee_of_its_price() {
        let option = line(&[&GOLD[..], &[(54, "OPTFUT"), (56, "15500000"), (57, "PE")]].concat());
        let lines = contracts(option.as_bytes()).unwrap();
        let expected = Identity::Option {
            symbol: "GOLD".into(),
            expiry: date(2026, 12, 31),
            strike: dec!(155000),
            side: Side::Put,
        };
        assert_eq!(lines.good[0].identity, expected);
        assert_eq!((lines.good[0].terms.lot_size, lines.good[0].terms.multiplier), (1, dec!(100)));
    }

    #[test]
    fn a_crude_oil_future_covers_a_hundred_barrels() {
        let future =
            line(&[(6, "1"), (7, "CRUDEOIL"), (21, "100"), (54, "FUTCOM"), (55, "1798761599"), (63, "1"), (78, "1")]);
        let lines = contracts(future.as_bytes()).unwrap();
        assert_eq!((lines.good[0].terms.multiplier, lines.good[0].terms.units), (dec!(100), dec!(100)));
        assert_eq!(
            lines.good[0].underlying,
            UnderlyingName::Other { kind: UnderlyingKind::Commodity, symbol: "CRUDEOIL".into() }
        );
    }

    #[test]
    fn spot_lines_are_left_out_and_short_lines_are_bad() {
        let spot = line(&[&GOLD[..], &[(54, "COM")]].concat());
        let lines = contracts(format!("{spot}\nshort,line\n").as_bytes()).unwrap();
        assert_eq!((lines.good.len(), lines.left_out.total(), lines.bad.total()), (0, 1, 1));
    }

    #[test]
    fn a_contract_without_the_size_of_its_lot_is_not_guessed() {
        let future = line(&[(6, "1"), (7, "X"), (54, "FUTCOM"), (55, "1798761599")]);
        assert_eq!(
            contracts(future.as_bytes()).unwrap().bad.reasons().next().unwrap().0,
            "the size of a lot is missing"
        );
    }
}
