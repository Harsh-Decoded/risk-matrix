//! Finds out once, when a day is loaded, what each contract is to the others of its underlying.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use kernel::{Exchange, Segment, ist};
use reference::{Contract, Identity, Snapshot, UnderlyingKind, first_trades};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

use super::{Chain, CurveCell, Market, OptionRole, Place, Role, SegmentTable, Slot, SpotFrom};
use crate::domain::forward::Curve;

/// Of options on NSE and BSE.
const USUAL_PRICE_STEP: f64 = 0.05;

/// All contracts of one underlying on one exchange.
#[derive(Default)]
struct Group {
    /// With the rank of each: the lowest is the one that futures and options are about.
    shares: Vec<(u8, Slot)>,
    futures: Vec<(Timestamp, Slot)>,
    /// Prices at yesterday's close.
    yesterdays_spot: Option<Decimal>,
    yesterdays_futures: Vec<(Timestamp, f64)>,
    yesterday_at: Timestamp,
}

pub(super) fn market(day: Arc<Snapshot>) -> Market {
    let mut segments = HashMap::new();
    let mut slots = HashMap::new();
    let mut places: Vec<Place> = Vec::new();
    let mut groups: Vec<((Exchange, i64), Group)> = Vec::new();
    let mut group_of: HashMap<(Exchange, i64), usize> = HashMap::new();
    let mut chains: Vec<Chain> = Vec::new();
    let mut chain_of: HashMap<(usize, Timestamp), usize> = HashMap::new();

    for segment in Segment::ALL {
        let Some(table) = day.days.get(&segment) else { continue };
        let yesterday_at = close_before(&day, segment, table.date);
        let first = places.len() as u32;
        let mut tokens = HashMap::with_capacity(table.contracts().len());
        let mut identities = HashMap::new();
        for contract in table.contracts() {
            let slot = Slot(places.len() as u32);
            let key = (segment.exchange(), contract.underlying_id);
            let at = *group_of.entry(key).or_insert_with(|| {
                groups.push((key, Group::default()));
                groups.len() - 1
            });
            let expiry = day.calendar.expiry_moment(segment, &contract.identity);
            let role = match (&contract.identity, expiry) {
                (Identity::Option { strike, side, .. }, Some(expiry)) => {
                    let chain = *chain_of.entry((at, expiry)).or_insert_with(|| {
                        chains.push(Chain(Vec::new()));
                        chains.len() - 1
                    });
                    let strike = strike.to_f64().unwrap_or_default();
                    chains[chain].0.push((strike, slot));
                    let yesterday = yesterdays_price(contract);
                    let price_step = contract.terms.tick_size.and_then(|t| t.to_f64()).unwrap_or(USUAL_PRICE_STEP);
                    Role::Option(OptionRole { curve: at, chain, expiry, strike, side: *side, yesterday, price_step })
                }
                (Identity::Future { .. }, Some(expiry)) => {
                    groups[at].1.futures.push((expiry, slot));
                    Role::Future { curve: at, expiry }
                }
                _ => {
                    if let Some(rank) = rank(contract.identity.series()) {
                        groups[at].1.shares.push((rank, slot));
                    }
                    Role::Cash { curve: None }
                }
            };
            groups[at].1.note_yesterday(contract, &role, yesterday_at);
            tokens.insert(contract.terms.token, slot);
            if segment.exchange() == Exchange::Nse {
                identities.insert(contract.identity.clone(), slot);
            }
            slots.insert(contract.id, slot);
            places.push(Place { contract_id: contract.id, role, changes: 0.into(), held: Mutex::default() });
        }
        let (date, from) = (table.date, ist::at(table.date, 0, 0));
        let until = ist::at(date.tomorrow().expect("a day after"), 0, 0);
        let closes = day.calendar.hours(segment, date).map_or(from, |h| h.close);
        let slots = first..places.len() as u32;
        let trades = first_trades(date);
        segments.insert(segment, SegmentTable { date, from, trades, until, closes, tokens, identities, slots });
    }

    let mut curves = Vec::with_capacity(groups.len());
    let mut indexes = HashMap::new();
    let mut spot_shares: HashMap<i64, Vec<(u8, Slot)>> = HashMap::new();
    let mut spots = HashMap::new();
    for (at, ((exchange, underlying_id), mut group)) in groups.into_iter().enumerate() {
        let underlying = day.underlyings.get(&underlying_id);
        let kind = underlying.map(|u| u.kind);
        group.shares.sort_unstable();
        group.futures.sort_unstable();
        if let Some((_, share)) = group.shares.first() {
            places[share.0 as usize].role = Role::Cash { curve: Some(at) };
            // where a share trades on both exchanges, the price of NSE counts
            let later = if exchange == Exchange::Nse { 0 } else { 100 };
            let all = group.shares.iter().map(|(rank, slot)| (rank + later, *slot));
            spot_shares.entry(underlying_id).or_default().extend(all);
        }
        match (kind, exchange) {
            (Some(UnderlyingKind::Index), Exchange::Nse | Exchange::Bse) => {
                let symbol = underlying.map(|u| u.symbol.clone()).unwrap_or_default();
                indexes.insert((exchange, symbol), at);
                spots.insert(underlying_id, SpotFrom::Index(at));
            }
            // neither of these has a price of its own on the lines
            (Some(UnderlyingKind::Commodity | UnderlyingKind::Currency | UnderlyingKind::Index), _) => {
                let nearest_first = group.futures.iter().map(|(_, slot)| *slot).collect();
                spots.insert(underlying_id, SpotFrom::Contracts(nearest_first));
            }
            (Some(UnderlyingKind::Share) | None, _) => {}
        }
        let into_future = kind == Some(UnderlyingKind::Commodity);
        let yesterday = group.yesterday(Curve::new(group.futures.iter().map(|(expiry, _)| *expiry), into_future));
        curves.push(CurveCell {
            exchange,
            underlying_id,
            today: Mutex::new(yesterday.next_day()),
            yesterday,
            yesterday_at: group.yesterday_at,
            index_value: Mutex::default(),
        });
    }
    for (underlying_id, mut shares) in spot_shares {
        shares.sort_unstable();
        spots
            .entry(underlying_id)
            .or_insert_with(|| SpotFrom::Contracts(shares.into_iter().map(|(_, slot)| slot).collect()));
    }
    Market { day, segments, slots, places, curves, chains, indexes, spots, wanted: Mutex::default() }
}

