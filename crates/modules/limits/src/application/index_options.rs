//! What everybody holds in the options of an index, against what the exchanges and the desk allow.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::{Check, Segment, State, ist};
use market_data::Market;
use positions::Live;
use reference::{Identity, Snapshot, UnderlyingKind, in_words};
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
use rust_decimal::{Decimal, dec};

use crate::application::round::has_all_positions;
use crate::domain::alert::{About, Finding, Reason, Severity, Subject};
use crate::domain::client::Checked;
use crate::domain::holders::Holders;
use crate::domain::index_options::delta::IndexOption;
use crate::domain::index_options::limits::{IndexLimits, IndexLook, IndexSide};
use crate::domain::index_options::watch::{self, Window};
use crate::domain::index_options::words::Measured;
use crate::domain::limit::{Scope, USUAL_WARNING};

/// On the status page.
const NAME: &str = "Index options";
const SEGMENTS: [Segment; 2] = [Segment::NseFo, Segment::BseFo];

/// Annual volatilities by the symbol of the index, 0.12 for 12 %, and the day at whose end they were worked out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Volatility {
    pub of: Option<Date>,
    pub by_symbol: HashMap<String, f64>,
}

/// What one holder has in the options of one index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexPosition {
    /// The code of the client, or of the broker account whose clients count as one.
    pub who: Arc<str>,
    /// The permanent number of the index.
    pub underlying: i64,
    pub symbol: Arc<str>,
    /// Calls bought and puts sold, in futures.
    pub long: Decimal,
    /// Calls sold and puts bought, in futures. Not below zero.
    pub short: Decimal,
    /// Of the index. `None` until it has a value today.
    pub price: Option<Decimal>,
    /// Empty without a value of the index.
    pub sides: Vec<IndexUsage>,
    /// Our own deltas count, because the exchange has no volatility for the index.
    pub is_estimate: bool,
}

/// How much of a limit it uses, in rupees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexUsage {
    pub side: IndexSide,
    pub value: Decimal,
    /// At any moment of the day.
    pub limit: Decimal,
    pub limit_at_the_end: Decimal,
    /// The worse one of both limits.
    pub severity: Option<Severity>,
}

/// By holder, index and side: when it was over the limit in the last minutes.
pub type Windows = HashMap<(Arc<str>, i64, IndexSide), Window>;

type ByHolder = BTreeMap<Arc<str>, Checked>;
/// By holder and index.
type HeldBy = BTreeMap<(Arc<str>, i64), Held>;

/// What one look found.
pub struct IndexRound {
    /// `None` while the exchanges do not look at random moments. Then what was found before stays.
    pub during_the_day: Option<ByHolder>,
    /// `None` until the day comes to its end.
    pub at_the_end: Option<ByHolder>,
    pub positions: Vec<IndexPosition>,
    pub windows: Windows,
    pub checks: Vec<Check>,
}

/// The options that one holder has in one index.
#[derive(Default)]
struct Held {
    long: f64,
    short: f64,
    expires_today: bool,
    /// Options whose delta nobody knows.
    unknown: usize,
}

/// All that the checks go by besides positions and prices.
pub struct IndexOptions {
    day: Date,
    previous: Date,
    /// `None` on a day without futures and options.
    opens: Option<Timestamp>,
    options: HashMap<i64, IndexOption>,
    symbols: BTreeMap<i64, Arc<str>>,
    volatility: Volatility,
    limits: IndexLimits,
    holders: Holders,
    /// Whom and what the desk's lines name that they cannot be for.
    unknown: Vec<String>,
}

