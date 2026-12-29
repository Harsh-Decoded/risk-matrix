//! The two lists the desk fills in: broker accounts and clients.

use super::table::Table;
use super::{FileProblem, Lines, Refusal};
use crate::domain::by_hand::Fault;
use crate::domain::client::{BrokerAccount, Client};

pub fn broker_accounts(bytes: &[u8]) -> Result<Lines<BrokerAccount>, FileProblem> {
    // lists from before there was cross margin do not have the column
    lines(bytes, &BrokerAccount::FIELDS, "cross_margin", |field| BrokerAccount::read(field))
}

pub fn clients(bytes: &[u8]) -> Result<Lines<Client>, FileProblem> {
    lines(bytes, &Client::FIELDS, "", |field| Client::read(field))
}

/// Gives what stands in a field of a line, by the name of its column.
type Field<'f, 'r> = &'f dyn Fn(&str) -> Option<&'r str>;

/// `may_miss` is a column that the list can do without.
fn lines<T>(
    bytes: &[u8],
    names: &[&'static str],
    may_miss: &str,
    read: fn(Field) -> Result<T, Fault>,
) -> Result<Lines<T>, FileProblem> {
    let t = Table::by_hand(bytes)?;
    let mut columns = Vec::new();
    for name in names {
        columns.push((*name, if *name == may_miss { t.optional(name) } else { t.column(name)? }));
    }
    Ok(t.read(|row| {
        let field = |name: &str| columns.iter().find(|(n, _)| *n == name).and_then(|(_, column)| row.text(*column));
        read(&field).map_err(|fault| Refusal::Bad(fault.reason))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::client::{ClientStatus, TradeId};

    #[test]
    fn r11_a_broker_account_has_cross_margin_only_when_the_list_says_so() {
        let text = "code,name,pan,cross_margin\n\
                    b1,One,ABCDE1234F,Yes\nb2,Two,ABCDE1235F,no\nb3,Three,ABCDE1236F,\nb4,Four,ABCDE1237F,maybe\n";
        let lines = broker_accounts(text.as_bytes()).unwrap();
        let all: Vec<_> = lines.good.iter().map(|a| (a.code.as_str(), a.has_cross_margin)).collect();
        assert_eq!(all, [("B1", true), ("B2", false), ("B3", false)]);
        assert_eq!(lines.bad.reasons().map(|(r, _)| r).collect::<Vec<_>>(), ["cross margin is neither yes nor no"]);
        // a list from before there was such a column
        let lines = broker_accounts(b"code,name,pan\nb1,One,ABCDE1234F\n").unwrap();
        assert!(!lines.good[0].has_cross_margin);
    }

    #[test]
    fn a_client_list_is_read_and_a_bad_line_does_not_repeat_the_pan() {
        let text = "code,name,status,pan,broker_account,trade_ids\n\
                    c1,First Client,Open,abcde1234f,,t1; T2\n\
                    C2,Second Client,open,,b1,T3\n\
                    C3,Third Client,closed,,,\n\
                    C4,Fourth Client,open,ABCDE12345,,T4\n\
                    C5,Fifth Client,pending,,,T5\n\
                    C6,Sixth Client,open,,B1,t1 mcx:t1 NSEFO:T6\n\
                    C7,Seventh Client,open,,B1,XYZ:T7\n";
        let lines = clients(text.as_bytes()).unwrap();
        let first = &lines.good[0];
        assert_eq!((first.code.as_str(), first.status), ("C1", ClientStatus::Open));
        assert_eq!(first.trade_ids, [TradeId::everywhere("T1"), TradeId::everywhere("T2")]);
        let ids: Vec<String> = lines.good[3].trade_ids.iter().map(ToString::to_string).collect();
        assert_eq!(ids, ["T1", "T1 in MCX", "T6 in NSE F&O"]);
        assert_eq!(lines.good[1].broker_account.as_deref(), Some("B1"));
        assert_eq!(lines.good[2].status, ClientStatus::Closed);
        let reasons: Vec<&str> = lines.bad.reasons().map(|(r, _)| r).collect();
        let unknown_segment = "a trade ID names a segment that does not exist";
        assert_eq!(reasons, [unknown_segment, "the PAN is not valid", "the status is neither open nor closed"]);
    }

    #[test]
    fn the_templates_for_the_desk_can_be_loaded() {
        let accounts = broker_accounts(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../docs/templates/broker-accounts.csv"
        )))
        .unwrap();
        let list = clients(include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/templates/clients.csv")))
            .unwrap();
        assert_eq!((accounts.bad.total(), list.bad.total(), list.good.len()), (0, 0, 3));
        assert!(crate::domain::client::problems(&accounts.good, &list.good).is_empty());
    }

    #[test]
    fn a_broker_account_needs_its_pan() {
        let lines = broker_accounts(b"code,name,pan\nb1,House,FGHIJ5678K\nb2,Other,\n").unwrap();
        assert_eq!(lines.good[0].code, "B1");
        assert_eq!(lines.bad.reasons().next().unwrap().0, "the PAN is missing");
    }
}
