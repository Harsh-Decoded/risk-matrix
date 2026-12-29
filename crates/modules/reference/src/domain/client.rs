//! Whose trades count: clients, and the broker accounts some of them trade under.

use std::collections::{HashMap, HashSet};
use std::fmt;

use kernel::Segment;

use crate::domain::by_hand::{Fault, fault};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClientStatus {
    Open,
    /// Known only from a trade or a position; nobody has said yet who it is. Never set by hand.
    Pending,
    Closed,
}

/// The tax number of a person or a company: personal data. Whatever prints it shows only its end.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Pan(String);

impl Pan {
    /// Five letters, four digits, one letter.
    pub fn new(text: &str) -> Option<Self> {
        let text = text.trim().to_ascii_uppercase();
        let shape =
            |(at, c): (usize, char)| if (5..9).contains(&at) { c.is_ascii_digit() } else { c.is_ascii_uppercase() };
        (text.len() == 10 && text.chars().enumerate().all(shape)).then_some(Self(text))
    }

    /// The whole number, for the database and for reports that have to carry it.
    pub fn in_full(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Pan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "…{}", &self.0[6..])
    }
}

impl fmt::Debug for Pan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Pan({self})")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokerAccount {
    pub code: String,
    pub name: String,
    pub pan: Pan,
    /// Whether the clearing corporation gives the account cross margin.
    pub has_cross_margin: bool,
}

/// What the order systems call a client.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TradeId {
    pub id: String,
    /// Empty: in every segment where the ID is not another client's own.
    pub segment: Option<Segment>,
}

impl TradeId {
    pub fn everywhere(id: &str) -> Self {
        Self { id: id.into(), segment: None }
    }

    /// `T1`, or `MCX:T1` for an ID that is the client's in this segment only. `None` when there is no such segment.
    pub fn read(text: &str) -> Option<Self> {
        let text = code(text);
        let (segment, id) = match text.split_once(':') {
            Some((segment, id)) => (Some(segment.parse().ok()?), id),
            None => (None, text.as_str()),
        };
        (!id.is_empty()).then(|| Self { id: id.into(), segment })
    }

    /// As `read` takes it.
    pub fn as_written(&self) -> String {
        self.segment.map_or(self.id.clone(), |segment| format!("{}:{}", segment.code(), self.id))
    }
}

/// Codes are compared as they stand, so they are kept in one form.
fn code(text: &str) -> String {
    text.trim().to_uppercase()
}

/// What stands in the fields of a line, by name. Nothing and only spaces are the same.
struct Fields<F>(F);

impl<'a, F: Fn(&str) -> Option<&'a str>> Fields<F> {
    fn text(&self, name: &str) -> Option<&'a str> {
        (self.0)(name).map(str::trim).filter(|t| !t.is_empty())
    }

    fn need(&self, name: &'static str) -> Result<&'a str, Fault> {
        self.text(name).map_or_else(|| fault(name, format!("the {name} is missing")), Ok)
    }

    fn pan(&self) -> Result<Option<Pan>, Fault> {
        match self.text("pan").map(Pan::new) {
            Some(None) => fault("pan", "the PAN is not valid"),
            Some(found) => Ok(found),
            None => Ok(None),
        }
    }
}