impl IndexOptions {
    pub fn new(snapshot: &Snapshot, day: Date, limits: IndexLimits, volatility: Volatility) -> Self {
        let mut options = HashMap::new();
        let mut symbols: BTreeMap<i64, Arc<str>> = BTreeMap::new();
        for (segment, of) in SEGMENTS.iter().filter_map(|s| Some((*s, snapshot.days.get(s)?))) {
            for contract in of.contracts() {
                let Identity::Option { strike, side, .. } = &contract.identity else { continue };
                let index = contract.underlying_id;
                let underlying = snapshot.underlyings.get(&index).filter(|u| u.kind == UnderlyingKind::Index);
                let expiry = snapshot.calendar.expiry_moment(segment, &contract.identity);
                if let (Some(underlying), Some(expiry)) = (underlying, expiry) {
                    symbols.entry(index).or_insert_with(|| underlying.symbol.as_str().into());
                    let strike = strike.to_f64().unwrap_or_default();
                    options.insert(contract.id, IndexOption { index, side: *side, strike, expiry });
                }
            }
        }
        let trades = |segment: &Segment| snapshot.days.get(segment).is_some_and(|d| d.date == day);
        let hours = SEGMENTS.iter().filter(|s| trades(s)).find_map(|s| snapshot.calendar.hours(*s, day));
        let holders = Holders::new(snapshot);
        Self {
            day,
            previous: snapshot.calendar.previous_trading_day(Segment::NseFo, day),
            opens: hours.map(|h| h.open),
            unknown: unknown(&limits, snapshot, &holders, &symbols),
            options,
            symbols,
            volatility,
            limits,
            holders,
        }
    }

    /// Compares everybody's options with the limits. `windows` are those that the last look gave.
    pub fn look(&self, live: &Live, market: Option<&Market>, now: Timestamp, mut windows: Windows) -> IndexRound {
        let Some(opens) = self.opens else {
            let checks = vec![Check::new(NAME, State::Ok, "no futures and options trade today")];
            return IndexRound { during_the_day: None, at_the_end: None, positions: vec![], windows, checks };
        };
        // The random looks end when the closing auction of the shares begins. The last one is announced for the time
        // from 14:45, and has no second one. What is left at the end counts with the closing value of the index, which
        // the auction gives.
        let [last_look, auction, closed] = [(14, 45), (15, 30), (16, 0)].map(|(h, m)| ist::at(self.day, h, m));
        let has_second_look = (opens <= now && now < auction).then_some(now < last_look);
        let end = if now < closed { Severity::Warning } else { Severity::Breach };
        let end = (now >= last_look).then_some(end);

        let prices: HashMap<i64, Decimal> =
            self.symbols.keys().filter_map(|index| Some((*index, market?.spot(*index)?))).collect();
        let (mut held, scopes) = self.held(live, &prices, now.min(auction), now);
        for (who, index, _) in windows.keys() {
            held.entry((Arc::clone(who), *index)).or_default();
        }

        let mut during_the_day = ByHolder::new();
        let mut at_the_end = ByHolder::new();
        let mut positions = Vec::new();
        for ((who, index), held) in held {
            let is_held = held.long > 0.0 || held.short > 0.0 || held.unknown > 0;
            let symbol = &self.symbols.get(&index).cloned().unwrap_or_default();
            let price = prices.get(&index).copied();
            let is_estimate = is_held && !self.volatility.by_symbol.contains_key(&**symbol);
            let mut position = IndexPosition {
                who: Arc::clone(&who),
                underlying: index,
                symbol: Arc::clone(symbol),
                long: futures(held.long),
                short: futures(held.short),
                price,
                sides: Vec::new(),
                is_estimate,
            };
            let scope = scopes.get(&who).cloned().unwrap_or_else(|| Scope::Client(who.to_string()));
            for side in IndexSide::ALL {
                let of_day = Reason::IndexOptions(side, IndexLook::DuringTheDay);
                let of_end = Reason::IndexOptions(side, IndexLook::EndOfDay);
                if held.unknown > 0 || (is_held && price.is_none()) {
                    during_the_day.entry(Arc::clone(&who)).or_default().unsure.push(of_day);
                    at_the_end.entry(Arc::clone(&who)).or_default().unsure.push(of_end);
                }
                let price = if is_held { price } else { Some(Decimal::ZERO) };
                let Some(price) = price else { continue };
                let count = match side {
                    IndexSide::Net => (position.long - position.short).abs(),
                    IndexSide::Long => position.long,
                    IndexSide::Short => position.short,
                };
                let (value, limit) = (count * price, |look| self.limits.of(&scope, symbol, side, look));
                let expires_today = held.expires_today;
                let mut measured = Measured {
                    index: symbol,
                    side,
                    value,
                    limit: limit(IndexLook::DuringTheDay),
                    is_estimate,
                    expires_today,
                };
                let subject = |reason| Subject { who: Arc::clone(&who), reason, about: About::Underlying(index) };
                let mut usage = IndexUsage {
                    side,
                    value,
                    limit: measured.limit,
                    limit_at_the_end: limit(IndexLook::EndOfDay),
                    severity: None,
                };
                if let Some(has_second_look) = has_second_look {
                    let key = (Arc::clone(&who), index, side);
                    let mut window = windows.remove(&key).unwrap_or_default();
                    let state = window.see(now, measured.is_over(), has_second_look);
                    if state != watch::State::Within {
                        windows.insert(key, window);
                    }
                    if let Some((severity, message)) = found(&measured, state) {
                        usage.severity = Some(severity);
                        let finding = Finding { subject: subject(of_day), severity, message };
                        during_the_day.entry(Arc::clone(&who)).or_default().findings.push(finding);
                    }
                }
                measured.limit = usage.limit_at_the_end;
                if let Some(severity) = end.filter(|_| measured.is_over()) {
                    usage.severity = usage.severity.max(Some(severity));
                    let message = match severity {
                        Severity::Warning => measured.too_much_to_keep(),
                        Severity::Breach => measured.at_the_end(),
                    };
                    let finding = Finding { subject: subject(of_end), severity, message };
                    at_the_end.entry(Arc::clone(&who)).or_default().findings.push(finding);
                }
                position.sides.push(usage);
            }
            if is_held {
                positions.push(position);
            }
        }
        for client in live.book().clients.iter().filter(|c| !has_all_positions(live.book(), &c.client)) {
            for (look, checked) in
                [(IndexLook::DuringTheDay, &mut during_the_day), (IndexLook::EndOfDay, &mut at_the_end)]
            {
                let checked = checked.entry(Arc::clone(self.holders.of(&client.client))).or_default();
                checked.unsure.extend(IndexSide::ALL.map(|side| Reason::IndexOptions(side, look)));
            }
        }
        IndexRound {
            during_the_day: has_second_look.map(|_| during_the_day),
            at_the_end: end.map(|_| at_the_end),
            checks: self.checks(&positions),
            positions,
            windows,
        }
    }

