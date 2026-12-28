//! The exchanges' daily percentages: exposure for shares and currencies, cash margin, and MCX's report.

use jiff::civil::Date;
use reference::files::table::{self, Column, Row, Table};
use reference::files::{FileProblem, Lines, Refusal};
use reference::{Identity, Side, in_words};
use rust_decimal::Decimal;

use crate::domain::commodity::{BySide, CommodityRate};
use crate::domain::exposure::ExposureRate;
use crate::domain::rates::CashRate;

fn bad<T>(reason: &str) -> Result<T, Refusal> {
    Err(Refusal::Bad(reason.into()))
}

fn left_out<T>(reason: &str) -> Result<T, Refusal> {
    Err(Refusal::LeftOut(reason.into()))
}

/// A share of the value in percent. Zero is a rate too, and nothing here can be above the whole.
fn percent(row: &Row, column: Column) -> Result<Decimal, Refusal> {
    match row.decimal(column) {
        Some(p) if p >= Decimal::ZERO && p <= Decimal::ONE_HUNDRED => Ok(p),
        Some(_) => bad("a rate is not between 0 and 100 %"),
        None => bad("a rate is missing or not a number"),
    }
}

/// One line of NSE Clearing's list for shares. Every share has two: for options with strikes far from the price, and
/// for everything else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareExposure {
    pub symbol: String,
    pub is_for_far_options: bool,
    pub percent: Decimal,
}

/// `ael_DDMMYYYY.csv`
pub fn share_exposure(bytes: &[u8]) -> Result<Lines<ShareExposure>, FileProblem> {
    const SYMBOL: Column = Column::number(2);
    const KIND: Column = Column::number(3);
    const TOTAL: Column = Column::number(6);
    Ok(Table::named(bytes)?.read(|row| {
        if is_note(row) {
            return left_out("a note");
        }
        let symbol = row.need(SYMBOL, "the symbol")?.to_string();
        let is_for_far_options = match row.need(KIND, "the kind")?.to_ascii_uppercase().as_str() {
            "OTH" => false,
            "OTM" => true,
            _ => return bad("the kind is neither OTH nor OTM"),
        };
        Ok(ShareExposure { symbol, is_for_far_options, percent: percent(row, TOTAL)? })
    }))
}

/// `F_AEL_OPT_CONTRACTS_DDMMYYYY.csv`: what selling single options costs, from NSE Clearing's site for its members.
pub fn option_exposure(bytes: &[u8]) -> Result<Lines<(Identity, Decimal)>, FileProblem> {
    const SYMBOL: Column = Column::number(2);
    const EXPIRY: Column = Column::number(3);
    const STRIKE: Column = Column::number(4);
    const SIDE: Column = Column::number(5);
    const PERCENT: Column = Column::number(7);
    Ok(Table::unnamed(bytes)?.read(|row| {
        if is_note(row) {
            return left_out("a note");
        }
        let symbol = row.need(SYMBOL, "the symbol")?.to_string();
        let Some(expiry) = table::date(row.need(EXPIRY, "the expiry")?) else {
            return bad("the expiry cannot be read");
        };
        let Some(strike) = row.decimal(STRIKE) else { return bad("the strike is not a number") };
        let side = match row.need(SIDE, "call or put")? {
            "CE" => Side::Call,
            "PE" => Side::Put,
            _ => return bad("the option is neither CE nor PE"),
        };
        Ok((Identity::Option { symbol, expiry, strike, side }, percent(row, PERCENT)?))
    }))
}

/// `CDSael_DDMMYYYY.csv`: a currency pair with its rates.
pub fn currency_exposure(bytes: &[u8]) -> Result<Lines<(String, ExposureRate)>, FileProblem> {
    const PAIR: Column = Column::number(2);
    const FUTURE: Column = Column::number(3);
    const SPREAD: Column = Column::number(4);
    const SOLD_OPTION: Column = Column::number(5);
    Ok(Table::named(bytes)?.read(|row| {
        if is_note(row) {
            return left_out("a note");
        }
        let pair = row.need(PAIR, "the currency pair")?.to_string();
        let sold_option = percent(row, SOLD_OPTION)?;
        let (future, spread) = (percent(row, FUTURE)?, percent(row, SPREAD)?);
        Ok((pair, ExposureRate { future, spread, sold_option, far_option: Some(sold_option) }))
    }))
}

fn is_note(row: &Row) -> bool {
    row.text(Column::number(1)).is_some_and(|t| t.starts_with('#'))
}