impl fmt::Display for TradeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.id)?;
        self.segment.map_or(Ok(()), |segment| write!(f, " in {segment}"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    pub code: String,
    pub name: String,
    pub status: ClientStatus,
    pub pan: Option<Pan>,
    /// The code of the broker account the client trades under.
    pub broker_account: Option<String>,
    pub trade_ids: Vec<TradeId>,
}

impl BrokerAccount {
    pub const FIELDS: [&'static str; 4] = ["code", "name", "pan", "cross_margin"];

    pub fn read<'a>(field: impl Fn(&str) -> Option<&'a str>) -> Result<Self, Fault> {
        let fields = Fields(field);
        let Some(pan) = fields.pan()? else { return fault("pan", "the PAN is missing") };
        let has_cross_margin = match fields.text("cross_margin").map(str::to_lowercase).as_deref() {
            Some("yes") => true,
            Some("no") | None => false,
            Some(_) => return fault("cross_margin", "cross margin is neither yes nor no"),
        };
        Ok(Self { code: code(fields.need("code")?), name: fields.need("name")?.into(), pan, has_cross_margin })
    }
}

impl Client {
    pub const FIELDS: [&'static str; 6] = ["code", "name", "status", "pan", "broker_account", "trade_ids"];

    /// Several trade IDs stand in one field, with a space, a comma or a semicolon between them.
    pub fn read<'a>(field: impl Fn(&str) -> Option<&'a str>) -> Result<Self, Fault> {
        let fields = Fields(field);
        let (own_code, name) = (code(fields.need("code")?), fields.need("name")?.into());
        let status = match fields.need("status")?.to_lowercase().as_str() {
            "open" => ClientStatus::Open,
            "closed" => ClientStatus::Closed,
            _ => return fault("status", "the status is neither open nor closed"),
        };
        let ids = fields.text("trade_ids").unwrap_or("").split([' ', ';', ',']).filter(|i| !i.is_empty());
        let Some(trade_ids) = ids.map(TradeId::read).collect() else {
            return fault("trade_ids", "a trade ID names a segment that does not exist");
        };
        let broker_account = fields.text("broker_account").map(code);
        Ok(Self { code: own_code, name, status, pan: fields.pan()?, broker_account, trade_ids })
    }

    /// As `read` takes them.
    pub fn trade_ids_as_written(&self) -> String {
        self.trade_ids.iter().map(TradeId::as_written).collect::<Vec<_>>().join(" ")
    }
}

/// Everything that is wrong with the lists taken together, in words. Empty when they can be stored.
pub fn problems(accounts: &[BrokerAccount], clients: &[Client]) -> Vec<String> {
    let mut out = Vec::new();
    let mut pans: HashMap<&Pan, String> = HashMap::new();
    let mut account_codes: HashSet<&str> = HashSet::new();
    for a in accounts {
        if !account_codes.insert(&a.code) {
            out.push(format!("broker account {} is listed twice", a.code));
        }
        note_pan(&mut pans, &a.pan, format!("broker account {}", a.code), &mut out);
    }
    let mut codes: HashSet<&str> = HashSet::new();
    let mut trade_ids: HashMap<&TradeId, &str> = HashMap::new();
    for c in clients {
        if !codes.insert(&c.code) {
            out.push(format!("client {} is listed twice", c.code));
            continue;
        }
        out.extend(owner_problem(c, &account_codes));
        if let Some(pan) = &c.pan {
            note_pan(&mut pans, pan, format!("client {}", c.code), &mut out);
        }
        for id in &c.trade_ids {
            if let Some(other) = trade_ids.insert(id, &c.code) {
                out.push(if other == c.code {
                    format!("client {other} has the trade ID {id} twice")
                } else {
                    format!("clients {other} and {} both have the trade ID {id}", c.code)
                });
            }
        }
    }
    out
}

fn note_pan<'a>(pans: &mut HashMap<&'a Pan, String>, pan: &'a Pan, owner: String, out: &mut Vec<String>) {
    match pans.get(pan) {
        Some(other) => out.push(format!("{other} and {owner} both have the PAN ending in {pan}")),
        None => {
            pans.insert(pan, owner);
        }
    }
}