    /// What everybody holds, and for whom a limit on it has to be entered. Deltas are those of the moment `at`.
    fn held(
        &self,
        live: &Live,
        prices: &HashMap<i64, Decimal>,
        at: Timestamp,
        now: Timestamp,
    ) -> (HeldBy, HashMap<Arc<str>, Scope>) {
        let delta = |id: i64, option: &IndexOption| {
            let volatility = self.volatility.by_symbol.get(&**self.symbols.get(&option.index)?);
            match (volatility, prices.get(&option.index).and_then(ToPrimitive::to_f64)) {
                (Some(volatility), Some(price)) => Some(option.delta(price, *volatility, at)),
                _ => live.greeks(id).map(|g| g.delta),
            }
        };
        let mut deltas: HashMap<i64, Option<f64>> = HashMap::new();
        let mut out = HeldBy::new();
        let mut scopes = HashMap::new();
        for client in &live.book().clients {
            for holding in &client.holdings {
                let Some(option) = self.options.get(&holding.contract) else { continue };
                let quantity = holding.net();
                // an option that has ended is no position any more
                if quantity == 0 || option.expiry <= now {
                    continue;
                }
                let who = self.holders.of(&client.client);
                scopes.entry(Arc::clone(who)).or_insert_with(|| self.holders.scope_of(&client.client));
                let held = out.entry((Arc::clone(who), option.index)).or_default();
                held.expires_today |= ist::from_utc(option.expiry).date() == self.day;
                match *deltas.entry(holding.contract).or_insert_with(|| delta(holding.contract, option)) {
                    None => held.unknown += 1,
                    Some(delta) if delta * quantity as f64 > 0.0 => held.long += delta * quantity as f64,
                    Some(delta) => held.short -= delta * quantity as f64,
                }
            }
        }
        (out, scopes)
    }

