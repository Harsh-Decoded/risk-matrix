//! Whose trades come under an ID. The same ID can be one client's in one segment and another client's elsewhere.

use std::collections::HashMap;

use kernel::Segment;
use reference::TradeId;

/// Clients are named by their place in a list.
#[derive(Debug, Default)]
pub struct Owners(HashMap<String, Vec<(Option<Segment>, usize)>>);

impl Owners {
    pub fn new<'a>(ids: impl Iterator<Item = (&'a TradeId, usize)>) -> Self {
        let mut out: HashMap<String, Vec<_>> = HashMap::new();
        for (id, client) in ids {
            out.entry(id.id.clone()).or_default().push((id.segment, client));
        }
        Self(out)
    }

    /// The client who has the ID for this segment, or else the one who has it for all of them. Without a segment it can
    /// only be found when there is no doubt.
    pub fn of(&self, id: &str, segment: Option<Segment>) -> Option<usize> {
        let own = segment.and_then(|segment| self.only_in(id, segment));
        own.or_else(|| self.find(id, None)).or_else(|| match (segment, self.0.get(id)?.as_slice()) {
            (None, [(_, first), others @ ..]) if others.iter().all(|(_, client)| client == first) => Some(*first),
            _ => None,
        })
    }

    /// The client who has the ID for this segment by name.
    pub fn only_in(&self, id: &str, segment: Segment) -> Option<usize> {
        self.find(id, Some(segment))
    }

    /// Every client who has the ID somewhere.
    pub fn all(&self, id: &str) -> impl Iterator<Item = usize> {
        self.0.get(id).into_iter().flatten().map(|(_, client)| *client)
    }

    fn find(&self, id: &str, segment: Option<Segment>) -> Option<usize> {
        self.0.get(id)?.iter().find(|(of, _)| *of == segment).map(|(_, client)| *client)
    }
}

#[cfg(test)]
mod tests {
    use kernel::Segment::{BseFo, Mcx, NseFo};

    use super::*;

    fn owners(ids: &[(&str, Option<Segment>, usize)]) -> Owners {
        let ids: Vec<_> =
            ids.iter().map(|(id, segment, at)| (TradeId { id: id.to_string(), segment: *segment }, *at)).collect();
        Owners::new(ids.iter().map(|(id, at)| (id, *at)))
    }

    #[test]
    fn t6_an_id_belongs_to_whoever_names_the_segment_and_otherwise_to_whoever_names_none() {
        let owners = owners(&[("T1", None, 0), ("T1", Some(Mcx), 1), ("T2", Some(NseFo), 2)]);
        assert_eq!([NseFo, BseFo, Mcx].map(|s| owners.of("T1", Some(s))), [Some(0), Some(0), Some(1)]);
        assert_eq!([NseFo, Mcx].map(|s| owners.of("T2", Some(s))), [Some(2), None]);
        assert_eq!(owners.of("T3", Some(NseFo)), None);
    }

    #[test]
    fn t6_without_a_segment_an_id_is_only_found_when_there_is_no_doubt() {
        let owners = owners(&[
            ("T1", None, 0),
            ("T1", Some(Mcx), 1),
            ("T2", Some(NseFo), 2),
            ("T2", Some(BseFo), 2),
            ("T3", Some(NseFo), 2),
            ("T3", Some(Mcx), 3),
        ]);
        assert_eq!(["T1", "T2", "T3"].map(|id| owners.of(id, None)), [Some(0), Some(2), None]);
    }
}
