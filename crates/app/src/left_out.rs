//! The command that lists what did not become a trade or a position.

use std::process::ExitCode;

use anyhow::{Context, Result, ensure};
use jiff::civil::Date;
use kernel::{State, ist};
use platform::db;
use platform::logging::without_pans;
use positions::{LeftOut, opening_left_out};
use reference::{in_words, read_snapshot};
use trades::{Disagreement, LineLeftOut, disagreements, left_out};

use crate::settings::Installation;
use crate::table::in_columns;

pub async fn print(site: &Installation, day: Option<Date>) -> Result<ExitCode> {
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let pool = db::pool(&login, 1);
    let check = db::check(&pool).await;
    ensure!(check.state == State::Ok, "the database {}", check.detail);
    let mut db = pool.acquire().await.context("connecting to the database")?;
    let day = match day {
        Some(day) => day,
        None => {
            let newest = read_snapshot(&mut db, ist::now().date()).await?;
            newest.days.values().map(|d| d.date).max().context("no trading day is loaded")?
        }
    };
    let opening = opening_left_out(&mut db, day).await?;
    let lines = left_out(&mut db, day).await?;
    let different = disagreements(&mut db, day).await?;
    print!("{}", text(day, opening, lines, different));
    Ok(ExitCode::SUCCESS)
}

fn text(day: Date, opening: Vec<LeftOut>, lines: Vec<LineLeftOut>, different: Vec<Disagreement>) -> String {
    let mut out = format!("{}\n", in_words(day));
    let mut part = |title: &str, none: &str, table: Option<String>| {
        out += &table.map_or_else(|| format!("\n{none}\n"), |table| format!("\n{title}\n{table}"));
    };
    let table = (!opening.is_empty()).then(|| {
        let rows = opening.into_iter().map(|l| [l.line.to_string(), l.client, l.contract, l.reason]);
        in_columns(["Line", "Client", "Contract", "Why"], &[1, 2, 3], rows)
    });
    part("Lines of the opening file without a position", "Every line of the opening file became a position.", table);
    let table = (!lines.is_empty()).then(|| {
        let rows = lines.into_iter().map(|l| [l.source, l.file_name, l.line.to_string(), l.reason, l.text]);
        in_columns(["Source", "File", "Line", "Why", "Text"], &[0, 1, 3, 4], rows)
    });
    part("Lines of the order systems without a trade", "Every line of the order systems became a trade.", table);
    let table = (!different.is_empty()).then(|| {
        let rows = different.into_iter().map(|d| {
            let one = |id: &str, quantity: i64, price: rust_decimal::Decimal| {
                format!("{id}, {quantity} at {}", price.normalize())
            };
            [
                d.trade_number,
                d.source,
                one(&d.trade_id, d.quantity, d.price),
                format!("{} line {}", d.other_source, d.other_line),
                one(&d.other_trade_id, d.other_quantity, d.other_price),
            ]
        });
        in_columns(["Trade", "Counts from", "As", "Also in", "There as"], &[0, 1, 2, 3, 4], rows)
    });
    part(
        "Trades that two order systems report differently",
        "No trade is reported differently by two order systems.",
        table,
    );
    // a line of a file can have anything in it
    without_pans(out)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::dec;

    use super::*;

    #[test]
    fn t1_every_line_left_out_is_named_with_its_reason_and_no_pan_is_shown() {
        let line = LineLeftOut {
            source: "one".into(),
            file_name: "trades.txt".into(),
            line: 7,
            reason: "no quantity".into(),
            text: "T1,ABCDE1234F,x".into(),
        };
        let opening = LeftOut { line: 3, client: "C1".into(), contract: "XYZ".into(), reason: "not known".into() };
        let out = text(date(2026, 12, 29), vec![opening], vec![line], vec![]);
        let expected = "29 Dec 2026

Lines of the opening file without a position
Line  Client  Contract  Why
   3  C1      XYZ       not known

Lines of the order systems without a trade
Source  File        Line  Why          Text
one     trades.txt     7  no quantity  T1,******234F,x

No trade is reported differently by two order systems.
";
        assert_eq!(out, expected);
    }

    #[test]
    fn t3_a_trade_that_two_sources_report_differently_is_shown_with_both() {
        let different = Disagreement {
            trade_number: "55".into(),
            source: "one".into(),
            trade_id: "T1".into(),
            quantity: 50,
            price: dec!(10.50),
            other_source: "two".into(),
            other_line: 9,
            other_trade_id: "T1".into(),
            other_quantity: 60,
            other_price: dec!(10.5),
        };
        let out = text(date(2026, 12, 29), vec![], vec![], vec![different]);
        assert!(out.ends_with(
            "Trade  Counts from  As              Also in     There as\n\
             55     one          T1, 50 at 10.5  two line 9  T1, 60 at 10.5\n"
        ));
    }
}
