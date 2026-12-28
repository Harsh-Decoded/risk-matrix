//! Which underlying each contract depends on. One share is one underlying, however many exchanges list it.

use std::collections::HashMap;

use crate::domain::contract::{UnderlyingKind, UnderlyingName};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Underlying {
    pub kind: UnderlyingKind,
    pub symbol: String,
    pub isin: Option<String>,
}

/// Place of an underlying in the book.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Place(usize);

#[derive(Debug)]
struct Entry {
    /// `None` until the database has given one.
    id: Option<i64>,
    underlying: Underlying,
    changed: bool,
}

/// All underlyings, stored and new.
#[derive(Debug, Default)]
pub struct Underlyings {
    entries: Vec<Entry>,
    by_id: HashMap<i64, Place>,
    by_isin: HashMap<String, Place>,
    /// Only those without an ISIN: two shares may have the same symbol on two exchanges.
    by_symbol: HashMap<(UnderlyingKind, String), Place>,
    /// Shares by their token in the cash segment of one exchange.
    by_share_token: HashMap<i64, Place>,
    /// Whether this exchange's symbols name the shares.
    names_shares: bool,
}

impl Underlyings {
    /// `share_tokens` are the tokens and underlyings of one exchange's cash segment.
    pub fn new(
        stored: impl IntoIterator<Item = (i64, Underlying)>,
        share_tokens: impl IntoIterator<Item = (i64, i64)>,
        names_shares: bool,
    ) -> Self {
        let mut out = Self { names_shares, ..Self::default() };
        for (id, underlying) in stored {
            let place = out.add(underlying);
            out.entries[place.0].id = Some(id);
            out.by_id.insert(id, place);
        }
        for (token, id) in share_tokens {
            if let Some(place) = out.by_id.get(&id) {
                out.by_share_token.insert(token, *place);
            }
        }
        out
    }

    fn add(&mut self, underlying: Underlying) -> Place {
        let place = Place(self.entries.len());
        match &underlying.isin {
            Some(isin) => self.by_isin.insert(isin.clone(), place),
            None => self.by_symbol.insert((underlying.kind, underlying.symbol.clone()), place),
        };
        self.entries.push(Entry { id: None, underlying, changed: false });
        place
    }

    /// The underlying that a line of a contract file names. `current` is the one its contract has until now.
    pub fn find(&mut self, name: &UnderlyingName, current: Option<i64>) -> Place {
        let current = current.and_then(|id| self.by_id.get(&id).copied());
        match name {
            UnderlyingName::Share { isin: Some(isin), symbol } => {
                let place = self.share(isin, symbol, current);
                if self.names_shares && self.entries[place.0].underlying.symbol != *symbol {
                    self.entries[place.0].underlying.symbol = symbol.clone();
                    self.entries[place.0].changed = true;
                }
                place
            }
            UnderlyingName::Share { isin: None, symbol } => {
                current.unwrap_or_else(|| self.by_symbol(UnderlyingKind::Share, symbol))
            }
            UnderlyingName::ShareByToken { token, symbol } => token
                .and_then(|t| self.by_share_token.get(&t).copied())
                .or(current)
                .unwrap_or_else(|| self.by_symbol(UnderlyingKind::Share, symbol)),
            UnderlyingName::Other { kind, symbol } => self.by_symbol(*kind, symbol),
        }
    }

    fn share(&mut self, isin: &str, symbol: &str, current: Option<Place>) -> Place {
        if let Some(place) = self.by_isin.get(isin) {
            return *place;
        }
        // a split gives the share a new ISIN, and a share first met through its futures has none yet
        let without_isin = self.by_symbol.get(&(UnderlyingKind::Share, symbol.to_string())).copied();
        let Some(place) = current.or(without_isin) else {
            let isin = Some(isin.to_string());
            return self.add(Underlying { kind: UnderlyingKind::Share, symbol: symbol.to_string(), isin });
        };
        let entry = &mut self.entries[place.0];
        match entry.underlying.isin.replace(isin.to_string()) {
            Some(old) => self.by_isin.remove(&old),
            None => self.by_symbol.remove(&(UnderlyingKind::Share, entry.underlying.symbol.clone())),
        };
        entry.changed = true;
        self.by_isin.insert(isin.to_string(), place);
        place
    }

