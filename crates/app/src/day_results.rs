//! The command that shows what a day brought, once it is closed.

use std::process::ExitCode;

use anyhow::{Context, Result, ensure};
use jiff::civil::Date;
use kernel::Segment;
use platform::db::PgConnection;
use positions::{Booked, ClientDay, Gains, client_days, closed_positions, closed_segments, newest_closed};
use reference::{contract_names, in_words};
use rust_decimal::Decimal;

use crate::database;
use crate::settings::Installation;
use crate::show_positions::full_name;
use crate::table::in_columns;

pub async fn print(site: &Installation, day: Option<Date>, client: Option<String>) -> Result<ExitCode> {
    let mut db = database::connect(site).await?;
    let day = closed_or_newest(&mut db, day).await?;
    let picked = client.map(|c| vec![c.trim().to_uppercase()]);
    let closed = closed_segments(&mut db, day).await?;
    let results = client_days(&mut db, (day, day), picked.as_deref()).await?;
    let booked = positions::read_opening(&mut db, day).await?.map(|o| o.booked).unwrap_or_default();
    let booked = booked.into_iter().filter(|b| picked.as_ref().is_none_or(|p| p.contains(&b.client))).collect();
    let mut out = text(day, &closed, &results, booked);
    if let Some(picked) = picked {
        out += &format!("\nHeld at the end\n{}", held(&mut db, day, &picked).await?);
    }
    print!("{out}");
    Ok(ExitCode::SUCCESS)
}

/// The day that was asked for, if at least a part of it is closed, or the newest such day.
pub async fn closed_or_newest(db: &mut PgConnection, day: Option<Date>) -> Result<Date> {
    let Some(day) = day else { return newest_closed(db).await?.context("no day is closed yet") };
    let is_closed = !closed_segments(db, day).await?.is_empty();
    ensure!(is_closed, "{} is not closed: its closing prices or its opening file are missing", in_words(day));
    Ok(day)
}

fn text(day: Date, closed: &[Segment], results: &[ClientDay], booked: Vec<Booked>) -> String {
    let segments = |wanted: bool| {
        let of = Segment::ALL.into_iter().filter(|s| closed.contains(s) == wanted);
        of.map(Segment::label).collect::<Vec<_>>().join(", ")
    };
    let mut out = format!("{}\nClosed: {}\n", in_words(day), segments(true));
    if closed.len() < Segment::ALL.len() {
        out += &format!("Not closed, or a holiday: {}\n", segments(false));
    }
    let mut all = Gains::default();
    let mut rows: Vec<[String; 6]> = Vec::new();
    for r in results {
        all += r.result.gains;
        let doubt = if r.result.is_complete { "" } else { "something is missing" };
        let [day, trades, month] = amounts(Some(r.result.gains));
        rows.push([r.result.client.clone(), r.segment.label().into(), day, trades, month, doubt.into()]);
    }
    let [of_day, trades, month] = amounts(Some(all));
    rows.push(["everybody".into(), String::new(), of_day, trades, month, String::new()]);
    let titles = ["Client", "Segment", "Day MTM", "Trades MTM", "Month MTM", "Look at this"];
    out += &format!("\nIn rupees\n{}", in_columns(titles, &[0, 1, 5], rows));
    if !booked.is_empty() {
        let rows = booked.into_iter().map(|b| [b.client, b.contract, two(b.amount)]);
        let table = in_columns(["Client", "Contract", "Amount"], &[0, 1], rows);
        out += &format!("\nBooked this month in expired contracts, on top of the month\n{table}");
    }
    out
}

async fn held(db: &mut PgConnection, day: Date, clients: &[String]) -> Result<String> {
    let all = closed_positions(db, day, Some(clients)).await?;
    let names = contract_names(db, &all.iter().map(|(_, p)| p.contract).collect::<Vec<_>>()).await?;
    let rows = all.into_iter().map(|(segment, p)| {
        let name = names.get(&p.contract).map_or_else(String::new, |c| full_name(&c.identity));
        let [of_day, trades, month] = amounts(p.gains);
        let price = p.price.map_or_else(|| "not known".into(), |price| price.normalize().to_string());
        let carried = p.quantity - p.bought + p.sold;
        let quantities = [carried, p.bought, p.sold, p.quantity].map(|q| q.to_string());
        let [carried, bought, sold, net] = quantities;
        [segment.label().into(), name, carried, bought, sold, net, price, of_day, trades, month]
    });
    let titles =
        ["Segment", "Contract", "Carried", "Bought", "Sold", "Net", "End price", "Day MTM", "Trades MTM", "Month MTM"];
    Ok(in_columns(titles, &[0, 1], rows))
}

fn amounts(gains: Option<Gains>) -> [String; 3] {
    gains.map_or_else(Default::default, |g| [g.day, g.trades, g.month].map(two))
}

fn two(amount: Decimal) -> String {
    format!("{amount:.2}")
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use positions::ClosedClient;
    use rust_decimal::dec;

    use super::*;

    #[test]
    fn the_results_of_a_day_are_added_up_and_what_is_missing_is_named() {
        let day = date(2026, 12, 28);
        let one = |client: &str, segment, of_day, is_complete| ClientDay {
            day,
            segment,
            result: ClosedClient {
                client: client.into(),
                gains: Gains { day: of_day, trades: dec!(1), month: dec!(10) },
                is_complete,
            },
        };
        let results = [one("C1", Segment::NseCash, dec!(5.5), true), one("C2", Segment::Mcx, dec!(-7), false)];
        let booked =
            Booked { client: "C1".into(), segment: None, contract: "NIFTY 28 Dec 2026".into(), amount: dec!(65) };
        let expected = "28 Dec 2026
Closed: NSE cash, MCX
Not closed, or a holiday: NSE F&O, NSE currency, BSE cash, BSE F&O

In rupees
Client     Segment   Day MTM  Trades MTM  Month MTM  Look at this
C1         NSE cash     5.50        1.00      10.00
C2         MCX         -7.00        1.00      10.00  something is missing
everybody              -1.50        2.00      20.00

Booked this month in expired contracts, on top of the month
Client  Contract           Amount
C1      NIFTY 28 Dec 2026   65.00
";
        assert_eq!(text(day, &[Segment::NseCash, Segment::Mcx], &results, vec![booked]), expected);
    }
}
