//! What a day's contract file changes: which contracts are the ones we know, which are new, and which are gone.

use std::collections::{HashMap, HashSet};

use crate::domain::contract::{ContractLine, Identity, Terms};

/// A contract as it is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub id: i64,
    pub identity: Identity,
    pub isin: Option<String>,
    /// The latest terms. None are left when the only file that had the contract was corrected and has it no longer.
    pub terms: Option<Terms>,
    /// Whether the contract was in the last file.
    pub listed: bool,
}

impl Known {
    fn token(&self) -> Option<i64> {
        self.terms.as_ref().map(|t| t.token)
    }
}

/// A line of the file that belongs to a known contract.
#[derive(Debug, PartialEq, Eq)]
pub struct Kept {
    pub id: i64,
    /// Position in the lines given.
    pub line: usize,
    /// The terms differ from the stored ones, or the contract had left the file and is back.
    pub new_terms: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub kept: Vec<Kept>,
    /// Positions in the lines given.
    pub new: Vec<usize>,
}

/// How a line of any exchange file names a contract.
#[derive(Debug, Clone, Copy)]
pub struct Named<'a> {
    pub identity: &'a Identity,
    pub token: i64,
    pub isin: Option<&'a str>,
}

pub fn compare(known: &[Known], lines: &[ContractLine]) -> Changes {
    let named: Vec<Named> =
        lines.iter().map(|l| Named { identity: &l.identity, token: l.terms.token, isin: l.isin() }).collect();
    let mut out = Changes::default();
    for (line, hit) in recognise(known, &named).into_iter().enumerate() {
        match hit {
            Some(at) => {
                let k = &known[at];
                out.kept.push(Kept {
                    id: k.id,
                    line,
                    new_terms: !k.listed || k.terms.as_ref() != Some(&lines[line].terms),
                });
            }
            None => out.new.push(line),
        }
    }
    out
}

/// Which known contract each line means, as a position in `known`. No contract is given to two lines.
///
/// A contract with an expiry is the same when its terms of trade are the same: name, expiry, strike, side. A share can
/// be renamed, change its ISIN after a split, or get a new token. It is the same as long as two of the three stay.
pub fn recognise(known: &[Known], lines: &[Named]) -> Vec<Option<usize>> {
    let index = Index::new(known);
    let mut found: Vec<Option<usize>> = vec![None; lines.len()];
    let mut taken: HashSet<usize> = HashSet::with_capacity(lines.len());
    // full agreement first, or a renamed share could take the place of one that did not change
    for wanted in [3, 2] {
        for (n, line) in lines.iter().enumerate() {
            if found[n].is_some() {
                continue;
            }
            if let Some(at) = index.candidates(line, known, wanted).find(|at| !taken.contains(at)) {
                taken.insert(at);
                found[n] = Some(at);
            }
        }
    }
    found
}

struct Index<'k> {
    identity: HashMap<&'k Identity, usize>,
    share_token: HashMap<i64, usize>,
    share_isin: HashMap<&'k str, Vec<usize>>,
}

impl<'k> Index<'k> {
    fn new(known: &'k [Known]) -> Self {
        let mut identity: HashMap<&Identity, usize> = HashMap::with_capacity(known.len());
        let mut share_token: HashMap<i64, usize> = HashMap::new();
        let mut share_isin: HashMap<&str, Vec<usize>> = HashMap::new();
        for (at, k) in known.iter().enumerate() {
            // of two shares that had the same name one after the other, the listed one counts
            if k.listed || !identity.contains_key(&k.identity) {
                identity.insert(&k.identity, at);
            }
            if let Identity::Cash { .. } = k.identity {
                if let Some(token) = k.token()
                    && (k.listed || !share_token.contains_key(&token))
                {
                    share_token.insert(token, at);
                }
                if let Some(isin) = &k.isin {
                    share_isin.entry(isin).or_default().push(at);
                }
            }
        }
        Self { identity, share_token, share_isin }
    }

