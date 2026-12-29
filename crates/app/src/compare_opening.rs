//! The commands of the morning: how the broker's opening file differs from our own count, and what to do without it.

use std::collections::HashMap;
use std::process::ExitCode;

use anyhow::{Result, bail};
use jiff::civil::Date;
use kernel::Segment;
use positions::{Before, Comparison, Difference, OpenedBy};
use reference::{ContractName, contract_names, in_words};

use crate::settings::Installation;
use crate::show_positions::full_name;
use crate::table::in_columns;
use crate::{database, day, load_day};

pub async fn print(site: &Installation, day: Option<Date>) -> Result<ExitCode> {
    let mut db = database::connect(site).await?;
    let day = day::or_newest(day, &mut db).await?;
    let calendar = reference::calendar(&mut db).await?;
    let before = positions::before(&mut db, &calendar, day).await?;
    match positions::opened_by(&mut db, day).await? {
        None => bail!("the broker's file has not opened {} yet", in_words(day)),
        Some(OpenedBy::Own) => bail!("{} was opened from our own positions, without the broker's file", in_words(day)),
        Some(OpenedBy::Broker) => {}
    }
    let seen = positions::compare_opening(&mut db, day, &before).await?;
    let Some(seen) = seen else { bail!("no segment is closed on the trading day before {}", in_words(day)) };
    let names = contract_names(&mut db, &seen.differences.iter().map(|d| d.contract).collect::<Vec<_>>()).await?;
    let left_out = positions::opening_left_out(&mut db, day).await?.len();
    print!("{}", text(day, &before, &seen, left_out, &names));
    Ok(if seen.differences.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

fn text(day: Date, before: &Before, seen: &Comparison, left_out: usize, names: &HashMap<i64, ContractName>) -> String {
    let segments = |all: &[(Segment, Date)]| {
        all.iter().map(|(s, day)| format!("{} of {}", s.label(), in_words(*day))).collect::<Vec<_>>().join(", ")
    };
    let mut out = format!(
        "The broker's file of {} against our own count at the close\nClosed: {}\n",
        in_words(day),
        segments(&before.closed)
    );
    if !before.open.is_empty() {
        out += &format!("Not closed yet, and not compared: {}\n", segments(&before.open));
    }
    if left_out > 0 {
        out += &format!("Lines of the file without a position, and not compared: {left_out}, see left-out\n");
    }
    if seen.differences.is_empty() {
        return out + &format!("\nAll {} positions are the same.\n", seen.compared);
    }
    out += &format!("\n{} of {} positions are not the same.\n", seen.differences.len(), seen.compared);
    let rows = seen.differences.iter().map(|d| {
        let what = match d.difference {
            Difference::OnlyOurs => "not in the broker's file",
            Difference::OnlyBroker => "only in the broker's file",
            Difference::Quantity => "another quantity",
            Difference::Cost => "another cost",
        };
        [
            d.client.clone(),
            names.get(&d.contract).map_or_else(String::new, |n| full_name(&n.identity)),
            d.ours.quantity.to_string(),
            d.broker.quantity.to_string(),
            format!("{:.2}", d.ours.cost),
            format!("{:.2}", d.broker.cost),
            what.into(),
        ]
    });
    let titles = ["Client", "Contract", "Ours", "Broker's", "Our cost", "Broker's cost", "Difference"];
    out + &in_columns(titles, &[0, 1, 6], rows)
}

pub async fn open_from_own(site: &Installation, day: Date) -> Result<ExitCode> {
    let mut db = database::connect(site).await?;
    let done = load_day::patiently(async || day_cycle::open_from_own(&mut db, day).await).await?;
    println!("{}: {done}", in_words(day));
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use positions::{Compared, Side};
    use reference::Identity;
    use rust_decimal::dec;

    use super::*;

    #[test]
    fn r17_every_difference_is_shown_with_both_sides() {
        let (monday, tuesday) = (date(2026, 12, 28), date(2026, 12, 29));
        let before = Before { closed: vec![(Segment::NseCash, monday)], open: vec![(Segment::Mcx, monday)] };
        let identity = Identity::Cash { symbol: "ACME".into(), series: Some("EQ".into()) };
        let name = ContractName { segment: Segment::NseCash, underlying: "ACME".into(), identity };
        let difference = Compared {
            client: "C1".into(),
            contract: 1,
            ours: Side { quantity: 10, cost: dec!(1000) },
            broker: Side { quantity: 12, cost: dec!(1210.5) },
            difference: Difference::Quantity,
        };
        let seen = Comparison { differences: vec![difference], compared: 7 };
        let expected = "The broker's file of 29 Dec 2026 against our own count at the close
Closed: NSE cash of 28 Dec 2026
Not closed yet, and not compared: MCX of 28 Dec 2026
Lines of the file without a position, and not compared: 3, see left-out

1 of 7 positions are not the same.
Client  Contract       Ours  Broker's  Our cost  Broker's cost  Difference
C1      ACME share EQ    10        12   1000.00        1210.50  another quantity
";
        assert_eq!(text(tuesday, &before, &seen, 3, &HashMap::from([(1, name)])), expected);
        let same = Comparison { differences: vec![], compared: 7 };
        assert!(text(tuesday, &before, &same, 0, &HashMap::new()).ends_with("\nAll 7 positions are the same.\n"));
    }
}
