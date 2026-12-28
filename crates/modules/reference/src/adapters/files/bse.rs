//! BSE's contract files: cash and F&O.

use rust_decimal::Decimal;

use super::nse::{Derivative, side};
use super::table::Table;
use super::{FileProblem, Lines, bad};
use crate::domain::contract::{ContractLine, Identity, Terms, UnderlyingKind, UnderlyingName};

pub fn cash(bytes: &[u8]) -> Result<Lines<ContractLine>, FileProblem> {
    let t = Table::named(bytes)?;
    let (token, symbol, isin) = (t.column("FinInstrmId")?, t.column("TckrSymb")?, t.column("ISIN")?);
    let (lot, tick, name) = (t.column("NewBrdLotQty")?, t.column("TickSz")?, t.optional("FinInstrmNm"));
    Ok(t.read(|row| {
        // some symbols end with a # here and nowhere else
        let symbol = row.need(symbol, "the symbol")?.trim_end_matches('#');
        Ok(ContractLine {
            identity: Identity::Cash { symbol: symbol.into(), series: None },
            terms: Terms {
                token: row.token(token)?,
                name: row.text(name).map(String::from),
                lot_size: row.lot(lot)?,
                multiplier: Decimal::ONE,
                // already in rupees, unlike NSE's
                tick_size: row.above_zero(tick),
                units: Decimal::ONE,
                asset_code: None,
            },
            underlying: UnderlyingName::Share { isin: row.text(isin).map(String::from), symbol: symbol.into() },
        })
    }))
}

pub fn fo(bytes: &[u8]) -> Result<Lines<ContractLine>, FileProblem> {
    let t = Table::named(bytes)?;
    let c = Derivative::find(&t)?;
    let (decimals, asset_code) = (t.optional("DcmlstnPric"), t.optional("AsstCd"));
    Ok(t.read(|row| {
        let (is_option, is_index) = match row.need(c.kind, "the kind of contract")? {
            "IF" => (false, true),
            "SF" => (false, false),
            "IO" => (true, true),
            "SO" => (true, false),
            _ => return bad("the kind of contract is not known"),
        };
        // prices are whole numbers with this many decimals behind them
        let decimals = row.integer(decimals).unwrap_or(2);
        if !(0..=6).contains(&decimals) {
            return bad("the number of decimals is not usable");
        }
        let scale = Decimal::from(10_i64.pow(decimals as u32));
        let symbol = row.need(c.symbol, "the symbol")?.to_string();
        let expiry = row.date(c.expiry, "the expiry")?;
        let underlying = if is_index {
            UnderlyingName::Other { kind: UnderlyingKind::Index, symbol: symbol.clone() }
        } else {
            UnderlyingName::ShareByToken { token: row.integer(c.underlying_token), symbol: symbol.clone() }
        };
        let identity = if is_option {
            let Some(strike) = row.above_zero(c.strike) else { return bad("the strike is missing") };
            Identity::Option { symbol, expiry, strike: strike / scale, side: side(row, c.side)? }
        } else {
            Identity::Future { symbol, expiry }
        };
        Ok(ContractLine {
            identity,
            terms: Terms {
                token: row.token(c.token)?,
                name: row.text(c.name).map(String::from),
                lot_size: row.lot(c.lot)?,
                multiplier: Decimal::ONE,
                tick_size: row.above_zero(c.tick).map(|t| t / scale),
                units: Decimal::ONE,
                asset_code: row.text(asset_code).map(String::from),
            },
            underlying,
        })
    }))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::dec;

    use super::*;
    use crate::domain::contract::Side;

    #[test]
    fn a_share_loses_the_hash_and_its_tick_is_in_rupees() {
        let text = "FinInstrmId,TckrSymb,SctySrs,FinInstrmNm,ISIN,NewBrdLotQty,TickSz,Sts\n\
                    100002,ABB#,A,ABB Ltd.,INE117A01022,1,0.05,A\n";
        let lines = cash(text.as_bytes()).unwrap();
        assert_eq!(lines.good[0].identity, Identity::Cash { symbol: "ABB".into(), series: None });
        assert_eq!(lines.good[0].terms.tick_size, Some(dec!(0.05)));
    }

    #[test]
    fn a_stock_option_has_its_expiry_and_strike() {
        let text = "FinInstrmId,UndrlygFinInstrmId,FinInstrmNm,TckrSymb,XpryDt,StrkPric,OptnTp,MinLot,BidIntrvl,StockNm,DcmlstnPric,AsstCd\n\
                    1163268,533758,SO,APLAPOLLO,31-DEC-2026,192000,CE,350,5,APLAPOLLO26DEC1920CE,2,APLA\n\
                    1,2,SF,X,bad-date,0,,1,5,X,2,\n";
        let lines = fo(text.as_bytes()).unwrap();
        let expected = Identity::Option {
            symbol: "APLAPOLLO".into(),
            expiry: date(2026, 12, 31),
            strike: dec!(1920),
            side: Side::Call,
        };
        assert_eq!(lines.good[0].identity, expected);
        assert_eq!((lines.good[0].terms.lot_size, lines.good[0].terms.tick_size), (350, Some(dec!(0.05))));
        assert_eq!(lines.good[0].terms.asset_code.as_deref(), Some("APLA"));
        assert_eq!(lines.bad.reasons().next().unwrap().0, "the expiry is not a date");
    }
}