/// When the segment last closed before `date`.
fn close_before(day: &Snapshot, segment: Segment, date: jiff::civil::Date) -> Timestamp {
    let before = day.calendar.previous_trading_day(segment, date);
    day.calendar.hours(segment, before).map_or_else(|| ist::at(before, 15, 30), |h| h.close)
}

/// Which of NSE's series is the ordinary share: EQ, or the ones that a share is moved to for a while. The others are
/// bonds, block trades and the like. BSE has no series.
fn rank(series: Option<&str>) -> Option<u8> {
    match series {
        None | Some("EQ") => Some(0),
        Some("BE" | "BZ") => Some(1),
        Some("SM" | "ST" | "SZ") => Some(2),
        _ => None,
    }
}

/// The settlement price is better than the closing price: for an option without trades the exchange calculates it.
fn yesterdays_price(contract: &Contract) -> Option<f64> {
    let closing = contract.closing.as_ref()?;
    closing.settlement.or(closing.close)?.to_f64()
}

impl Group {
    fn note_yesterday(&mut self, contract: &Contract, role: &Role, at: Timestamp) {
        self.yesterday_at = at;
        let Some(closing) = &contract.closing else { return };
        match role {
            Role::Cash { .. } => {}
            Role::Future { expiry, .. } => {
                self.yesterdays_spot = self.yesterdays_spot.or(closing.underlying);
                self.yesterdays_futures.extend(yesterdays_price(contract).map(|price| (*expiry, price)));
            }
            Role::Option(_) => self.yesterdays_spot = self.yesterdays_spot.or(closing.underlying),
        }
    }

    fn yesterday(&self, mut curve: Curve) -> Curve {
        if let Some(spot) = self.yesterdays_spot.and_then(|s| s.to_f64()) {
            curve.spot_moved(spot, self.yesterday_at);
        }
        for (expiry, price) in &self.yesterdays_futures {
            curve.future_moved(*expiry, *price, self.yesterday_at);
        }
        curve
    }
}
