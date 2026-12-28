//! Closing prices. All exchanges use one format for them, so one reader serves every segment.

use kernel::Segment;

use super::table::{Row, Table};
use super::{FileProblem, Lines, Refusal, bad, nse};
use crate::domain::closing::{ClosingLine, ClosingPrices, correct_expiring_option};
use crate::domain::contract::Identity;

/// What a file writes in its columns `Src` and `Sgmt` for a segment.
fn is_for(row: &Row, source: super::table::Column, part: super::table::Column, segment: Segment) -> bool {
    let (source, part) = (row.text(source).unwrap_or(""), row.text(part).unwrap_or(""));
    match segment {
        Segment::NseCash => (source, part) == ("NSE", "CM"),
        Segment::NseFo => (source, part) == ("NSE", "FO"),
        Segment::NseCurrency => (source, part) == ("NSE", "CD"),
        Segment::BseCash => (source, part) == ("BSE", "CM"),
        Segment::BseFo => (source, part) == ("BSE", "FO"),
        Segment::Mcx => source == "MCX" && matches!(part, "CO" | "FO"),
    }
}

pub fn closing_prices(bytes: &[u8], segment: Segment) -> Result<Lines<ClosingLine>, FileProblem> {
    let t = Table::named(bytes)?;
    let (date, source, part) = (t.column("TradDt")?, t.column("Src")?, t.column("Sgmt")?);
    let (token, symbol, series) = (t.column("FinInstrmId")?, t.column("TckrSymb")?, t.column("SctySrs")?);
    let (expiry, strike, option) = (t.column("XpryDt")?, t.column("StrkPric")?, t.column("OptnTp")?);
    let (isin, close, previous) = (t.column("ISIN")?, t.column("ClsPric")?, t.column("PrvsClsgPric")?);
    let (settlement, underlying) = (t.column("SttlmPric")?, t.column("UndrlygPric")?);
    let interest = t.column("OpnIntrst")?;
    Ok(t.read(|row| {
        if !is_for(row, source, part, segment) {
            return bad("the line is for another segment");
        }
        let date = row.date(date, "the trading date")?;
        let symbol = row.need(symbol, "the symbol")?.to_string();
        let identity = if row.text(expiry).is_none() {
            let series = (segment != Segment::BseCash).then(|| row.text(series).map(String::from)).flatten();
            Identity::Cash { symbol, series }
        } else {
            let expiry = row.date(expiry, "the expiry")?;
            match row.above_zero(strike) {
                Some(strike) => {
                    let strike = strike.normalize();
                    Identity::Option { symbol, expiry, strike, side: nse::side(row, option)? }
                }
                None if row.text(option).is_some_and(|o| matches!(o, "CE" | "PE")) => {
                    return bad("the strike is missing");
                }
                None => Identity::Future { symbol, expiry },
            }
        };
        if segment == Segment::NseCurrency && matches!(identity, Identity::Cash { .. }) {
            return Err(Refusal::LeftOut("not a currency future or option".into()));
        }
        let mut prices = ClosingPrices {
            close: row.above_zero(close),
            previous_close: row.above_zero(previous),
            settlement: row.above_zero(settlement),
            underlying: row.above_zero(underlying),
            open_interest: row.integer(interest),
        };
        if matches!(segment, Segment::NseFo | Segment::BseFo) {
            correct_expiring_option(&identity, date, &mut prices);
        }
        Ok(ClosingLine { date, identity, token: row.token(token)?, isin: row.text(isin).map(String::from), prices })
    }))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::dec;

    use super::*;
    use crate::domain::contract::Side;

    const NAMES: &str = "TradDt,BizDt,Sgmt,Src,FinInstrmTp,FinInstrmId,ISIN,TckrSymb,SctySrs,XpryDt,FininstrmActlXpryDt,StrkPric,OptnTp,FinInstrmNm,OpnPric,HghPric,LwPric,ClsPric,LastPric,PrvsClsgPric,UndrlygPric,SttlmPric,OpnIntrst,ChngInOpnIntrst,TtlTradgVol,TtlTrfVal,TtlNbOfTxsExctd,SsnId,NewBrdLotQty,Rmks,Rsvd1,Rsvd2,Rsvd3,Rsvd4";

    fn read(segment: Segment, lines: &[&str]) -> Lines<ClosingLine> {
        closing_prices(format!("{NAMES}\n{}\n", lines.join("\n")).as_bytes(), segment).unwrap()
    }

    #[test]
    fn an_option_has_its_prices_and_open_interest() {
        let lines = read(
            Segment::NseFo,
            &[
                "2026-10-14,2026-10-14,FO,NSE,STO,66938,,ABCAPITAL,,2026-10-27,2026-10-27,365.00,PE,ABCAPITAL26OCT365PE,2.05,3.40,1.65,3.30,3.30,2.10,378.90,3.30,362700,24800,102,116284100.00,76,F1,3100,,,,,",
            ],
        );
        let line = &lines.good[0];
        let identity = Identity::Option {
            symbol: "ABCAPITAL".into(),
            expiry: date(2026, 10, 27),
            strike: dec!(365),
            side: Side::Put,
        };
        assert_eq!((line.date, &line.identity, line.token), (date(2026, 10, 14), &identity, 66938));
        let p = &line.prices;
        assert_eq!((p.close, p.previous_close, p.settlement), (Some(dec!(3.30)), Some(dec!(2.10)), Some(dec!(3.30))));
        assert_eq!((p.underlying, p.open_interest), (Some(dec!(378.90)), Some(362700)));
    }

    #[test]
    fn a_price_that_is_missing_or_zero_is_empty() {
        let lines = read(
            Segment::Mcx,
            &[
                "2026-10-14,2026-10-14,CO,MCX,FUC,1,,GOLD,,2026-12-31,2026-12-31,,,,0,0,0,0.00,,,,150000.00,0,,0,0.00,0,1,1,,,,,",
            ],
        );
        let p = &lines.good[0].prices;
        assert_eq!((p.close, p.previous_close, p.settlement), (None, None, Some(dec!(150000))));
    }

    #[test]
    fn a_share_is_a_cash_contract_with_its_series_at_nse_only() {
        let share = |source: &str, series: &str| {
            format!(
                "2026-10-14,2026-10-14,CM,{source},STK,500325,INE002A01018,RELIANCE,{series},,,,,X,1,1,1,2500.5,1,2490,,2500.5,,,1,1,1,F1,1,,,,,"
            )
        };
        let nse = read(Segment::NseCash, &[&share("NSE", "EQ")]);
        let bse = read(Segment::BseCash, &[&share("BSE", "A")]);
        assert_eq!(nse.good[0].identity, Identity::Cash { symbol: "RELIANCE".into(), series: Some("EQ".into()) });
        assert_eq!(bse.good[0].identity, Identity::Cash { symbol: "RELIANCE".into(), series: None });
        assert_eq!(bse.good[0].isin.as_deref(), Some("INE002A01018"));
    }

    #[test]
    fn an_expiring_option_does_not_close_at_the_price_of_its_index() {
        let lines = read(
            Segment::BseFo,
            &[
                "2026-11-12,2026-11-12,FO,BSE,IDO,823714,,SENSEX,,2026-11-12,2026-11-12,84000.00,CE,X,19.00,19.00,0.05,81911.01,0.05,23.20,81911.01,81911.01,1964320,0,0,0,0,F1,20,,,,,",
            ],
        );
        assert_eq!(
            (lines.good[0].prices.close, lines.good[0].prices.underlying),
            (Some(dec!(0)), Some(dec!(81911.01)))
        );
    }

    #[test]
    fn lines_of_another_segment_are_bad() {
        let line = "2026-10-14,2026-10-14,CM,NSE,STK,1,,X,EQ,,,,,,1,1,1,1,1,1,,1,,,1,1,1,F1,1,,,,,";
        assert_eq!(read(Segment::NseFo, &[line]).bad.total(), 1);
    }
}
