//! The command that shows what became of the contracts that ended on a day.

use std::collections::HashMap;
use std::process::ExitCode;

use anyhow::Result;
use jiff::civil::Date;
use kernel::Segment;
use positions::{Becomes, Settled, Settlement, settlements};
use reference::{ContractName, contract_names, in_words};

use crate::settings::Installation;
use crate::show_positions::full_name;
use crate::table::in_columns;
use crate::{database, day_results};

pub async fn print(site: &Installation, day: Option<Date>) -> Result<ExitCode> {
    let mut db = database::connect(site).await?;
    let day = day_results::closed_or_newest(&mut db, day).await?;
    let Settled { all, open } = settlements(&mut db, day).await?;
    let ids = all.iter().flat_map(|s| match s.becomes {
        Becomes::Delivery { contract, .. } => vec![s.contract, contract],
        _ => vec![s.contract],
    });
    let names = contract_names(&mut db, &ids.collect::<Vec<_>>()).await?;
    print!("{}{}", text(day, &all, &names), not_closed(&open));
    let is_known = open.is_empty() && all.iter().all(|s| !matches!(s.becomes, Becomes::Unknown(_)));
    Ok(if is_known { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

fn not_closed(open: &[Segment]) -> String {
    if open.is_empty() {
        return String::new();
    }
    let names: Vec<&str> = open.iter().map(|s| s.label()).collect();
    format!("\nNot closed yet, so nobody knows what ended there: {}\n", names.join(", "))
}

fn text(day: Date, all: &[Settlement], names: &HashMap<i64, ContractName>) -> String {
    let day = in_words(day);
    if all.is_empty() {
        return format!("{day}\nNobody held a contract that ended.\n");
    }
    let name = |id: &i64| names.get(id).map_or_else(String::new, |n| full_name(&n.identity));
    let rows = all.iter().map(|s| {
        let (becomes, quantity, price) = match &s.becomes {
            Becomes::Cash(price) => ("money".into(), String::new(), price.normalize().to_string()),
            Becomes::Nothing => ("nothing, it was not in the money".into(), String::new(), String::new()),
            Becomes::Delivery { contract, quantity, price } => {
                (name(contract), quantity.to_string(), price.normalize().to_string())
            }
            Becomes::Unknown(why) => (format!("not known: {why}"), String::new(), String::new()),
        };
        [
            s.client.clone(),
            s.segment.label().into(),
            name(&s.contract),
            s.quantity.to_string(),
            becomes,
            quantity,
            price,
        ]
    });
    let titles = ["Client", "Segment", "Contract", "Held", "Becomes", "Quantity", "At"];
    format!("Contracts that ended on {day}\n{}", in_columns(titles, &[0, 1, 2, 4], rows))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use reference::{Identity, Side};
    use rust_decimal::dec;

    use super::*;

    #[test]
    fn r20_a_delivery_names_the_shares_and_the_price() {
        let day = date(2026, 12, 29);
        let name = |identity| ContractName { segment: Segment::NseFo, underlying: "ACME".into(), identity };
        let symbol = || "ACME".to_string();
        let option = |strike, side| name(Identity::Option { symbol: symbol(), expiry: day, strike, side });
        let names = HashMap::from([
            (1, option(dec!(100), Side::Call)),
            (2, option(dec!(100), Side::Put)),
            (3, name(Identity::Cash { symbol: symbol(), series: Some("EQ".into()) })),
        ]);
        let one = |contract, quantity, becomes| Settlement {
            client: "C1".into(),
            segment: Segment::NseFo,
            contract,
            quantity,
            becomes,
        };
        let shares = Becomes::Delivery { contract: 3, quantity: -500, price: dec!(100.00) };
        let all = [one(1, -500, shares), one(2, 500, Becomes::Nothing), one(1, 5, Becomes::Unknown("no price"))];
        let expected = "Contracts that ended on 29 Dec 2026
Client  Segment  Contract                   Held  Becomes                           Quantity   At
C1      NSE F&O  ACME 29 Dec 2026 100 call  -500  ACME share EQ                         -500  100
C1      NSE F&O  ACME 29 Dec 2026 100 put    500  nothing, it was not in the money
C1      NSE F&O  ACME 29 Dec 2026 100 call     5  not known: no price
";
        assert_eq!(text(day, &all, &names), expected);
    }
}
