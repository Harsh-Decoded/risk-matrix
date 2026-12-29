//! The files of the exchanges and of the desk, read into one form. Nothing here opens a file: the bytes are given.
//!
//! Every line of a file is counted once, as usable, left out on purpose, or bad. So the counts always add up to the
//! number of lines in the file.

pub mod bse;
pub mod clients;
pub mod closing_prices;
pub mod company_actions;
pub mod funds;
pub mod holidays;
pub mod index_closes;
pub mod mcx;
pub mod nse;
pub mod other_names;
pub mod special_sessions;
pub mod table;

pub use table::text;

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashSet};
use std::hash::Hash;

use jiff::civil::Date;
use kernel::Segment;

use crate::domain::contract::{ContractLine, Identity};

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum FileProblem {
    #[error("the file is empty")]
    Empty,
    #[error("the file has no column {0}")]
    NoColumn(String),
    #[error("the file cannot be read: {0}")]
    Unreadable(String),
}

/// Why a line gives nothing. The reason names the kind of fault without the line's own values, so that equal faults
/// are counted together and nothing personal reaches a log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The line is fine and we do not want it.
    LeftOut(String),
    /// The line should have given something.
    Bad(String),
}

pub(crate) fn bad<T>(reason: impl Into<String>) -> Result<T, Refusal> {
    Err(Refusal::Bad(reason.into()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Count {
    pub lines: usize,
    pub first_line: u64,
}

/// Refused lines, counted by reason.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Refused(BTreeMap<String, Count>);

impl Refused {
    pub fn add(&mut self, reason: String, line: u64) {
        match self.0.entry(reason) {
            Entry::Occupied(mut e) => e.get_mut().lines += 1,
            Entry::Vacant(e) => {
                e.insert(Count { lines: 1, first_line: line });
            }
        }
    }

    pub fn total(&self) -> usize {
        self.0.values().map(|c| c.lines).sum()
    }

    pub fn reasons(&self) -> impl Iterator<Item = (&str, Count)> {
        self.0.iter().map(|(reason, count)| (reason.as_str(), *count))
    }
}

/// What a file gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lines<T> {
    pub good: Vec<T>,
    /// Where each good line stands in the file.
    places: Vec<u64>,
    pub left_out: Refused,
    pub bad: Refused,
}

impl<T> Default for Lines<T> {
    fn default() -> Self {
        Self { good: Vec::new(), places: Vec::new(), left_out: Refused::default(), bad: Refused::default() }
    }
}

impl<T> Lines<T> {
    pub fn add(&mut self, line: u64, read: Result<T, Refusal>) {
        match read {
            Ok(item) => {
                self.good.push(item);
                self.places.push(line);
            }
            Err(Refusal::LeftOut(reason)) => self.left_out.add(reason, line),
            Err(Refusal::Bad(reason)) => self.bad.add(reason, line),
        }
    }

    /// Takes back good lines for which `refusal` finds something against them.
    pub fn check(&mut self, mut refusal: impl FnMut(&T) -> Option<Refusal>) {
        let read = std::mem::take(&mut self.good).into_iter().zip(std::mem::take(&mut self.places));
        for (item, line) in read {
            let result = refusal(&item).map_or(Ok(item), Err);
            self.add(line, result);
        }
    }

    /// Keeps the first of several lines with the same key. Lines without a key all stay.
    fn refuse_repeats<K: Hash + Eq>(&mut self, reason: &str, key: impl Fn(&T) -> Option<K>) {
        let mut seen = HashSet::with_capacity(self.good.len());
        self.check(|item| {
            let repeated = key(item).is_some_and(|k| !seen.insert(k));
            repeated.then(|| Refusal::Bad(reason.to_string()))
        });
    }

    pub fn total(&self) -> usize {
        self.good.len() + self.left_out.total() + self.bad.total()
    }
}

/// The contract file of a segment for trading on `day`. In one file a token and a contract stand once.
pub fn contracts(segment: Segment, day: Date, bytes: &[u8]) -> Result<Lines<ContractLine>, FileProblem> {
    let mut lines = match segment {
        Segment::NseCash => nse::cash(bytes),
        Segment::NseFo => nse::fo(bytes),
        Segment::NseCurrency => nse::currency(bytes),
        Segment::BseCash => bse::cash(bytes),
        Segment::BseFo => bse::fo(bytes),
        Segment::Mcx => mcx::contracts(bytes),
    }?;
    lines.check(|l| {
        let expired = l.identity.expiry().is_some_and(|e| e < day);
        expired.then(|| Refusal::LeftOut("expired before this day".into()))
    });
    lines.refuse_repeats("the token stands on an earlier line too", |l| Some(l.terms.token));
    lines.refuse_repeats("the contract stands on an earlier line too", |l| match &l.identity {
        // told apart by token and ISIN
        Identity::Cash { .. } => None,
        other => Some(other.clone()),
    });
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn a_token_or_a_contract_that_comes_twice_counts_once() {
        let text = "FinInstrmId,UndrlygFinInstrmId,FinInstrmNm,TckrSymb,XpryDt,StrkPric,OptnTp,MinLot,BidIntrvl\n\
                    1,9,FUTIDX,NIFTY,1483021800,-1,XX,65,5\n\
                    1,9,OPTIDX,NIFTY,1483021800,2500000,CE,65,5\n\
                    2,9,FUTIDX,NIFTY,1483021800,-1,XX,65,5\n\
                    3,9,OPTIDX,NIFTY,1483021800,2500000,PE,65,5\n";
        let lines = contracts(Segment::NseFo, date(2026, 12, 29), text.as_bytes()).unwrap();
        let tokens: Vec<i64> = lines.good.iter().map(|l| l.terms.token).collect();
        assert_eq!((tokens, lines.total()), (vec![1, 3], 4));
        let found: Vec<_> = lines.bad.reasons().map(|(r, c)| (r, c.first_line)).collect();
        assert_eq!(
            found,
            [("the contract stands on an earlier line too", 4), ("the token stands on an earlier line too", 3)]
        );
        let after = contracts(Segment::NseFo, date(2027, 1, 1), text.as_bytes()).unwrap();
        assert_eq!((after.good.len(), after.left_out.total()), (0, 4), "all expired before the day");
    }
}