    fn by_symbol(&mut self, kind: UnderlyingKind, symbol: &str) -> Place {
        match self.by_symbol.get(&(kind, symbol.to_string())) {
            Some(place) => *place,
            None => self.add(Underlying { kind, symbol: symbol.to_string(), isin: None }),
        }
    }

    pub fn count_new(&self) -> usize {
        self.entries.iter().filter(|e| e.id.is_none()).count()
    }

    /// Gives every new underlying one of `ids` and returns them with it.
    pub fn number_new(&mut self, ids: Vec<i64>) -> Vec<(i64, &Underlying)> {
        let new: Vec<&mut Entry> = self.entries.iter_mut().filter(|e| e.id.is_none()).collect();
        assert_eq!(new.len(), ids.len(), "one id for each new underlying");
        new.into_iter()
            .zip(ids)
            .map(|(e, id)| {
                e.id = Some(id);
                e.changed = false;
                (id, &e.underlying)
            })
            .collect()
    }

    pub fn changed(&self) -> impl Iterator<Item = (i64, &Underlying)> {
        self.entries.iter().filter(|e| e.changed).filter_map(|e| Some((e.id?, &e.underlying)))
    }

    pub fn id(&self, place: Place) -> Option<i64> {
        self.entries[place.0].id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn share(symbol: &str, isin: Option<&str>) -> Underlying {
        Underlying { kind: UnderlyingKind::Share, symbol: symbol.into(), isin: isin.map(String::from) }
    }

    fn named(symbol: &str, isin: &str) -> UnderlyingName {
        UnderlyingName::Share { isin: Some(isin.into()), symbol: symbol.into() }
    }

    const ISIN: &str = "INE002A01018";
    const NEW_ISIN: &str = "INE002A01026";

    #[test]
    fn a_share_is_one_underlying_on_both_exchanges_and_for_its_futures() {
        let mut nse = Underlyings::new([(7, share("RELIANCE", Some(ISIN)))], [(2885, 7)], true);
        let future = UnderlyingName::ShareByToken { token: Some(2885), symbol: "RELIANCE".into() };
        let of_future = nse.find(&future, None);
        assert_eq!(nse.id(of_future), Some(7));
        let mut bse = Underlyings::new([(7, share("RELIANCE", Some(ISIN)))], [], false);
        let of_share = bse.find(&named("RELIND", ISIN), None);
        assert_eq!(bse.id(of_share), Some(7));
        assert_eq!(bse.changed().count(), 0, "BSE's symbol does not rename the share");
    }

    #[test]
    fn a_split_gives_the_share_a_new_isin_and_keeps_the_underlying() {
        let mut book = Underlyings::new([(7, share("ABC", Some(ISIN)))], [], true);
        let place = book.find(&named("ABC", NEW_ISIN), Some(7));
        assert_eq!(book.id(place), Some(7));
        assert_eq!(
            book.find(&named("ABC", NEW_ISIN), None),
            place,
            "the share's second series finds it by the new ISIN"
        );
        let changed: Vec<_> = book.changed().collect();
        assert_eq!(changed, [(7, &share("ABC", Some(NEW_ISIN)))]);
    }

    #[test]
    fn a_share_first_met_through_its_futures_gets_its_isin_later() {
        let mut book = Underlyings::new([], [], true);
        let future = UnderlyingName::ShareByToken { token: Some(1), symbol: "ABC".into() };
        let place = book.find(&future, None);
        assert_eq!(book.find(&named("ABC", ISIN), None), place);
        assert_eq!(book.number_new(vec![1]), [(1, &share("ABC", Some(ISIN)))]);
        assert_eq!(book.changed().count(), 0);
    }

    #[test]
    fn an_index_and_a_share_of_the_same_name_are_two() {
        let mut book = Underlyings::new([], [], true);
        let index = UnderlyingName::Other { kind: UnderlyingKind::Index, symbol: "X".into() };
        let one = book.find(&index, None);
        let two = book.find(&UnderlyingName::Share { isin: None, symbol: "X".into() }, None);
        assert_ne!(one, two);
        assert_eq!((book.find(&index, None), book.count_new()), (one, 2));
    }
}