/// `C_VAR1_DDMMYYYY_N.DAT`: the cash margin of every share and series, with the day it is of. Its first line says how
/// many follow, so a file that was cut off is noticed.
pub fn cash(bytes: &[u8]) -> Result<(Date, Lines<CashRate>), FileProblem> {
    const KIND: Column = Column::number(1);
    const DATE: Column = Column::number(2);
    const COUNT: Column = Column::number(4);
    const SYMBOL: Column = Column::number(2);
    const SERIES: Column = Column::number(3);
    const ISIN: Column = Column::number(4);
    /// Value at risk, extreme loss and ad hoc margin together.
    const TOTAL: Column = Column::number(10);
    let (mut date, mut announced, mut found) = (None, None, 0);
    let lines = Table::unnamed(bytes)?.read(|row| match row.text(KIND) {
        Some("10") => {
            date = row.text(DATE).and_then(|date| Date::strptime("%d%m%Y", date).ok());
            announced = row.integer(COUNT);
            left_out("the heading")
        }
        Some("20") => {
            found += 1;
            let symbol = row.need(SYMBOL, "the symbol")?.to_string();
            let isin = row.text(ISIN).map(String::from);
            Ok(CashRate { symbol, series: row.text(SERIES).map(String::from), isin, percent: percent(row, TOTAL)? })
        }
        _ => bad("the line is of an unknown kind"),
    });
    match announced {
        Some(count) if count != found => {
            Err(FileProblem::Unreadable(format!("it announces {count} shares and has {found}")))
        }
        Some(_) => match date {
            Some(date) => Ok((date, lines)),
            None => Err(FileProblem::Unreadable("its first line does not say which day it is of".into())),
        },
        None => Err(FileProblem::Unreadable("its first line does not say how many shares it has".into())),
    }
}

/// One line of MCX's report: the rates of one expiry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommodityLine {
    pub symbol: String,
    pub expiry: Date,
    pub rate: CommodityRate,
}

/// `Margin Detail Report YYYYMMDD.csv`. MCX writes it in two layouts, which differ only in their dates. A line of another
/// day than `made_on`, the one in the name, is not used.
pub fn commodity(bytes: &[u8], made_on: Date) -> Result<Lines<CommodityLine>, FileProblem> {
    const DATE: Column = Column::number(1);
    const SYMBOL: Column = Column::number(4);
    const EXPIRY: Column = Column::number(5);
    let column = Column::number;
    Ok(Table::named(bytes)?.read(|row| {
        let date = report_date(row.need(DATE, "the date")?);
        let expiry = short_date(row.need(EXPIRY, "the expiry")?);
        let (Some(date), Some(expiry)) = (date, expiry) else { return bad("a date cannot be read") };
        if date != made_on {
            return bad(&format!("the line is of {}, and the name says {}", in_words(date), in_words(made_on)));
        }
        let sides = |at: usize| -> Result<BySide, Refusal> {
            Ok(BySide { bought: percent(row, column(at))?, sold: percent(row, column(at + 1))? })
        };
        let rate = CommodityRate {
            tender: percent(row, column(7))?,
            additional: sides(9)?,
            special: sides(11)?,
            extreme_loss: sides(13)?,
            delivery: percent(row, column(15))?,
        };
        Ok(CommodityLine { symbol: row.need(SYMBOL, "the symbol")?.to_string(), expiry, rate })
    }))
}

/// `20-11-2026` or `11/20/2026 12:00:00 AM`, with the month first.
fn report_date(text: &str) -> Option<Date> {
    let day = text.split_whitespace().next()?;
    if day.contains('/') { Date::strptime("%m/%d/%Y", day).ok() } else { table::date(day) }
}

