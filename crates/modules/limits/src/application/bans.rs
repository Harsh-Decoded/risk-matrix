//! Who holds futures and options in stocks of the ban period, and who added to them.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jiff::civil::Date;
use kernel::{Check, Segment, State};
use margin::{StoredFile, day_files};
use positions::Live;
use reference::{Identity, Snapshot, in_words};
use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;
use sqlx::PgPool;
use tokio::task::spawn_blocking;

use crate::adapters::database::{self, StoredBase};
use crate::adapters::delta_files::{self, DayDeltas, Names, SEGMENTS};
use crate::application::round::has_all_positions;
use crate::domain::alert::{About, Finding, Reason, Severity, Subject};
use crate::domain::ban::{ByClient, Delta, Judgement, judge, judge_day, together};
use crate::domain::ban_words::{BannedBy, Cost, holding, violation};
use crate::domain::client::Checked;
use crate::domain::holders::Holders;
use crate::domain::open_interest::MarketLine;

/// On the status page.
const NAME: &str = "Banned stocks";

/// A banned stock, with everybody who holds futures or options in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BannedStock {
    pub underlying: i64,
    pub symbol: Arc<str>,
    pub by: BannedBy,
    pub holders: Vec<BanHolder>,
}

/// What somebody has in a banned stock, against what may be held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BanHolder {
    /// The code of the client, or of the broker account whose clients count as one.
    pub who: Arc<str>,
    pub result: Judgement,
    /// Of what is too much. `None` when nothing is, and while nobody knows a price.
    pub cost: Option<Cost>,
}

/// The stocks that matter on a day, for the desk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BanStanding {
    pub banned: Vec<BannedStock>,
    /// Not banned, but close to it, with the share of the market-wide limit in %.
    pub near: Vec<(String, Decimal)>,
}

struct Stock {
    symbol: Arc<str>,
    by: BannedBy,
}

/// A base from an earlier day.
struct Earlier {
    symbol: Arc<str>,
    base: ByClient,
    /// Whether it is of the trading day before, so that the positions at its end are known.
    is_of_the_day_before: bool,
    /// Whether the exchange had banned the stock then, so that a violation costs a penalty.
    by: BannedBy,
}

/// All that the checks of a day's banned stocks go by, besides the positions.
pub struct Bans {
    pub day: Date,
    previous: Date,
    /// Why nobody can be checked, when there are no futures and options of the day.
    not_today: Option<(State, &'static str)>,
    /// The day of the exchange's list in use.
    list_of: Option<Date>,
    stocks: BTreeMap<i64, Stock>,
    /// Banned, but nothing trades in them.
    unknown: Vec<String>,
    earlier: BTreeMap<i64, Earlier>,
    /// The futures and options of these stocks, each with its stock.
    contracts: HashMap<i64, i64>,
    futures: HashSet<i64>,
    /// Those whose last day was the day before.
    ended: HashSet<i64>,
    today: DayDeltas,
    before: DayDeltas,
    /// Closing prices of the day before.
    closing: HashMap<i64, Decimal>,
    near: Vec<(String, Decimal)>,
    holders: Holders,
}

/// What one look at the positions found in the banned stocks.
pub struct BanRound {
    pub holders: BTreeMap<Arc<str>, Checked>,
    pub standing: BanStanding,
    /// What may be held today, by stock.
    pub bases: Vec<StoredBase>,
    pub checks: Vec<Check>,
}

/// Reads what is known of the banned stocks. SPAN files take seconds to read.
pub async fn read(db: PgPool, folder: PathBuf, snapshot: Arc<Snapshot>, day: Date) -> Result<Bans, sqlx::Error> {
    let mut db = db.acquire().await?;
    let previous = snapshot.calendar.previous_trading_day(Segment::NseFo, day);
    let newest = database::newest_ban_list(&mut db, day).await?;
    let own = database::read_own_bans(&mut db).await?;
    let market = database::read_open_interest(&mut db, day).await?;
    let bases = database::bases_before(&mut db, day).await?;
    let oldest = bases.iter().map(|b| b.day).min().unwrap_or(day);
    let lists = database::ban_lists(&mut db, oldest, day).await?;
    let expired = if bases.is_empty() {
        Snapshot::default()
    } else {
        reference::read_expired(&mut db, previous, day, HashMap::new()).await?
    };
    let files = day_files::stored(&mut db, previous, day).await?;
    drop(db);
    let lists = Lists { newest, own, lists, bases, market: market.map(|(_, lines)| lines).unwrap_or_default() };
    let work = move || {
        let (mut bans, contracts) = Bans::new(&snapshot, &expired, day, previous, lists);
        bans.read_files(&files, &folder, &contracts);
        bans
    };
    Ok(spawn_blocking(work).await.expect("the files of the banned stocks can be read"))
}

/// As they stand in the database.
struct Lists {
    newest: Option<(Date, Vec<String>)>,
    own: Vec<String>,
    /// All of the exchange's since the oldest base.
    lists: Vec<(Date, Vec<String>)>,
    bases: Vec<StoredBase>,
    market: Vec<MarketLine>,
}

impl Lists {
    fn banned_on(&self, day: Date, symbol: &str) -> bool {
        self.lists.iter().any(|(of, symbols)| *of == day && symbols.iter().any(|s| s == symbol))
    }

