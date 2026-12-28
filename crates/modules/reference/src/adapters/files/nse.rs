//! NSE's contract files: cash, F&O and currency. Prices are whole numbers, in paise for cash and F&O.

use rust_decimal::{Decimal, dec};

use super::table::{Column, Row, Table};
use super::{FileProblem, Lines, Refusal, bad};
use crate::domain::contract::{ContractLine, Identity, Side, Terms, UnderlyingKind, UnderlyingName};

const PAISE: Decimal = dec!(100);
/// NSE counts expiry in seconds from the start of this year.
const FIRST_YEAR: i16 = 1980;

fn refuse_deleted(row: &Row, deleted: Column) -> Result<(), Refusal> {
    match row.text(deleted) {
        Some("Y") => Err(Refusal::LeftOut("marked as deleted by the exchange".into())),
        _ => Ok(()),
    }
}

pub fn cash(bytes: &[u8]) -> Result<Lines<ContractLine>, FileProblem> {
    let t = Table::named(bytes)?;
    let (token, symbol, series) = (t.column("FinInstrmId")?, t.column("TckrSymb")?, t.column("SctySrs")?);
    let (isin, lot, tick) = (t.column("ISIN")?, t.column("NewBrdLotQty")?, t.column("BidIntrvl")?);
    let (name, deleted) = (t.optional("FinInstrmNm"), t.optional("DelFlg"));
    Ok(t.read(|row| {
        refuse_deleted(row, deleted)?;
        let symbol = row.need(symbol, "the symbol")?;
        Ok(ContractLine {
            identity: Identity::Cash { symbol: symbol.into(), series: row.text(series).map(String::from) },
            terms: Terms {
                token: row.token(token)?,
                name: row.text(name).map(String::from),
                lot_size: row.lot(lot)?,
                multiplier: Decimal::ONE,
                tick_size: row.above_zero(tick).map(|t| t / PAISE),
                units: Decimal::ONE,
                asset_code: None,
            },
            underlying: UnderlyingName::Share { isin: row.text(isin).map(String::from), symbol: symbol.into() },
        })
    }))
}

/// The columns that NSE's F&O and currency files share, and BSE's F&O file too.
pub(super) struct Derivative {
    pub token: Column,
    pub kind: Column,
    pub symbol: Column,
    pub expiry: Column,
    pub strike: Column,
    pub side: Column,
    pub lot: Column,
    pub tick: Column,
    pub name: Column,
    pub underlying_token: Column,
    pub deleted: Column,
}

impl Derivative {
    pub fn find(t: &Table) -> Result<Self, FileProblem> {
        Ok(Self {
            token: t.column("FinInstrmId")?,
            kind: t.column("FinInstrmNm")?,
            symbol: t.column("TckrSymb")?,
            expiry: t.column("XpryDt")?,
            strike: t.column("StrkPric")?,
            side: t.column("OptnTp")?,
            lot: t.column("MinLot")?,
            tick: t.column("BidIntrvl")?,
            name: t.optional("StockNm"),
            underlying_token: t.optional("UndrlygFinInstrmId"),
            deleted: t.optional("DelFlg"),
        })
    }
}

pub(super) fn side(row: &Row, column: Column) -> Result<Side, Refusal> {
    match row.text(column) {
        Some("CE") => Ok(Side::Call),
        Some("PE") => Ok(Side::Put),
        _ => bad("an option is neither call nor put"),
    }
}