fn owner_problem(c: &Client, accounts: &HashSet<&str>) -> Option<String> {
    let problem = match (&c.pan, &c.broker_account) {
        (Some(_), Some(_)) => "has both a PAN and a broker account; keep one",
        (None, None) if c.status == ClientStatus::Open => "needs a PAN or a broker account",
        (None, Some(a)) if !accounts.contains(a.as_str()) => {
            return Some(format!("client {}: there is no broker account {a}", c.code));
        }
        _ if c.trade_ids.is_empty() && c.status == ClientStatus::Open => "needs a trade ID",
        _ => return None,
    };
    Some(format!("client {} {problem}", c.code))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(code: &str, pan: &str) -> BrokerAccount {
        BrokerAccount { code: code.into(), name: code.into(), pan: Pan::new(pan).unwrap(), has_cross_margin: false }
    }

    fn client(code: &str, pan: Option<&str>, broker_account: Option<&str>, trade_ids: &[&str]) -> Client {
        Client {
            code: code.into(),
            name: code.into(),
            status: ClientStatus::Open,
            pan: pan.map(|p| Pan::new(p).unwrap()),
            broker_account: broker_account.map(String::from),
            trade_ids: trade_ids.iter().map(|t| TradeId::everywhere(t)).collect(),
        }
    }

    const PAN_1: &str = "ABCDE1234F";
    const PAN_2: &str = "FGHIJ5678K";

    #[test]
    fn a_good_list_has_no_problems() {
        let clients = [client("C1", Some(PAN_1), None, &["T1", "T2"]), client("C2", None, Some("B1"), &["T3"])];
        assert_eq!(problems(&[account("B1", PAN_2)], &clients), Vec::<String>::new());
    }

    #[test]
    fn a_client_has_its_own_pan_or_a_broker_account_and_never_both() {
        let accounts = [account("B1", PAN_2)];
        let both = problems(&accounts, &[client("C1", Some(PAN_1), Some("B1"), &["T1"])]);
        assert_eq!(both, ["client C1 has both a PAN and a broker account; keep one"]);
        let neither = problems(&accounts, &[client("C1", None, None, &["T1"])]);
        assert_eq!(neither, ["client C1 needs a PAN or a broker account"]);
        let unknown = problems(&accounts, &[client("C1", None, Some("B9"), &["T1"])]);
        assert_eq!(unknown, ["client C1: there is no broker account B9"]);
    }

    #[test]
    fn a_closed_client_needs_neither_pan_nor_trade_id() {
        let closed = Client { status: ClientStatus::Closed, ..client("C1", None, None, &[]) };
        assert!(problems(&[], &[closed]).is_empty());
    }

    #[test]
    fn a_pan_belongs_to_one_client_or_broker_account_and_is_not_printed() {
        let found = problems(
            &[account("B1", PAN_1)],
            &[client("C1", Some(PAN_1), None, &["T1"]), client("C2", Some(PAN_2), None, &["T2"])],
        );
        assert_eq!(found, ["broker account B1 and client C1 both have the PAN ending in …234F"]);
        assert!(!format!("{:?}", account("B1", PAN_1)).contains(PAN_1));
    }

    #[test]
    fn a_trade_id_belongs_to_one_client() {
        let found =
            problems(&[], &[client("C1", Some(PAN_1), None, &["T1"]), client("C2", Some(PAN_2), None, &["T1"])]);
        assert_eq!(found, ["clients C1 and C2 both have the trade ID T1"]);
        let twice = problems(&[], &[client("C1", Some(PAN_1), None, &["T1", "T1"])]);
        assert_eq!(twice, ["client C1 has the trade ID T1 twice"]);
    }

    #[test]
    fn r13_two_clients_can_share_a_trade_id_in_different_segments_only() {
        let (mut one, mut other) = (client("C1", Some(PAN_1), None, &["T1"]), client("C2", Some(PAN_2), None, &[]));
        let on_mcx = TradeId { id: "T1".into(), segment: Some(Segment::Mcx) };
        other.trade_ids.push(on_mcx.clone());
        assert!(problems(&[], &[one.clone(), other.clone()]).is_empty());
        one.trade_ids.push(on_mcx);
        assert_eq!(problems(&[], &[one, other]), ["clients C1 and C2 both have the trade ID T1 in MCX"]);
    }

    #[test]
    fn a_line_that_cannot_be_used_names_its_field_and_trade_ids_are_written_as_they_are_read() {
        let read = |changed: &str, text: &'static str| {
            Client::read(|name| match name {
                name if name == changed => Some(text),
                "status" => Some("Open"),
                "pan" => Some(PAN_1),
                "broker_account" => None,
                "trade_ids" => Some("t1;mcx:T2, T3"),
                _ => Some(" c1 "),
            })
        };
        let good = read("", "").unwrap();
        assert_eq!((good.code.as_str(), good.name.as_str()), ("C1", "c1"));
        assert_eq!(good.trade_ids_as_written(), "T1 MCX:T2 T3");
        for (field, text) in [("code", ""), ("name", " "), ("status", "pending"), ("pan", "X"), ("trade_ids", "X:Y")] {
            assert_eq!(read(field, text).unwrap_err().field, field);
        }
    }

    #[test]
    fn a_pan_has_five_letters_four_digits_and_a_letter() {
        assert_eq!(Pan::new(" abcde1234f ").unwrap().in_full(), PAN_1);
        for bad in ["", "ABCDE1234", "ABCD11234F", "ABCDE12345", "ABCDE1234FF", "ÀBCDE123F"] {
            assert!(Pan::new(bad).is_none(), "{bad}");
        }
    }
}
