//! Whose trades come under an ID. The same ID can be one client's in one segment and another client's elsewhere.

use std::collections::HashMap;

use kernel::Segment;

use crate::domain::client::Client;

/// Clients are named by their place in a list.
#[derive(Debug, Default)]
pub struct Owners {
    codes: HashMap<String, usize>,
    ids: HashMap<String, Vec<(Option<Segment>, usize)>>,
}

impl Owners {
    pub fn new(clients: &[Client]) -> Self {
        let mut out = Self::default();
        for (at, client) in clients.iter().enumerate() {
            out.add(&client.code, at);
            for id in &client.trade_ids {
                out.ids.entry(id.id.clone()).or_default().push((id.segment, at));
            }
        }
        out
    }

    pub fn add(&mut self, code: &str, client: usize) {
        self.codes.insert(code.to_string(), client);
    }

    pub fn with_code(&self, code: &str) -> Option<usize> {
        self.codes.get(code).copied()
    }

    /// Whose trade it is that an order system reports under `id`. An ID that nobody has can be a client's code.
    pub fn of_trade(&self, id: &str, segment: Option<Segment>) -> Option<usize> {
        self.under(id, segment).or_else(|| self.with_code(id))
    }

    /// Whom the broker's file means: it can name a client by its code, or by an ID that it trades under.
    pub fn of_line(&self, code: &str, segment: Option<Segment>) -> Option<usize> {
        let own = segment.and_then(|segment| self.find(code, Some(segment)));
        own.or_else(|| self.with_code(code)).or_else(|| self.under(code, segment))
    }

    /// Every client who has this code, or this ID somewhere, once.
    pub fn everybody_under(&self, code: &str) -> Vec<usize> {
        let ids = self.ids.get(code).into_iter().flatten().map(|(_, client)| *client);
        let mut found: Vec<usize> = ids.chain(self.with_code(code)).collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// The client who has the ID for this segment, or else the one who has it for all of them. Without a segment it can
    /// only be found when there is no doubt.
    fn under(&self, id: &str, segment: Option<Segment>) -> Option<usize> {
        let own = segment.and_then(|segment| self.find(id, Some(segment)));
        own.or_else(|| self.find(id, None)).or_else(|| match (segment, self.ids.get(id)?.as_slice()) {
            (None, [(_, first), others @ ..]) if others.iter().all(|(_, client)| client == first) => Some(*first),
            _ => None,
        })
    }

    fn find(&self, id: &str, segment: Option<Segment>) -> Option<usize> {
        self.ids.get(id)?.iter().find(|(of, _)| *of == segment).map(|(_, client)| *client)
    }
}

#[cfg(test)]
mod tests {
    use kernel::Segment::{BseFo, Mcx, NseFo};

    use super::*;
    use crate::domain::client::{ClientStatus, TradeId};

    type Ids = [(&'static str, Option<Segment>)];

    fn owners(clients: &[(&str, &Ids)]) -> Owners {
        let client = |(code, ids): &(&str, &Ids)| Client {
            code: code.to_string(),
            name: String::new(),
            status: ClientStatus::Open,
            pan: None,
            broker_account: None,
            trade_ids: ids.iter().map(|(id, segment)| TradeId { id: id.to_string(), segment: *segment }).collect(),
        };
        Owners::new(&clients.iter().map(client).collect::<Vec<_>>())
    }

    #[test]
    fn t6_an_id_belongs_to_whoever_names_the_segment_and_otherwise_to_whoever_names_none() {
        let owners = owners(&[("A", &[("T1", None)]), ("B", &[("T1", Some(Mcx))]), ("C", &[("T2", Some(NseFo))])]);
        assert_eq!([NseFo, BseFo, Mcx].map(|s| owners.of_trade("T1", Some(s))), [Some(0), Some(0), Some(1)]);
        assert_eq!([NseFo, Mcx].map(|s| owners.of_trade("T2", Some(s))), [Some(2), None]);
        assert_eq!(owners.of_trade("T3", Some(NseFo)), None);
    }

    #[test]
    fn t6_without_a_segment_an_id_is_only_found_when_there_is_no_doubt() {
        let owners = owners(&[
            ("A", &[("T1", None)]),
            ("B", &[("T1", Some(Mcx))]),
            ("C", &[("T2", Some(NseFo)), ("T2", Some(BseFo)), ("T3", Some(NseFo))]),
            ("D", &[("T3", Some(Mcx))]),
        ]);
        assert_eq!(["T1", "T2", "T3"].map(|id| owners.of_trade(id, None)), [Some(0), Some(2), None]);
        assert_eq!(owners.everybody_under("T2"), [2]);
        assert_eq!(owners.everybody_under("T3"), [2, 3]);
    }

    #[test]
    fn t6_a_trade_goes_by_the_id_first_and_a_line_of_the_broker_by_the_code() {
        let owners = owners(&[("X", &[]), ("B", &[("X", None), ("Y", None)])]);
        assert_eq!((owners.of_trade("X", Some(NseFo)), owners.of_line("X", Some(NseFo))), (Some(1), Some(0)));
        assert_eq!((owners.of_trade("B", None), owners.of_line("Y", None)), (Some(1), Some(1)));
    }
}