    fn checks(&self, positions: &[IndexPosition]) -> Vec<Check> {
        let holders: HashSet<&Arc<str>> = positions.iter().map(|p| &p.who).collect();
        let estimated: BTreeSet<&str> = positions.iter().filter(|p| p.is_estimate).map(|p| &*p.symbol).collect();
        let count = match holders.len() {
            0 => "nobody holds any".to_string(),
            1 => "1 holder".into(),
            more => format!("{more} holders"),
        };
        let problem = match self.volatility.of {
            _ if positions.is_empty() => None,
            None => Some("no volatility of the exchange is loaded, so our own deltas count".to_string()),
            Some(of) if of < self.previous => {
                Some(format!("the volatility of {} is in use, because there is no newer one", in_words(of)))
            }
            Some(_) if !estimated.is_empty() => {
                let symbols = Vec::from_iter(estimated).join(", ");
                Some(format!("the exchange has no volatility for {symbols}, so our own deltas count"))
            }
            Some(_) => None,
        };
        let mut out = vec![match problem {
            None => Check::new(NAME, State::Ok, count),
            Some(problem) => Check::new(NAME, State::Warning, format!("{count}; {problem}")),
        }];
        if let Some(first) = self.unknown.first() {
            let detail = format!("{} lines are for nobody or nothing we can use, first {first}", self.unknown.len());
            out.push(Check::new("Own limits for index options", State::Warning, detail));
        }
        out
    }
}

fn unknown(
    limits: &IndexLimits,
    snapshot: &Snapshot,
    holders: &Holders,
    symbols: &BTreeMap<i64, Arc<str>>,
) -> Vec<String> {
    let clients: HashSet<&str> = snapshot.clients.iter().map(|c| c.code.as_str()).collect();
    let accounts: HashSet<&str> = snapshot.broker_accounts.iter().map(|a| a.code.as_str()).collect();
    let of_line = |scope: &Scope| match scope {
        Scope::Client(code) if !clients.contains(code.as_str()) => Some(format!("client {code}")),
        Scope::Client(code) => match holders.scope_of(code) {
            Scope::BrokerAccount(account) => {
                Some(format!("client {code}, whose options count for broker account {account}"))
            }
            _ => None,
        },
        Scope::BrokerAccount(code) if !accounts.contains(code.as_str()) => Some(format!("broker account {code}")),
        Scope::BrokerAccount(_) | Scope::Everyone => None,
    };
    let of_index = |index: &str| {
        let is_known = symbols.values().any(|s| **s == *index);
        (!is_known).then(|| format!("index {index}"))
    };
    let lines = limits.0.iter();
    lines.filter_map(|l| of_line(&l.scope).or_else(|| l.index.as_deref().and_then(of_index))).collect()
}

fn found(measured: &Measured<'_>, state: watch::State) -> Option<(Severity, String)> {
    let is_near = measured.value > Decimal::ZERO && measured.share().is_none_or(|share| share >= USUAL_WARNING);
    match state {
        watch::State::Within => is_near.then(|| (Severity::Warning, measured.near())),
        watch::State::LikelyBreach { .. } => Some((Severity::Breach, measured.during_the_day(state))),
        watch::State::Over { .. } | watch::State::Back { .. } => {
            Some((Severity::Warning, measured.during_the_day(state)))
        }
    }
}