    /// Known contracts that agree with a line in at least `wanted` of identity, token and ISIN.
    fn candidates<'a>(
        &'a self,
        line: &'a Named,
        known: &'a [Known],
        wanted: usize,
    ) -> impl Iterator<Item = usize> + 'a {
        let is_share = matches!(line.identity, Identity::Cash { .. });
        let same_token = self.share_token.get(&line.token).filter(|_| is_share);
        let same_isin = line.isin.and_then(|i| self.share_isin.get(i)).into_iter().flatten().filter(move |_| is_share);
        self.identity.get(line.identity).into_iter().chain(same_token).chain(same_isin).copied().filter(move |&at| {
            let k = &known[at];
            let agree = [
                k.identity == *line.identity,
                k.token() == Some(line.token),
                k.isin.is_some() && k.isin.as_deref() == line.isin,
            ];
            !is_share || agree.into_iter().filter(|a| *a).count() >= wanted
        })
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::Decimal;

    use super::*;
    use crate::domain::contract::{Side, UnderlyingKind, UnderlyingName};

    fn terms(token: i64, lot_size: i64) -> Terms {
        Terms {
            token,
            name: None,
            lot_size,
            multiplier: Decimal::ONE,
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        }
    }

    fn share(symbol: &str, token: i64, isin: &str) -> ContractLine {
        ContractLine {
            identity: Identity::Cash { symbol: symbol.into(), series: Some("EQ".into()) },
            terms: terms(token, 1),
            underlying: UnderlyingName::Share { isin: Some(isin.into()), symbol: symbol.into() },
        }
    }

    fn call(strike: i64, token: i64, lot_size: i64) -> ContractLine {
        ContractLine {
            identity: Identity::Option {
                symbol: "NIFTY".into(),
                expiry: date(2026, 12, 29),
                strike: Decimal::from(strike),
                side: Side::Call,
            },
            terms: terms(token, lot_size),
            underlying: UnderlyingName::Other { kind: UnderlyingKind::Index, symbol: "NIFTY".into() },
        }
    }

    fn known(id: i64, line: &ContractLine) -> Known {
        Known {
            id,
            identity: line.identity.clone(),
            isin: line.isin().map(String::from),
            terms: Some(line.terms.clone()),
            listed: true,
        }
    }

    #[test]
    fn a_contract_keeps_its_number_when_token_and_lot_change() {
        let before = [known(1, &call(25000, 111, 75)), known(2, &call(25100, 112, 75))];
        // the exchange gave the first contract's token to the second
        let after = [call(25100, 111, 65), call(25000, 113, 75)];
        let c = compare(&before, &after);
        assert_eq!(c.kept, [Kept { id: 2, line: 0, new_terms: true }, Kept { id: 1, line: 1, new_terms: true }]);
        assert!(c.new.is_empty());
    }

    #[test]
    fn an_unchanged_contract_gets_no_new_terms_and_an_unknown_one_is_new() {
        let c = compare(&[known(1, &call(25000, 111, 75))], &[call(25000, 111, 75), call(25200, 114, 75)]);
        assert_eq!(c.kept, [Kept { id: 1, line: 0, new_terms: false }]);
        assert_eq!(c.new, [1]);
    }

    #[test]
    fn a_contract_that_comes_back_is_the_same_contract() {
        let gone = Known { listed: false, ..known(1, &call(25000, 111, 75)) };
        assert_eq!(compare(&[gone], &[call(25000, 111, 75)]).kept, [Kept { id: 1, line: 0, new_terms: true }]);
    }

    #[test]
    fn a_renamed_share_keeps_its_number() {
        let before = [known(1, &share("ZOMATO", 5097, "INE758T01015"))];
        let c = compare(&before, &[share("ETERNAL", 5097, "INE758T01015")]);
        assert_eq!(c.kept.len(), 1);
        assert_eq!(c.kept[0].id, 1);
    }

    #[test]
    fn a_split_changes_the_isin_and_not_the_number() {
        let before = [known(1, &share("ABC", 10, "INE000A01010"))];
        assert_eq!(compare(&before, &[share("ABC", 10, "INE000A01028")]).kept[0].id, 1);
    }

    #[test]
    fn a_name_used_again_by_another_company_is_a_new_contract() {
        let before = [known(1, &share("ABC", 10, "INE000A01010"))];
        assert_eq!(compare(&before, &[share("ABC", 77, "INE999Z01011")]).new, [0]);
    }

    #[test]
    fn a_renamed_share_does_not_push_out_one_that_did_not_change() {
        let before = [known(1, &share("OLD", 10, "INE000A01010")), known(2, &share("NEW", 20, "INE000B01018"))];
        // a line that agrees with contract 2 in token and ISIN stands before contract 2's own line
        let after = [share("OTHER", 20, "INE000B01018"), share("NEW", 20, "INE000B01018")];
        let c = compare(&before, &after);
        assert_eq!(c.kept, [Kept { id: 2, line: 1, new_terms: false }]);
        assert_eq!(c.new, [0]);
    }

    #[test]
    fn two_series_of_one_share_are_two_contracts() {
        let eq = share("ABC", 10, "INE000A01010");
        let mut be = share("ABC", 11, "INE000A01010");
        be.identity = Identity::Cash { symbol: "ABC".into(), series: Some("BE".into()) };
        assert_eq!(compare(&[known(1, &eq)], &[eq.clone(), be]).new, [1]);
    }
}