/// `30-Nov-26`, `30NOV2026`, or a date in full.
fn short_date(text: &str) -> Option<Date> {
    let has_short_year = text.rsplit('-').next().is_some_and(|year| year.len() == 2);
    if has_short_year {
        return Date::strptime("%d-%b-%y", text).ok();
    }
    Date::strptime("%d%b%Y", text).ok().or_else(|| table::date(text))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::dec;

    use super::*;

    #[test]
    fn a_share_has_a_rate_for_far_options_and_one_for_the_rest() {
        let text = "Sr No.,Symbol,Instrument Type,Normal ELM Margin%,Additional,Total applicable ELM%\n\
                    1,ALPHA,OTH,3.5,1,4.5\n2,ALPHA,OTM,5.25,1,6.25\n3,BETA,XXX,1,1,1\n4,GAMMA,OTH,3.5,0,-3\n# end\n";
        let lines = share_exposure(text.as_bytes()).unwrap();
        let of = |far, percent| ShareExposure { symbol: "ALPHA".into(), is_for_far_options: far, percent };
        assert_eq!(lines.good, [of(false, dec!(4.5)), of(true, dec!(6.25))]);
        assert_eq!((lines.left_out.total(), lines.bad.total()), (1, 2));
    }

    #[test]
    fn single_options_have_a_percent_of_their_own() {
        let text = "OPTIDX,ALPHA,28-JAN-2027,21000.00,PE,0,5\nOPTSTK,BETA,28-JAN-2027,x,CE,0,5.25\n# end\n";
        let lines = option_exposure(text.as_bytes()).unwrap();
        let expiry = date(2027, 1, 28);
        let put = Identity::Option { symbol: "ALPHA".into(), expiry, strike: dec!(21000), side: Side::Put };
        assert_eq!((lines.good, lines.bad.total(), lines.left_out.total()), (vec![(put, dec!(5))], 1, 1));
    }

    #[test]
    fn a_currency_pair_has_three_rates() {
        let text = "Sr No.,Currency Pair,Futures,Spread,Short options\n1,USDINR,1.5,0.9,1.25\n\n#end\n";
        let lines = currency_exposure(text.as_bytes()).unwrap();
        let rate = ExposureRate {
            future: dec!(1.5),
            spread: dec!(0.9),
            sold_option: dec!(1.25),
            far_option: Some(dec!(1.25)),
        };
        assert_eq!(lines.good, [("USDINR".to_string(), rate)]);
    }

    #[test]
    fn r8_the_cash_rate_is_the_total_of_the_three_margins() {
        let text = "10,04012027,0.00,0000002\n20,ALPHA,EQ,INE000A01010,6.51,0.00,12.50,3.50,0.00,16.00\n\
                    20,BETA,N0,,0.00,0.00,10.00,0.00,0.00,10.00\n";
        let (day, lines) = cash(text.as_bytes()).unwrap();
        let isin = Some("INE000A01010".to_string());
        let alpha = CashRate { symbol: "ALPHA".into(), series: Some("EQ".into()), isin, percent: dec!(16) };
        assert_eq!((day, lines.good.len(), &lines.good[0]), (date(2027, 1, 4), 2, &alpha));
    }

    #[test]
    fn e2_a_cash_file_that_was_cut_off_is_refused() {
        let text = "10,04012027,0.00,0000003\n20,ALPHA,EQ,INE000A01010,6.51,0.00,12.50,3.50,0.00,16.00\n";
        let problem = cash(text.as_bytes()).unwrap_err();
        assert_eq!(problem.to_string(), "the file cannot be read: it announces 3 shares and has 1");
        assert!(cash(b"20,ALPHA,EQ,,1,1,1,1,1,1\n").is_err());
        assert!(cash(b"10,,0.00,0000001\n20,ALPHA,EQ,,1,1,1,1,1,1\n").is_err(), "it does not say of which day it is");
    }

    #[test]
    fn the_report_of_mcx_is_read_in_both_layouts() {
        let names = "Date,File ID,Instrument,Symbol,Expiry,Initial,Tender,Total,AL,AS,SL,SS,EL,ES,Delivery\n";
        let first = format!("{names}04-01-2027,1,FUTCOM,GOLD,05-Feb-27,6,5,11,0,1,2,0,1,1.25,20\n");
        let second = format!(
            "{names}\"01/04/2027 12:00:00 AM\",\"1\",\"FUTCOM\",\"GOLD\",\"05FEB2027\",\"6\",\"5\",\"11\",\"0\",\"1\",\"2\",\
             \"0\",\"1\",\"1.25\",\"20\"\n"
        );
        let expected = CommodityLine {
            symbol: "GOLD".into(),
            expiry: date(2027, 2, 5),
            rate: CommodityRate {
                extreme_loss: BySide { bought: dec!(1), sold: dec!(1.25) },
                additional: BySide { bought: dec!(0), sold: dec!(1) },
                special: BySide { bought: dec!(2), sold: dec!(0) },
                tender: dec!(5),
                delivery: dec!(20),
            },
        };
        for text in [first, second] {
            let (of_its_day, of_another) = (date(2027, 1, 4), date(2027, 1, 5));
            assert_eq!(commodity(text.as_bytes(), of_its_day).unwrap().good, std::slice::from_ref(&expected));
            let lines = commodity(text.as_bytes(), of_another).unwrap();
            assert_eq!((lines.good.len(), lines.bad.total()), (0, 1), "old rates are not used");
        }
    }
}
