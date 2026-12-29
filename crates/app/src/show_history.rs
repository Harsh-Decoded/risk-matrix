//! The command that shows what every client gained and needed, day by day.

use std::process::ExitCode;

use anyhow::{Context, Result, ensure};
use jiff::civil::Date;
use kernel::Segment;
use positions::newest_closed;
use reference::in_words;
use reports::{History, HistoryLine, Short, history, year_of};
use rust_decimal::Decimal;

use crate::database;
use crate::settings::Installation;
use crate::table::in_columns;

pub async fn print(
    site: &Installation,
    first: Option<Date>,
    last: Option<Date>,
    client: Option<String>,
) -> Result<ExitCode> {
    let mut db = database::connect(site).await?;
    let last = match last {
        Some(day) => day,
        None => newest_closed(&mut db).await?.context("no day is closed yet")?,
    };
    let first = first.unwrap_or_else(|| last.first_of_month());
    ensure!(first <= last, "the first day comes after the last");
    let client = client.map(|c| vec![c.trim().to_uppercase()]);
    print!("{}", text(first, &history(&mut db, (first, last), client.as_deref()).await?));
    Ok(ExitCode::SUCCESS)
}

fn text(first: Date, history: &History) -> String {
    let mut out = String::new();
    for day in history.earlier.iter().chain(history.days.iter().filter(|day| !day.missing.is_empty())) {
        let missing: Vec<&str> = day.missing.iter().copied().map(Segment::label).collect();
        out += &format!("{} is not closed for {}\n", in_words(day.day), missing.join(", "));
    }
    if let Some(since) = history.since.filter(|since| *since > year_of(first)) {
        out += &format!("The sums begin on {}, the first day that was closed.\n", in_words(since));
    }
    if history.lines.is_empty() {
        return out + "Nobody held anything or needed a margin on these days.\n";
    }
    let titles = [
        "Day",
        "Client",
        "Day MTM",
        "Trades MTM",
        "Month so far",
        "Year so far",
        "Highest margin",
        "Funds",
        "Short by",
        "Days in a row",
        "Days in month",
    ];
    out + "In rupees. A star stands where something is missing, and beside funds of an earlier day\n"
        + &in_columns(titles, &[0, 1], history.lines.iter().map(row))
}

fn row(line: &HistoryLine) -> [String; 11] {
    let marked = |amount: Decimal, is_complete: bool| format!("{amount:.2}{}", if is_complete { "" } else { "*" });
    let [day, trades, month, year] = line.results.map_or_else(
        || ["not closed".into(), String::new(), String::new(), String::new()],
        |r| {
            [
                marked(r.day, r.day_is_complete),
                marked(r.trades, r.day_is_complete),
                marked(r.month, r.month_is_complete),
                marked(r.year, r.year_is_complete),
            ]
        },
    );
    let short = match line.short {
        Short::No => String::new(),
        Short::By(amount) => format!("{amount:.2}"),
        Short::Unknown => "not known".into(),
        Short::NotLookedAt => "holiday".into(),
    };
    let in_month = if line.short_days.unknown_in_month > 0 { "*" } else { "" };
    [
        in_words(line.day),
        line.client.clone(),
        day,
        trades,
        month,
        year,
        line.peak.map_or_else(String::new, |p| marked(p.margin, p.is_complete)),
        line.funds.map_or_else(|| "not known".into(), |f| marked(f, !line.funds_are_old)),
        short,
        line.short_days.in_a_row.to_string(),
        format!("{}{in_month}", line.short_days.in_month),
    ]
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use reports::{HistoryDay, Results, ShortDays};
    use rust_decimal::dec;

    use super::*;

    #[test]
    fn r35_what_is_missing_has_a_star_and_a_day_that_is_not_closed_is_named() {
        let day = date(2027, 1, 4);
        let line = HistoryLine {
            day,
            client: "C1".into(),
            results: Some(Results {
                day: dec!(-10.5),
                trades: dec!(1),
                month: dec!(20),
                year: dec!(30),
                day_is_complete: true,
                month_is_complete: true,
                year_is_complete: false,
            }),
            peak: None,
            funds: Some(dec!(100)),
            funds_are_old: true,
            short: Short::By(dec!(7)),
            short_days: ShortDays { in_a_row: 3, in_month: 1, unknown_in_month: 2 },
        };
        let days = vec![HistoryDay { day, missing: vec![Segment::Mcx] }];
        let earlier = vec![HistoryDay { day: date(2026, 12, 30), missing: vec![Segment::NseFo] }];
        let history = History { since: Some(date(2026, 12, 28)), days, earlier, lines: vec![line] };
        let text = text(day, &history);
        assert!(
            text.starts_with(
                "30 Dec 2026 is not closed for NSE F&O\n04 Jan 2027 is not closed for MCX\nThe sums begin on 28 Dec 2026, the first"
            ),
            "{text}"
        );
        let last: Vec<&str> = text.lines().last().unwrap().split_whitespace().collect();
        assert_eq!(
            last,
            ["04", "Jan", "2027", "C1", "-10.50", "1.00", "20.00", "30.00*", "100.00*", "7.00", "3", "1*"]
        );
        assert!(super::text(day, &History::default()).starts_with("Nobody held anything"));
    }
}
