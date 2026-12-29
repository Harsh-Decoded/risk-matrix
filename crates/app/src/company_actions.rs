//! The command that shows what companies did with their shares, and what became of the futures and options on them.

use std::collections::HashMap;
use std::process::ExitCode;

use anyhow::Result;
use jiff::civil::Date;
use kernel::Segment;
use reference::{ActionOf, Change, ContractName, Meaning, contract_names, in_words};
use rust_decimal::Decimal;

use crate::settings::Installation;
use crate::show_positions::full_name;
use crate::table::in_columns;
use crate::{database, day};

pub async fn print(site: &Installation, day: Option<Date>) -> Result<ExitCode> {
    let mut db = database::connect(site).await?;
    let day = day::or_newest(day, &mut db).await?;
    let before = reference::calendar(&mut db).await?.previous_trading_day(Segment::NseCash, day);
    let actions = reference::company_actions(&mut db, before, day).await?;
    let reach = reference::company_actions_reach(&mut db).await?;
    let changes = reference::changed_overnight(&mut db, day).await?;
    let ids: Vec<i64> = changes.iter().flat_map(|c| [c.contract, c.became]).collect();
    let names = contract_names(&mut db, &ids).await?;
    print!("{}", text(day, reach, &actions, &changes, &names));
    let is_clear = actions.iter().all(|a| !a.action.meaning().is_unclear);
    Ok(if is_clear && reach.is_some_and(|last| last >= day) { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

fn text(
    day: Date,
    reach: Option<Date>,
    actions: &[ActionOf],
    changes: &[Change],
    names: &HashMap<i64, ContractName>,
) -> String {
    let mut out = format!("Company actions of {}\n", in_words(day));
    match reach {
        None => out += "No list of company actions was loaded yet.\n",
        Some(last) if last < day => out += &format!("The lists end on {}, before this day.\n", in_words(last)),
        Some(_) if actions.is_empty() => out += "The list has none for this day.\n",
        Some(_) => {}
    }
    if !actions.is_empty() {
        let rows = actions
            .iter()
            .map(|a| [a.action.symbol.clone(), a.action.purpose.clone(), in_plain_words(&a.action.meaning())]);
        out += &format!("\n{}", in_columns(["Share", "In the list", "Taken as"], &[0, 1, 2], rows));
    }
    if changes.is_empty() {
        return out + "\nNo contract changed over the night.\n";
    }
    let name = |id: &i64| names.get(id).map_or_else(String::new, |n| full_name(&n.identity));
    let rows = changes.iter().map(|c| {
        let ratio = c.ratio();
        let quantity = if ratio.is_one() { String::new() } else { format!("{} for {}", c.lot_after, c.lot_before) };
        let lowered = if c.lowered.is_zero() { String::new() } else { c.lowered.normalize().to_string() };
        let segment = names.get(&c.contract).map_or_else(String::new, |n| n.segment.label().into());
        [segment, name(&c.contract), name(&c.became), quantity, lowered]
    });
    let titles = ["Segment", "Contract", "Now", "Quantity", "Lower by"];
    out + &format!("\nContracts that changed over the night\n{}", in_columns(titles, &[0, 1, 2, 3], rows))
}

fn in_plain_words(meaning: &Meaning) -> String {
    let number = |n: Decimal| n.normalize().to_string();
    let mut parts = Vec::new();
    if !meaning.shares.is_one() {
        parts.push(format!("{} shares for {}", number(meaning.shares.after), number(meaning.shares.before)));
    }
    if let Some(rights) = meaning.rights {
        let (new, held, price) = (number(rights.new), number(rights.held), number(rights.price));
        parts.push(format!("{new} new for {held} held, to buy at {price}"));
    }
    if !meaning.dividend.is_zero() {
        parts.push(format!("a dividend of {}", number(meaning.dividend)));
    }
    if meaning.is_unclear {
        parts.push("something that only a person can say".into());
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use reference::{CompanyAction, Identity, Side};
    use rust_decimal::dec;

    use super::*;

    const DAY: Date = date(2026, 12, 30);

    #[test]
    fn r22_r23_actions_and_changed_contracts_are_shown_in_words() {
        let action = |symbol: &str, purpose: &str| ActionOf {
            underlying: 1,
            action: CompanyAction { ex_date: DAY, symbol: symbol.into(), purpose: purpose.into(), face_value: None },
        };
        let actions = [action("ACME", "Bonus 1:1/Dividend - Rs 5 Per Share"), action("OTHER", "Demerger")];
        let option = |strike| ContractName {
            segment: Segment::NseFo,
            underlying: "ACME".into(),
            identity: Identity::Option { symbol: "ACME".into(), expiry: date(2027, 1, 28), strike, side: Side::Call },
        };
        let names = HashMap::from([(1, option(dec!(100))), (2, option(dec!(50)))]);
        let change = Change { contract: 1, became: 2, lot_before: 50, lot_after: 100, lowered: dec!(0) };
        let expected = "Company actions of 30 Dec 2026

Share  In the list                          Taken as
ACME   Bonus 1:1/Dividend - Rs 5 Per Share  2 shares for 1, a dividend of 5
OTHER  Demerger                             something that only a person can say

Contracts that changed over the night
Segment  Contract                   Now                       Quantity    Lower by
NSE F&O  ACME 28 Jan 2027 100 call  ACME 28 Jan 2027 50 call  100 for 50
";
        assert_eq!(text(DAY, Some(DAY), &actions, &[change], &names), expected);
    }

    #[test]
    fn e2_a_list_that_ends_too_early_is_named() {
        let none = HashMap::new();
        assert!(text(DAY, None, &[], &[], &none).contains("No list of company actions was loaded yet."));
        let early = text(DAY, Some(date(2026, 12, 24)), &[], &[], &none);
        assert!(early.contains("The lists end on 24 Dec 2026, before this day."), "{early}");
        assert!(text(DAY, Some(DAY), &[], &[], &none).ends_with("No contract changed over the night.\n"));
    }
}