pub fn fo(bytes: &[u8]) -> Result<Lines<ContractLine>, FileProblem> {
    let t = Table::named(bytes)?;
    let c = Derivative::find(&t)?;
    Ok(t.read(|row| {
        refuse_deleted(row, c.deleted)?;
        let (is_option, is_index) = match row.need(c.kind, "the kind of contract")? {
            "FUTIDX" => (false, true),
            "FUTSTK" => (false, false),
            "OPTIDX" => (true, true),
            "OPTSTK" => (true, false),
            _ => return bad("the kind of contract is not known"),
        };
        let symbol = row.need(c.symbol, "the symbol")?.to_string();
        let expiry = row.date_from_seconds(c.expiry, FIRST_YEAR, "the expiry")?;
        let underlying = if is_index {
            UnderlyingName::Other { kind: UnderlyingKind::Index, symbol: symbol.clone() }
        } else {
            UnderlyingName::ShareByToken { token: row.integer(c.underlying_token), symbol: symbol.clone() }
        };
        let identity = if is_option {
            let Some(strike) = row.above_zero(c.strike) else { return bad("the strike is missing") };
            Identity::Option { symbol, expiry, strike: strike / PAISE, side: side(row, c.side)? }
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
                tick_size: row.above_zero(c.tick).map(|t| t / PAISE),
                units: Decimal::ONE,
                asset_code: None,
            },
            underlying,
        })
    }))
}