/// A hundredth of a unit of an index is worth less than a thousand rupees.
fn futures(count: f64) -> Decimal {
    Decimal::from_f64(count).map_or(dec!(0), |c| c.round_dp(2))
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use jiff::civil::date;
    use market_data::{Greeks, News, Quote, VolatilityFrom};
    use positions::{Opening, OpeningLine};
    use reference::{
        BrokerAccount, Client, ClientStatus, Contract, DayState, Pan, SegmentDay, Side, Terms, Underlying,
    };

    use super::*;
    use crate::domain::index_options::limits::IndexLimitLine;

    const DAY: Date = date(2026, 12, 29);
    const BEFORE: Date = date(2026, 12, 28);
    const ALPHA: i64 = 1;
    const BETA: i64 = 2;
    /// So deep in the money that they count like futures.
    const CALL: i64 = 10;
    const PUT: i64 = 11;
    const OF_BETA: i64 = 20;
    const EXPIRES_TODAY: i64 = 12;
    const OF_A_SHARE: i64 = 30;
    /// 25 crore, with the index at 25,000.
    const LOT: i64 = 10_000;

    fn option(id: i64, underlying_id: i64, side: Side, expiry: Date) -> Contract {
        let strike = if side == Side::Call { dec!(1) } else { dec!(1000000) };
        let terms = Terms {
            token: id,
            name: None,
            lot_size: 1,
            multiplier: Decimal::ONE,
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        };
        let identity = Identity::Option { symbol: format!("U{underlying_id}"), expiry, strike, side };
        Contract { id, identity, terms, underlying_id, closing: None }
    }

    /// `X` and `Y` belong to one broker account.
    fn snapshot(contracts: Vec<Contract>) -> Arc<Snapshot> {
        let client = |code: &str, account: Option<&str>| Client {
            code: code.into(),
            name: String::new(),
            status: ClientStatus::Open,
            pan: None,
            broker_account: account.map(Into::into),
            trade_ids: vec![],
        };
        let pan = Pan::new("ABCDE1234S").unwrap();
        let account = BrokerAccount { code: "S1".into(), name: String::new(), pan, has_cross_margin: false };
        let underlying = |kind, symbol: &str| Underlying { kind, symbol: symbol.into(), isin: None };
        Arc::new(Snapshot {
            days: [(Segment::NseFo, SegmentDay::new(DAY, DayState::Ready, contracts))].into(),
            underlyings: [
                (ALPHA, underlying(UnderlyingKind::Index, "ALPHA")),
                (BETA, underlying(UnderlyingKind::Index, "BETA")),
                (3, underlying(UnderlyingKind::Share, "SHARE")),
            ]
            .into(),
            clients: vec![client("A", None), client("B", None), client("X", Some("S1")), client("Y", Some("S1"))],
            broker_accounts: vec![account],
            ..Snapshot::default()
        })
    }

    fn usual() -> Arc<Snapshot> {
        let later = date(2027, 1, 28);
        snapshot(vec![
            option(CALL, ALPHA, Side::Call, later),
            option(PUT, ALPHA, Side::Put, later),
            option(EXPIRES_TODAY, ALPHA, Side::Call, DAY),
            option(OF_BETA, BETA, Side::Call, later),
            option(OF_A_SHARE, 3, Side::Call, later),
        ])
    }

    fn live(snapshot: &Arc<Snapshot>, held: &[(&str, i64, i64)]) -> Live {
        let line = |(client, contract, quantity): &(&str, i64, i64)| OpeningLine {
            client: client.to_string(),
            contract: *contract,
            quantity: *quantity,
            cost: dec!(1),
        };
        let opening =
            Opening { day: DAY, lines: held.iter().map(line).collect(), booked: vec![], unrecognised: vec![] };
        Live::new(Arc::clone(snapshot), &opening, &[], &Default::default(), None)
    }

    /// The desk and the market over a day. The value of both indices is 25,000.
    struct Desk {
        options: IndexOptions,
        market: Market,
        live: Live,
        windows: Windows,
    }

    impl Desk {
        fn new(held: &[(&str, i64, i64)]) -> Self {
            Self::with(held, vec![])
        }

        fn with(held: &[(&str, i64, i64)], lines: Vec<IndexLimitLine>) -> Self {
            let snapshot = usual();
            let by_symbol = [("ALPHA".to_string(), 0.12), ("BETA".to_string(), 0.12)].into();
            let volatility = Volatility { of: Some(BEFORE), by_symbol };
            let desk = Self {
                options: IndexOptions::new(&snapshot, DAY, IndexLimits(lines), volatility),
                market: Market::new(Arc::clone(&snapshot)),
                live: live(&snapshot, held),
                windows: Windows::default(),
            };
            for symbol in ["ALPHA", "BETA"] {
                let news = News::Index { symbol: symbol.into(), value: dec!(25000) };
                desk.market.take(Segment::NseFo, &news, ist::at(DAY, 9, 30));
            }
            desk
        }

        fn at(&mut self, hour: i8, minute: i8) -> IndexRound {
            let now = ist::at(DAY, hour, minute);
            let round = self.options.look(&self.live, Some(&self.market), now, std::mem::take(&mut self.windows));
            self.windows = round.windows.clone();
            round
        }
    }

    fn found(holders: &Option<ByHolder>) -> Vec<(&str, IndexSide, Severity, &str)> {
        let all = holders.iter().flatten().flat_map(|(who, c)| c.findings.iter().map(move |f| (who, f)));
        let side = |reason| match reason {
            Reason::IndexOptions(side, _) => side,
            other => panic!("{other:?}"),
        };
        all.map(|(who, f)| (&**who, side(f.subject.reason), f.severity, f.message.as_str())).collect()
    }

    #[test]
    fn r25_positions_of_one_tax_number_are_netted_and_each_index_counts_by_itself() {
        // of one account: 6,000 crore bought in calls, and 1,250 crore bought in puts
        let mut desk = Desk::new(&[
            ("X", CALL, 240 * LOT),
            ("Y", PUT, 50 * LOT),
            ("A", CALL, 150 * LOT),
            ("A", OF_BETA, 150 * LOT),
            ("B", OF_A_SHARE, 900 * LOT),
        ]);
        let round = desk.at(10, 0);
        let message = "ALPHA options, net: ₹4,750 crore, 95 % of the ₹5,000 crore allowed";
        assert_eq!(found(&round.during_the_day), [("S1", IndexSide::Net, Severity::Warning, message)]);
        let held: Vec<_> = round.positions.iter().map(|p| (&*p.who, &*p.symbol, p.long, p.short)).collect();
        let (lots, none) = (|n: i64| Decimal::from(n * LOT), dec!(0));
        let expected =
            [("A", "ALPHA", lots(150), none), ("A", "BETA", lots(150), none), ("S1", "ALPHA", lots(240), lots(50))];
        assert_eq!(held, expected);
        let of_account: Vec<_> =
            round.positions[2].sides.iter().map(|u| (u.value, u.limit, u.limit_at_the_end)).collect();
        let crore = |n: i64| Decimal::from(n) * dec!(10000000);
        assert_eq!(
            of_account,
            [
                (crore(4750), crore(5000), crore(1500)),
                (crore(6000), crore(10000), crore(10000)),
                (crore(1250), crore(10000), crore(10000)),
            ]
        );
        assert_eq!((round.checks.len(), round.checks[0].state), (1, State::Ok));
        assert_eq!(round.checks[0].detail, "2 holders");
    }

    #[test]
    fn r25_a_lower_limit_of_the_desk_counts() {
        let crores = [None, Some(dec!(3000)), None, None];
        let line = IndexLimitLine { scope: Scope::BrokerAccount("S1".into()), index: Some("ALPHA".into()), crores };
        let mut desk = Desk::with(&[("X", CALL, 140 * LOT), ("A", CALL, 140 * LOT)], vec![line]);
        let round = desk.at(10, 0);
        let of_long: Vec<_> = found(&round.during_the_day).iter().map(|(who, side, ..)| (*who, *side)).collect();
        assert_eq!(of_long, [("S1", IndexSide::Long)]);
    }

    #[test]
    fn r26_a_position_over_a_limit_is_a_likely_breach_after_15_minutes_or_from_14_45() {
        let mut desk = Desk::new(&[("A", CALL, 210 * LOT)]);
        let severity = |round: &IndexRound| found(&round.during_the_day).first().map(|f| f.2);
        assert!(desk.at(9, 0).during_the_day.is_none(), "nobody looks before the market opens");
        assert_eq!(severity(&desk.at(10, 0)), Some(Severity::Warning));
        assert_eq!(severity(&desk.at(10, 14)), Some(Severity::Warning));
        let round = desk.at(10, 15);
        assert_eq!([severity(&round), round.positions[0].sides[0].severity], [Some(Severity::Breach); 2]);
        // sold: within again, and forgotten once no second look can come
        desk.live = live(&usual(), &[]);
        assert_eq!(severity(&desk.at(10, 16)), Some(Severity::Warning));
        assert_eq!(severity(&desk.at(10, 31)), None);
        assert!(desk.windows.is_empty());
        desk.live = live(&usual(), &[("A", CALL, 210 * LOT)]);
        assert_eq!(severity(&desk.at(14, 44)), Some(Severity::Warning));
        assert_eq!(severity(&desk.at(14, 45)), Some(Severity::Breach));
        assert!(desk.at(15, 30).during_the_day.is_none(), "what was found stays after the last look");
    }

    #[test]
    fn r27_what_is_left_is_judged_after_the_close_and_named_while_it_can_still_be_sold() {
        let mut desk = Desk::new(&[("A", CALL, 50 * LOT), ("A", EXPIRES_TODAY, 50 * LOT), ("B", CALL, 60 * LOT)]);
        assert!(desk.at(14, 44).at_the_end.is_none());
        let round = desk.at(14, 45);
        let message = "ALPHA options, net: ₹2,500 crore; only ₹1,500 crore may be left at the end of the day";
        assert_eq!(found(&round.at_the_end), [("A", IndexSide::Net, Severity::Warning, message)]);
        assert!(found(&round.during_the_day).is_empty());
        let round = desk.at(15, 30);
        assert!(found(&round.at_the_end).is_empty(), "options that have ended are no position");
        desk.live = live(&usual(), &[("A", CALL, 61 * LOT), ("B", CALL, 60 * LOT)]);
        let round = desk.at(16, 0);
        let message = "ALPHA options, net: ₹1,525 crore at the end of the day, ₹1,500 crore allowed: a likely breach";
        assert_eq!(found(&round.at_the_end), [("A", IndexSide::Net, Severity::Breach, message)]);
    }

    #[test]
    fn e5_without_a_volatility_of_the_exchange_our_own_delta_counts_as_an_estimate() {
        let mut desk = Desk::new(&[("A", CALL, 300 * LOT)]);
        desk.options.volatility = Volatility::default();
        // nobody knows a delta
        let round = desk.at(10, 0);
        let checked = &round.during_the_day.as_ref().unwrap()["A"];
        assert_eq!((checked.findings.len(), checked.unsure.len()), (0, 3));
        let greeks = Greeks {
            volatility: 0.12,
            volatility_from: VolatilityFrom::LastTrade,
            underlying_traded_today: true,
            delta: 0.8,
            gamma: 0.0,
            theta: 0.0,
            vega: 0.0,
            theoretical: dec!(1),
        };
        let quote = Quote { last: Some(dec!(1)), traded_today: true, greeks: Some(greeks), ..Quote::default() };
        desk.live.revalue(&Market::made_up(usual(), [(CALL, quote)]));
        let round = desk.at(10, 1);
        let message = found(&round.during_the_day)[0].3;
        assert!(message.contains("₹6,000 crore of ₹5,000 crore") && message.contains("an estimate"), "{message}");
        assert!(round.positions[0].is_estimate);
        assert!(round.checks[0].detail.contains("our own deltas count"), "{}", round.checks[0].detail);
        desk.options.volatility.of = Some(date(2026, 12, 24));
        desk.options.volatility.by_symbol.insert("ALPHA".into(), 0.12);
        assert!(desk.at(10, 2).checks[0].detail.contains("24 Dec 2026"));
    }

    #[test]
    fn e3_without_a_value_of_the_index_an_alert_stays_and_nothing_is_certain() {
        let mut desk = Desk::new(&[("A", CALL, 210 * LOT), ("B", OF_BETA, LOT)]);
        desk.market = Market::new(usual());
        let round = desk.at(10, 0);
        let during = round.during_the_day.unwrap();
        assert!(during.values().all(|c| c.findings.is_empty() && c.unsure.len() == 3) && during.len() == 2);
        assert!(round.positions.iter().all(|p| p.price.is_none() && p.sides.is_empty()));
    }

    #[test]
    fn e1_a_line_of_the_desk_that_can_never_count_is_named() {
        let line = |scope, index: Option<&str>| IndexLimitLine {
            scope,
            index: index.map(Into::into),
            crores: [Some(dec!(1)), None, None, None],
        };
        let lines = vec![
            line(Scope::Everyone, None),
            line(Scope::Client("A".into()), Some("BETA")),
            line(Scope::BrokerAccount("S1".into()), None),
            line(Scope::Client("X".into()), None),
            line(Scope::Client("Z".into()), None),
            line(Scope::BrokerAccount("S2".into()), None),
            line(Scope::Everyone, Some("SHARE")),
        ];
        let desk = Desk::with(&[], lines);
        let expected =
            ["client X, whose options count for broker account S1", "client Z", "broker account S2", "index SHARE"];
        assert_eq!(desk.options.unknown, expected);
        let check = &desk.options.checks(&[])[1];
        assert_eq!((check.state, check.detail.contains("4 lines")), (State::Warning, true));
    }

    #[test]
    fn a_day_without_futures_and_options_has_nothing_to_check() {
        let options =
            IndexOptions::new(&usual(), DAY.tomorrow().unwrap(), IndexLimits::default(), Volatility::default());
        let round = options.look(&live(&usual(), &[]), None, ist::at(DAY, 10, 0), Windows::default());
        assert!(round.during_the_day.is_none() && round.at_the_end.is_none());
        assert_eq!(round.checks[0].state, State::Ok);
    }

    /// For the real figure: cargo test --release -p limits --lib within -- --nocapture
    #[test]
    fn a3_50_000_index_options_are_checked_within_15_milliseconds() {
        let contracts = 2_000;
        let of = |id: i64| {
            let mut option = option(id, ALPHA, if id % 2 == 0 { Side::Call } else { Side::Put }, date(2027, 1, 28));
            if let Identity::Option { strike, .. } = &mut option.identity {
                *strike = Decimal::from(20_000 + id * 5);
            }
            option
        };
        let snapshot = snapshot((0..contracts).map(of).collect());
        let codes: Vec<String> = (0..500).map(|c| format!("C{c}")).collect();
        let held: Vec<_> = (0..50_000)
            .map(|at| (codes[at as usize % 500].as_str(), (at / 500 * 7 + at % 500) % contracts, 75))
            .collect();
        let live = live(&snapshot, &held);
        let volatility = Volatility { of: Some(BEFORE), by_symbol: [("ALPHA".to_string(), 0.12)].into() };
        let options = IndexOptions::new(&snapshot, DAY, IndexLimits::default(), volatility);
        let market = Market::new(snapshot);
        let news = News::Index { symbol: "ALPHA".into(), value: dec!(25000) };
        market.take(Segment::NseFo, &news, ist::at(DAY, 9, 30));
        let mut windows = Windows::default();
        let mut longest = std::time::Duration::ZERO;
        for minute in 0..10 {
            let started = Instant::now();
            let round = options.look(&live, Some(&market), ist::at(DAY, 10, minute), windows);
            longest = longest.max(started.elapsed());
            assert_eq!(round.positions.len(), 500);
            windows = round.windows;
        }
        println!("50,000 index options: {longest:?} at most");
        if !cfg!(debug_assertions) {
            assert!(longest < std::time::Duration::from_millis(15), "{longest:?}");
        }
    }
}