    /// Whether the stock never left the exchange's list since `day`. A day without a list says nothing.
    fn banned_ever_since(&self, day: Date, symbol: &str) -> bool {
        self.lists.iter().filter(|(of, _)| *of > day).all(|(_, symbols)| symbols.iter().any(|s| s == symbol))
    }
}

impl Bans {
    fn new<'a>(
        snapshot: &'a Snapshot,
        expired: &'a Snapshot,
        day: Date,
        previous: Date,
        mut lists: Lists,
    ) -> (Self, Names<'a>) {
        let contracts_of = |of: &'static [Segment]| {
            let days = [snapshot, expired].map(|s| &s.days);
            days.into_iter().flat_map(move |days| of.iter().filter_map(|s| Some((*s, days.get(s)?))))
        };
        let of_nse = contracts_of(&SEGMENTS[..1]).flat_map(|(_, day)| day.contracts());
        let underlyings: HashMap<&str, i64> = of_nse.map(|c| (c.identity.symbol(), c.underlying_id)).collect();

        let bases = std::mem::take(&mut lists.bases);
        let mut out = Self {
            day,
            previous,
            not_today: match snapshot.days.get(&Segment::NseFo) {
                Some(of) if of.date == day => None,
                _ if snapshot.calendar.closed(Segment::NseFo, day).is_some() => {
                    Some((State::Ok, "no futures and options trade today"))
                }
                _ => Some((State::Waiting, "they wait for the contracts of NSE F&O")),
            },
            list_of: lists.newest.as_ref().map(|(of, _)| *of),
            stocks: BTreeMap::new(),
            unknown: Vec::new(),
            earlier: BTreeMap::new(),
            contracts: HashMap::new(),
            futures: HashSet::new(),
            ended: expired.days.values().flat_map(|d| d.contracts()).map(|c| c.id).collect(),
            today: DayDeltas::default(),
            before: DayDeltas::default(),
            closing: HashMap::new(),
            near: Vec::new(),
            holders: Holders::new(snapshot),
        };
        let by_exchange = lists.newest.iter().flat_map(|(_, symbols)| symbols).map(|s| (s, BannedBy::Exchange));
        for (symbol, by) in lists.own.iter().map(|s| (s, BannedBy::Desk)).chain(by_exchange) {
            match underlyings.get(symbol.as_str()) {
                Some(id) => drop(out.stocks.insert(*id, Stock { symbol: symbol.as_str().into(), by })),
                None => out.unknown.push(symbol.clone()),
            }
        }
        for stored in bases {
            let Some(id) = underlyings.get(stored.symbol.as_str()) else { continue };
            let is_of_the_day_before = stored.day == previous;
            let goes_on = out
                .stocks
                .get(id)
                .is_some_and(|s| s.by == BannedBy::Desk || lists.banned_ever_since(stored.day, &stored.symbol));
            if is_of_the_day_before || goes_on {
                let by = match lists.banned_on(stored.day, &stored.symbol) {
                    true => BannedBy::Exchange,
                    false => BannedBy::Desk,
                };
                let symbol = stored.symbol.as_str().into();
                out.earlier.insert(*id, Earlier { symbol, base: stored.base, is_of_the_day_before, by });
            }
        }
        let is_banned = |symbol: &str| underlyings.get(symbol).is_some_and(|id| out.stocks.contains_key(id));
        let near = lists.market.iter().filter(|m| m.is_near_a_ban() && !is_banned(&m.symbol));
        out.near = near.map(|m| (m.symbol.clone(), m.share())).collect();