/// Quantities are contracts. One contract covers as many units of the currency as the column `Mltplr` says, which is
/// also hidden in every price: prices are whole numbers, 10 000 × that many to the rupee.
pub fn currency(bytes: &[u8]) -> Result<Lines<ContractLine>, FileProblem> {
    let t = Table::named(bytes)?;
    let c = Derivative::find(&t)?;
    let units = t.column("Mltplr")?;
    Ok(t.read(|row| {
        refuse_deleted(row, c.deleted)?;
        let is_option = match row.text(c.kind) {
            Some("FUTCUR") => false,
            Some("OPTCUR") => true,
            _ => return Err(Refusal::LeftOut("not a currency future or option".into())),
        };
        let Some(units) = row.above_zero(units) else { return bad("the units of one contract are missing") };
        let scale = dec!(10000) * units;
        let symbol = row.need(c.symbol, "the symbol")?.to_string();
        let expiry = row.date_from_seconds(c.expiry, FIRST_YEAR, "the expiry")?;
        let underlying = UnderlyingName::Other { kind: UnderlyingKind::Currency, symbol: symbol.clone() };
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
                multiplier: units,
                tick_size: row.above_zero(c.tick).map(|t| t / scale),
                units: Decimal::ONE,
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

    const DERIVATIVE: &str = "FinInstrmId,UndrlygFinInstrmId,FinInstrmNm,TckrSymb,XpryDt,StrkPric,OptnTp,MinLot,BidIntrvl,StockNm,DelFlg,Mltplr";

    fn file(lines: &[&str]) -> Vec<u8> {
        format!("{DERIVATIVE}\n{}\n", lines.join("\n")).into_bytes()
    }

    #[test]
    fn a_share_is_known_by_its_isin_and_its_tick_is_in_paise() {
        let text = "FinInstrmId,TckrSymb,SctySrs,FinInstrmNm,ISIN,NewBrdLotQty,BidIntrvl,DelFlg\n\
                    2885,RELIANCE,EQ,RELIANCE INDUSTRIES LTD,INE002A01018,1,10,N\n\
                    2886,GONE,EQ,GONE LTD,INE000A01010,1,10,Y\n";
        let lines = cash(text.as_bytes()).unwrap();
        let share = &lines.good[0];
        assert_eq!(share.identity, Identity::Cash { symbol: "RELIANCE".into(), series: Some("EQ".into()) });
        assert_eq!(
            (share.terms.token, share.terms.tick_size, share.isin()),
            (2885, Some(dec!(0.1)), Some("INE002A01018"))
        );
        assert_eq!((lines.left_out.total(), lines.total()), (1, 2));
    }

    #[test]
    fn an_index_option_has_its_strike_in_rupees_and_its_expiry_as_a_date() {
        let lines =
            fo(&file(&["35000,26009,OPTIDX,BANKNIFTY,1483021800,6940000,CE,30,5,BANKNIFTY26DEC69400CE,N,1"])).unwrap();
        let option = &lines.good[0];
        let expected = Identity::Option {
            symbol: "BANKNIFTY".into(),
            expiry: date(2026, 12, 29),
            strike: dec!(69400),
            side: Side::Call,
        };
        assert_eq!(option.identity, expected);
        assert_eq!((option.terms.lot_size, option.terms.multiplier), (30, dec!(1)));
        assert_eq!(
            option.underlying,
            UnderlyingName::Other { kind: UnderlyingKind::Index, symbol: "BANKNIFTY".into() }
        );
    }

    #[test]
    fn a_stock_future_has_no_strike_and_names_its_share_by_token() {
        let lines = fo(&file(&["700,2885,FUTSTK,RELIANCE,1483021800,-1,XX,500,10,RELIANCE26DECFUT,N,1"])).unwrap();
        let future = &lines.good[0];
        assert_eq!(future.identity, Identity::Future { symbol: "RELIANCE".into(), expiry: date(2026, 12, 29) });
        assert_eq!(future.underlying, UnderlyingName::ShareByToken { token: Some(2885), symbol: "RELIANCE".into() });
    }

    #[test]
    fn a_line_that_makes_no_contract_is_bad_and_says_why() {
        let lines = fo(&file(&[
            "1,2,WEIRD,X,1483021800,100,CE,1,5,X,N,1",
            "x,2,FUTIDX,NIFTY,1483021800,-1,XX,1,5,X,N,1",
            "3,2,FUTIDX,NIFTY,0,-1,XX,1,5,X,N,1",
            "4,2,OPTIDX,NIFTY,1483021800,-1,CE,1,5,X,N,1",
            "5,2,OPTIDX,NIFTY,1483021800,100,XX,1,5,X,N,1",
            "6,2,OPTI",
        ]))
        .unwrap();
        let reasons: Vec<&str> = lines.bad.reasons().map(|(r, _)| r).collect();
        assert_eq!(
            reasons,
            [
                "an option is neither call nor put",
                "the expiry is not a date",
                "the kind of contract is not known",
                "the strike is missing",
                "the token is not a number",
            ]
        );
        assert_eq!((lines.good.len(), lines.total()), (0, 6));
    }

    #[test]
    fn a_currency_price_is_converted_with_the_units_of_one_contract() {
        let lines = currency(&file(&[
            "1,0,UNDCUR,USDINR,-1,-1,XX,1,25000,USDINR,,1000",
            "1058,1,OPTCUR,USDINR,1483021800,837500000,CE,1,25000,USDINR26DEC83.75CE,,1000",
            "1098,1,OPTCUR,USDINR,1479047400,946250000,PE,1,25000,USDINR26N1394.625PE,,1000",
            "1061,1,FUTCUR,USDINR,1485527400,-1,XX,1,25000,USDINR27JANFUT,,1000",
            "9001,9,FUTIRC,633GS2035,1483021800,-1,XX,1,25000,633GS2035FUT,,1000",
        ]))
        .unwrap();
        let strikes: Vec<_> = lines
            .good
            .iter()
            .filter_map(|l| if let Identity::Option { strike, .. } = l.identity { Some(strike) } else { None })
            .collect();
        assert_eq!(strikes, [dec!(83.75), dec!(94.625)]);
        let terms = &lines.good[0].terms;
        assert_eq!((terms.lot_size, terms.multiplier, terms.tick_size), (1, dec!(1000), Some(dec!(0.0025))));
        assert_eq!(lines.good.len(), 3);
        assert_eq!(
            (lines.left_out.total(), lines.bad.total()),
            (2, 0),
            "interest rates and spot are left out on purpose"
        );
    }

    #[test]
    fn a_file_without_an_expected_column_is_not_read() {
        assert_eq!(fo(b"a,b\n1,2\n").unwrap_err().to_string(), "the file has no column FinInstrmId");
    }
}