        let mut names = Names::new();
        for (segment, day) in contracts_of(&SEGMENTS) {
            for contract in day.contracts() {
                let id = contract.underlying_id;
                if out.stocks.contains_key(&id) || out.earlier.contains_key(&id) {
                    out.contracts.insert(contract.id, id);
                    names.insert((segment, &contract.identity), (contract.id, id));
                    if matches!(contract.identity, Identity::Future { .. }) {
                        out.futures.insert(contract.id);
                    }
                }
            }
        }
        for contract in snapshot.days.get(&Segment::NseCash).into_iter().flat_map(|d| d.contracts()) {
            let id = contract.underlying_id;
            let close = contract.closing.as_ref().and_then(|c| c.close);
            if let Some(close) = close
                && (out.stocks.contains_key(&id) || out.earlier.contains_key(&id))
            {
                out.closing.insert(id, close);
            }
        }
        (out, names)
    }

    fn read_files(&mut self, files: &[StoredFile], folder: &Path, names: &Names<'_>) {
        if !names.is_empty() {
            self.before = delta_files::read(files, folder, &[self.previous], names);
            // in the morning the day has none of its own yet
            self.today = delta_files::read(files, folder, &[self.day, self.previous], names);
        }
    }

    /// The futures and options of these stocks that somebody holds, by stock.
    fn held(&self, live: &Live, quantity: impl Fn(&positions::Holding) -> i64) -> BTreeMap<i64, ByClient> {
        let mut out: BTreeMap<i64, ByClient> = BTreeMap::new();
        for client in &live.book().clients {
            for holding in &client.holdings {
                let (Some(stock), quantity) = (self.contracts.get(&holding.contract), quantity(holding)) else {
                    continue;
                };
                if quantity != 0 {
                    let of_stock = out.entry(*stock).or_default();
                    of_stock.entry(Arc::clone(&client.client)).or_default().insert(holding.contract, quantity);
                }
            }
        }
        out
    }

    /// Compares everybody's positions with what they may hold.
    pub fn look(&self, live: &Live) -> BanRound {
        let mut out = BanRound {
            holders: BTreeMap::new(),
            standing: BanStanding { banned: Vec::new(), near: self.near.clone() },
            bases: Vec::new(),
            checks: Vec::new(),
        };
        if let Some((state, why)) = self.not_today {
            out.checks.push(Check::new(NAME, state, why));
            return out;
        }
        let future = |id: i64| self.futures.contains(&id).then_some(Delta::FUTURE);
        let of = |deltas: &DayDeltas, id: i64| {
            deltas.by_contract.get(&id).map(|of_one| Delta { of_one: *of_one, is_ours: false }).or_else(|| future(id))
        };
        let before = |id: i64| of(&self.before, id);
        let ours = |id: i64| Some(Delta { of_one: Decimal::from_f64(live.greeks(id)?.delta)?, is_ours: true });
        let today = |id: i64| of(&self.today, id).or_else(|| ours(id));

        let (mut carried, mut now) = (self.held(live, |h| h.carried), self.held(live, |h| h.net()));
        let mut not_judged = 0;
        let mut bases: HashMap<i64, ByClient> = HashMap::new();
        for (id, earlier) in &self.earlier {
            if !earlier.is_of_the_day_before {
                bases.insert(*id, earlier.base.clone());
                continue;
            }
            let closing = carried.get(id).cloned().unwrap_or_default();
            let judged = judge_day(&earlier.base, &closing, &self.holders, before, |c| self.ended.contains(&c));
            for (who, result) in judged.results {
                if result.unknown > 0 {
                    not_judged += 1;
                    out.holders.entry(who).or_default().unsure.push(Reason::AddedInBan);
                } else if result.is_violation() {
                    let price = self.closing.get(id).or_else(|| self.before.prices.get(id)).copied();
                    let message = violation(&earlier.symbol, earlier.by, &result, price, Some(self.previous));
                    let subject =
                        Subject { who: Arc::clone(&who), reason: Reason::AddedInBan, about: About::Underlying(*id) };
                    let finding = Finding { subject, severity: Severity::Breach, is_pressing: false, message };
                    out.holders.entry(who).or_default().findings.push(finding);
                }
            }
            bases.insert(*id, judged.next_base);
        }
        for (id, stock) in &self.stocks {
            let base = bases.remove(id).unwrap_or_else(|| carried.remove(id).unwrap_or_default());
            let positions = together(&now.remove(id).unwrap_or_default(), &self.holders);
            let allowed = together(&base, &self.holders);
            let price = self.today.prices.get(id).or_else(|| self.closing.get(id)).copied();
            let mut holders = Vec::new();
            for (who, held) in positions {
                let result = judge(allowed.get(&who).unwrap_or(&BTreeMap::new()), &held, today);
                let (severity, message) = if result.is_violation() {
                    (Severity::Breach, violation(&stock.symbol, stock.by, &result, price, None))
                } else {
                    (Severity::Warning, holding(&stock.symbol, stock.by, &result))
                };
                let subject = Subject { who: Arc::clone(&who), reason: Reason::Banned, about: About::Underlying(*id) };
                let checked = out.holders.entry(Arc::clone(&who)).or_default();
                checked.findings.push(Finding { subject, severity, is_pressing: false, message });
                if result.unknown > 0 {
                    checked.unsure.push(Reason::Banned);
                }
                let cost = result.is_violation().then(|| Cost::of(stock.by, &result, price)).flatten();
                holders.push(BanHolder { who, result, cost });
            }
            let (underlying, symbol) = (*id, Arc::clone(&stock.symbol));
            out.standing.banned.push(BannedStock { underlying, symbol, by: stock.by, holders });
            out.bases.push(StoredBase { day: self.day, symbol: stock.symbol.to_string(), base });
        }
        for client in live.book().clients.iter().filter(|c| !has_all_positions(live.book(), &c.client)) {
            let checked = out.holders.entry(Arc::clone(self.holders.of(&client.client))).or_default();
            checked.unsure.extend([Reason::AddedInBan, Reason::Banned]);
        }
        out.checks = self.checks(not_judged);
        out
    }

    fn checks(&self, not_judged: usize) -> Vec<Check> {
        let count = format!("{} banned, {} near a ban", self.stocks.len(), self.near.len());
        let mut out = vec![match self.list_of {
            Some(of) if of == self.day => Check::new(NAME, State::Ok, count),
            Some(of) => {
                let detail = format!("{count}; the list of {} is in use, because the day has none yet", in_words(of));
                Check::new(NAME, State::Warning, detail)
            }
            None => Check::new(NAME, State::Warning, format!("{count}; no list of the exchange is loaded")),
        }];
        if !self.unknown.is_empty() {
            let detail = format!("nothing trades in {}", self.unknown.join(", "));
            out.push(Check::new("Banned stocks nobody knows", State::Warning, detail));
        }
        if not_judged > 0 {
            let why = if self.before.has_files { "some options are not in the" } else { "there is no" };
            let detail = format!(
                "{not_judged} positions of {} cannot be judged, because {why} SPAN file of that day",
                in_words(self.previous)
            );
            out.push(Check::new("Ban period", State::Warning, detail));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use positions::{Opening, OpeningLine};
    use reference::{Client, ClientStatus, ClosingPrices, Contract, DayState, SegmentDay, Side, Terms};
    use rust_decimal::dec;

    use super::*;

    const DAY: Date = date(2026, 12, 30);
    const BEFORE: Date = date(2026, 12, 29);
    const EARLIER: Date = date(2026, 12, 28);

    const ALPHA: i64 = 1;
    const FUTURE: i64 = 10;
    const CALL: i64 = 11;
    /// Expired on the day before.
    const OLD_FUTURE: i64 = 12;
    const OF_BETA: i64 = 20;
    const SHARE: i64 = 30;

    fn contract(id: i64, underlying_id: i64, identity: Identity, close: Decimal) -> Contract {
        let terms = Terms {
            token: id,
            name: None,
            lot_size: 1,
            multiplier: Decimal::ONE,
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        };
        let closing = Some(ClosingPrices { close: Some(close), ..ClosingPrices::default() });
        Contract { id, identity, terms, underlying_id, closing }
    }

    fn future(id: i64, symbol: &str, underlying: i64, expiry: Date) -> Contract {
        contract(id, underlying, Identity::Future { symbol: symbol.into(), expiry }, dec!(1010))
    }

    /// `X` and `Y` belong to one broker account.
    fn snapshots() -> (Arc<Snapshot>, Snapshot) {
        let expiry = date(2027, 1, 28);
        let call = Identity::Option { symbol: "ALPHA".into(), expiry, strike: dec!(1000), side: Side::Call };
        let share = Identity::Cash { symbol: "ALPHA".into(), series: Some("EQ".into()) };
        let futures = [future(FUTURE, "ALPHA", ALPHA, expiry), future(OF_BETA, "BETA", 2, expiry)];
        let of_nse = futures.into_iter().chain([contract(CALL, ALPHA, call, dec!(40))]).collect();
        let client = |code: &str, account: Option<&str>| Client {
            code: code.into(),
            name: String::new(),
            status: ClientStatus::Open,
            pan: None,
            broker_account: account.map(Into::into),
            trade_ids: vec![],
        };
        let cash = SegmentDay::new(DAY, DayState::Ready, vec![contract(SHARE, ALPHA, share, dec!(1000))]);
        let today = Snapshot {
            days: [(Segment::NseFo, SegmentDay::new(DAY, DayState::Ready, of_nse)), (Segment::NseCash, cash)].into(),
            clients: vec![client("A", None), client("B", None), client("X", Some("S1")), client("Y", Some("S1"))],
            ..Snapshot::default()
        };
        let ended = vec![future(OLD_FUTURE, "ALPHA", ALPHA, BEFORE)];
        let expired = Snapshot {
            days: [(Segment::NseFo, SegmentDay::new(DAY, DayState::Closed, ended))].into(),
            ..Snapshot::default()
        };
        (Arc::new(today), expired)
    }

    fn symbols(of: &[&str]) -> Vec<String> {
        of.iter().map(ToString::to_string).collect()
    }

    fn banned_today(of: &[&str]) -> Lists {
        let list = (DAY, symbols(of));
        Lists { newest: Some(list.clone()), own: vec![], lists: vec![list], bases: vec![], market: vec![] }
    }

    fn base(day: Date, of: &[(&str, i64, i64)]) -> StoredBase {
        let mut base = ByClient::new();
        for (client, contract, quantity) in of {
            base.entry(Arc::from(*client)).or_default().insert(*contract, *quantity);
        }
        StoredBase { day, symbol: "ALPHA".into(), base }
    }

    /// The exchange's file gives the call a delta of 0.5.
    fn bans(lists: Lists) -> Bans {
        let (today, expired) = snapshots();
        let mut bans = Bans::new(&today, &expired, DAY, BEFORE, lists).0;
        let deltas = || DayDeltas { has_files: true, by_contract: [(CALL, dec!(0.5))].into(), prices: [].into() };
        (bans.today, bans.before) = (deltas(), deltas());
        bans.today.prices.insert(ALPHA, dec!(1020));
        bans
    }

    fn live(held: &[(&str, i64, i64)]) -> Live {
        let line = |(client, contract, quantity): &(&str, i64, i64)| OpeningLine {
            client: client.to_string(),
            contract: *contract,
            quantity: *quantity,
            cost: dec!(1),
        };
        let opening =
            Opening { day: DAY, lines: held.iter().map(line).collect(), booked: vec![], unrecognised: vec![] };
        Live::new(snapshots().0, &opening, &[], &Default::default(), None)
    }

    fn found(round: &BanRound) -> Vec<(&str, Reason, Severity, &str)> {
        let all = round.holders.iter().flat_map(|(who, checked)| checked.findings.iter().map(move |f| (who, f)));
        all.map(|(who, f)| (&**who, f.subject.reason, f.severity, f.message.as_str())).collect()
    }

    #[test]
    fn r16_who_holds_a_banned_stock_is_warned_from_the_first_day() {
        let round =
            bans(banned_today(&["ALPHA"])).look(&live(&[("A", FUTURE, 1000), ("A", CALL, 500), ("B", OF_BETA, 5)]));
        let message = "ALPHA is in the ban period: 1,250 bought in futures, up to 1,250 allowed";
        assert_eq!(found(&round), [("A", Reason::Banned, Severity::Warning, message)]);
        assert_eq!(round.bases, [base(DAY, &[("A", FUTURE, 1000), ("A", CALL, 500)])]);
        assert_eq!((round.standing.banned.len(), round.standing.banned[0].holders.len()), (1, 1));
        assert_eq!(round.standing.banned[0].holders[0].cost, None, "nothing is too much");
        assert_eq!(round.checks[0].state, State::Ok);
        assert!(found(&bans(banned_today(&["BETA"])).look(&live(&[("A", FUTURE, 1000)]))).is_empty());
    }

    #[test]
    fn r18_a_position_beyond_the_base_is_a_breach_with_its_likely_penalty() {
        // the program did not run on the day before, and the stock was banned all the time
        let lists = Lists { bases: vec![base(EARLIER, &[("A", FUTURE, 400)])], ..banned_today(&["ALPHA"]) };
        let round = bans(lists).look(&live(&[("A", FUTURE, 1000)]));
        let message = "ALPHA is in the ban period: 1,000 bought in futures, 600 more than the 400 allowed; \
                       worth ₹6,12,000, likely penalty ₹6,120";
        assert_eq!(found(&round), [("A", Reason::Banned, Severity::Breach, message)]);
        let cost = Cost { value: dec!(612_000), penalty: Some(dec!(6_120)) };
        assert_eq!(round.standing.banned[0].holders[0].cost, Some(cost));
    }

    #[test]
    fn r18_after_a_day_without_the_ban_a_new_one_starts_with_a_new_base() {
        let mut lists = Lists { bases: vec![base(EARLIER, &[("A", FUTURE, 400)])], ..banned_today(&["ALPHA"]) };
        lists.lists.push((BEFORE, vec![]));
        let round = bans(lists).look(&live(&[("A", FUTURE, 1000)]));
        assert_eq!(found(&round)[0].2, Severity::Warning);
    }

    #[test]
    fn r22_what_was_added_the_day_before_is_named_even_when_the_ban_is_over() {
        let bases = || vec![base(BEFORE, &[("A", FUTURE, 1000), ("B", FUTURE, 1000), ("X", FUTURE, -300)])];
        let held = live(&[("A", FUTURE, 1200), ("B", FUTURE, 600), ("X", FUTURE, 100), ("Y", FUTURE, 100)]);
        let mut lists = Lists { bases: bases(), ..banned_today(&[]) };
        lists.lists.push((BEFORE, symbols(&["ALPHA"])));
        let round = bans(lists).look(&held);
        let added =
            |over: &str, end: &str| format!("ALPHA is in the ban period: {over}, at the end of 29 Dec 2026; {end}");
        let messages = [
            added("1,200 bought in futures, 200 more than the 1,000 allowed", "worth ₹2,00,000, likely penalty ₹5,000"),
            added(
                "200 bought in futures after 300 sold, so all of it counts",
                "worth ₹2,00,000, likely penalty ₹5,000",
            ),
        ];
        let expected = [("A", &messages[0]), ("S1", &messages[1])]
            .map(|(who, message)| (who, Reason::AddedInBan, Severity::Breach, message.as_str()));
        assert_eq!(found(&round), expected);
        assert!(round.bases.is_empty());

        // still banned: who reduced has less from now on, and who added has to go back
        let round = bans(Lists { bases: bases(), ..banned_today(&["ALPHA"]) }).look(&held);
        assert_eq!(round.bases, [base(DAY, &[("A", FUTURE, 1000), ("B", FUTURE, 600), ("X", FUTURE, -300)])]);
        let breaches: Vec<_> =
            found(&round).iter().map(|(who, reason, severity, _)| (*who, *reason, *severity)).collect();
        let (now, before) = (Reason::Banned, Reason::AddedInBan);
        let expected = [
            ("A", before, Severity::Breach),
            ("A", now, Severity::Breach),
            ("B", now, Severity::Warning),
            ("S1", before, Severity::Breach),
            ("S1", now, Severity::Breach),
        ];
        assert_eq!(breaches, expected);
    }

    #[test]
    fn r18_an_expiry_on_the_day_before_is_no_violation() {
        let lists = || {
            let bases = vec![base(BEFORE, &[("A", OLD_FUTURE, 1000), ("A", FUTURE, -400)])];
            Lists { bases, ..banned_today(&["ALPHA"]) }
        };
        let round = bans(lists()).look(&live(&[("A", FUTURE, -400)]));
        assert_eq!(found(&round).iter().map(|f| f.1).collect::<Vec<_>>(), [Reason::Banned]);
        assert_eq!((found(&round)[0].2, &round.bases), (Severity::Warning, &vec![base(DAY, &[("A", FUTURE, -400)])]));
        assert!(round.checks.iter().all(|c| c.state == State::Ok));
    }

    #[test]
    fn r16_a_ban_of_the_desk_works_the_same_way_without_a_penalty() {
        let own = Lists { own: symbols(&["ALPHA", "GONE"]), ..banned_today(&[]) };
        let round = bans(Lists { bases: vec![base(EARLIER, &[("A", FUTURE, 900)])], ..own })
            .look(&live(&[("A", FUTURE, 1000)]));
        let message =
            "ALPHA is banned by the desk: 1,000 bought in futures, 100 more than the 900 allowed; worth ₹1,02,000";
        assert_eq!(found(&round), [("A", Reason::Banned, Severity::Breach, message)]);
        assert_eq!(round.standing.banned[0].by, BannedBy::Desk);
        let cost = Cost { value: dec!(102_000), penalty: None };
        assert_eq!(round.standing.banned[0].holders[0].cost, Some(cost));
        assert_eq!(round.checks[1].detail, "nothing trades in GONE");
    }

    #[test]
    fn r23_a_stock_near_a_ban_is_listed_until_it_is_banned() {
        let line = |symbol: &str, quantity| MarketLine { symbol: symbol.into(), quantity, market_wide_limit: 1000 };
        let market = vec![line("ALPHA", 960), line("BETA", 910), line("GAMMA", 100)];
        let round = bans(Lists { market, ..banned_today(&["ALPHA"]) }).look(&live(&[]));
        assert_eq!(round.standing.near, [("BETA".to_string(), dec!(91))]);
        assert_eq!(round.checks[0].detail, "1 banned, 1 near a ban");
    }

    #[test]
    fn e4_an_old_list_or_none_is_named() {
        let state = |newest| {
            let check = bans(Lists { newest, ..banned_today(&[]) }).look(&live(&[])).checks.remove(0);
            (check.state, check.detail)
        };
        assert_eq!(state(None), (State::Warning, "0 banned, 0 near a ban; no list of the exchange is loaded".into()));
        let old = state(Some((BEFORE, symbols(&["ALPHA"]))));
        assert_eq!((old.0, old.1.contains("the list of 29 Dec 2026 is in use")), (State::Warning, true));
    }

    #[test]
    fn a_day_without_futures_and_options_says_why_nobody_is_checked() {
        let (today, expired) = snapshots();
        let sunday = date(2027, 1, 3);
        for (day, state) in [(sunday, State::Ok), (date(2027, 1, 4), State::Waiting)] {
            let bans = Bans::new(&today, &expired, day, DAY, banned_today(&["ALPHA"])).0;
            let round = bans.look(&live(&[("A", FUTURE, 1000)]));
            assert_eq!((round.holders.len(), round.checks.len(), round.checks[0].state), (0, 1, state));
        }
    }

    #[test]
    fn e5_an_option_without_a_delta_is_not_judged_and_the_status_page_says_so() {
        let lists = || Lists { bases: vec![base(BEFORE, &[("A", CALL, 1000)])], ..banned_today(&["ALPHA"]) };
        let mut without = bans(lists());
        (without.today, without.before) = Default::default();
        let round = without.look(&live(&[("A", CALL, 500)]));
        assert_eq!(found(&round).iter().map(|f| f.1).collect::<Vec<_>>(), [Reason::Banned]);
        assert!(found(&round)[0].3.ends_with("; without some options, because nobody knows their delta"));
        assert_eq!(round.holders["A"].unsure, [Reason::AddedInBan, Reason::Banned]);
        assert_eq!(round.bases, [base(DAY, &[("A", CALL, 1000)])]);
        let last = round.checks.last().unwrap();
        assert_eq!((last.state, last.detail.contains("there is no SPAN file")), (State::Warning, true));
    }

    /// For the real figure: cargo test --release -p limits --lib within -- --nocapture
    #[test]
    fn a3_the_banned_stocks_among_50_000_positions_are_looked_at_within_20_milliseconds() {
        let expiry = date(2027, 1, 28);
        let option = |id: i64| {
            let symbol = format!("S{}", id % 200);
            contract(id, id % 200, Identity::Option { symbol, expiry, strike: id.into(), side: Side::Call }, dec!(1))
        };
        let client = |c: i64| Client {
            code: format!("C{c}"),
            name: String::new(),
            status: ClientStatus::Open,
            pan: None,
            broker_account: None,
            trade_ids: vec![],
        };
        let day = SegmentDay::new(DAY, DayState::Ready, (0..5000).map(option).collect());
        let snapshot = Snapshot {
            days: [(Segment::NseFo, day)].into(),
            clients: (0..500).map(client).collect(),
            ..Snapshot::default()
        };
        let line = |at: i64| OpeningLine {
            client: format!("C{}", at % 500),
            contract: (at / 500 * 47 + at % 500 * 10) % 5000,
            quantity: 75,
            cost: dec!(1),
        };
        let opening =
            Opening { day: DAY, lines: (0..50_000).map(line).collect(), booked: vec![], unrecognised: vec![] };
        let ten: Vec<String> = (0..10).map(|n| format!("S{n}")).collect();
        let lists = Lists { own: ten, ..banned_today(&[]) };
        let mut bans = Bans::new(&snapshot, &Snapshot::default(), DAY, BEFORE, lists).0;
        bans.today.by_contract = (0..5000).map(|id| (id, dec!(0.4312))).collect();
        let live = Live::new(Arc::new(snapshot), &opening, &[], &Default::default(), None);
        let mut longest = std::time::Duration::ZERO;
        for _ in 0..10 {
            let started = std::time::Instant::now();
            let round = bans.look(&live);
            longest = longest.max(started.elapsed());
            assert_eq!(
                round.standing.banned.iter().map(|b| b.holders.len()).sum::<usize>(),
                round.bases.iter().map(|b| b.base.len()).sum::<usize>()
            );
        }
        println!("ten banned stocks: {longest:?} at most");
        if !cfg!(debug_assertions) {
            assert!(longest < std::time::Duration::from_millis(20), "{longest:?}");
        }
    }
}
