//! Finds out what changed for one reader since it was told something last.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use ::limits::{About, Standing};
use jiff::Timestamp;
use jiff::civil::Date;
use kernel::Segment;
use margin::{ClientMargin, Margins, Missing, PeakOf};
use market_data::Market;
use positions::{Live, PositionView};
use reference::{Funds, Snapshot};
use rpc::live::{
    Account, Accounts, Alerts, Bans, Client, ContractMargin, IndexOptions, Margin, MarginFiles, Mark, Position,
    SegmentMargin, State, Underlying, UnderlyingMargin, Update,
};
use rust_decimal::Decimal;

use super::wire;

/// Of the reasons why a margin is not complete. The command margin tells them all.
const REASONS: usize = 5;

/// How everything stands at one moment.
pub struct Picture<'a> {
    pub live: &'a Live,
    pub market: Option<&'a Market>,
    pub margins: Option<&'a Margins>,
    pub standing: Option<&'a Standing>,
    pub funds: &'a Funds,
}

pub struct News {
    pub update: Update,
    /// Otherwise only the time in it is another one.
    pub is_new: bool,
}

/// Everything that one reader was told.
#[derive(Default)]
pub struct Teller {
    day: Option<Day>,
    /// Whether the reader knows that there is nothing.
    said_nothing: bool,
}

struct Day {
    snapshot: Arc<Snapshot>,
    date: Date,
    /// Where each client stands in the snapshot.
    in_list: HashMap<String, usize>,
    /// The count of changes of the positions when they were looked at last.
    changes: u64,
    missing_sources: Vec<String>,
    contracts: HashMap<i64, Told>,
    underlyings: BTreeMap<i64, Underlying>,
    clients: BTreeMap<Arc<str>, ToldClient>,
    accounts: Accounts,
    alerts: Alerts,
    bans: Bans,
    index_options: IndexOptions,
    margin_files: MarginFiles,
}

struct Told {
    segment: Segment,
    underlying: i64,
    name: String,
    mark: Mark,
}

#[derive(Default)]
struct ToldClient {
    positions: HashMap<i64, Position>,
    /// `None` while there was nothing to say of the client.
    state: Option<State>,
}

impl Teller {
    pub fn next(&mut self, now: &Picture<'_>, at: Timestamp) -> News {
        let is_same_day = |d: &Day| Arc::ptr_eq(&d.snapshot, now.live.snapshot()) && d.date == now.live.day();
        let known = self.day.take().filter(is_same_day);
        let is_whole = known.is_none();
        let day = self.day.insert(known.unwrap_or_else(|| Day::new(now.live)));
        let mut news = day.next(now, at);
        news.update.whole = is_whole;
        news.is_new |= is_whole;
        news
    }

    /// While nobody has positions, such as before the day is loaded.
    pub fn nothing(&mut self, at: Timestamp) -> News {
        let is_new = self.day.take().is_some() || !std::mem::replace(&mut self.said_nothing, true);
        News { update: Update { whole: is_new, at: at.as_millisecond(), ..Update::default() }, is_new }
    }
}

impl Day {
    fn new(live: &Live) -> Self {
        let snapshot = Arc::clone(live.snapshot());
        Self {
            in_list: snapshot.clients.iter().enumerate().map(|(at, c)| (c.code.clone(), at)).collect(),
            date: live.day(),
            changes: 0,
            missing_sources: Vec::new(),
            contracts: HashMap::new(),
            underlyings: BTreeMap::new(),
            clients: BTreeMap::new(),
            accounts: Accounts::default(),
            alerts: Alerts::default(),
            bans: Bans::default(),
            index_options: IndexOptions::default(),
            margin_files: MarginFiles::default(),
            snapshot,
        }
    }

    fn next(&mut self, now: &Picture<'_>, at: Timestamp) -> News {
        let mut out = Update { day: self.date.to_string(), at: at.as_millisecond(), ..Update::default() };
        let mut clients = self.positions(now.live, &mut out);
        // margins and limits follow the positions a little later, and right after a load they are still of the day before
        let margins = now.margins.filter(|m| Arc::ptr_eq(&m.day, &self.snapshot));
        let standing = now.standing.filter(|s| s.day == self.date);
        self.states(&Picture { margins, standing, ..*now }, &mut clients);
        out.clients = clients.into_values().collect();
        out.underlyings = self.underlyings(now.market);
        let accounts = Accounts { all: margins.map(accounts).unwrap_or_default() };
        out.accounts = news(&mut self.accounts, accounts);
        let files = margins.map(|m| wire::margin_files(&m.bases.newest)).unwrap_or_default();
        out.margin_files = news(&mut self.margin_files, files);
        let open = standing.map_or(&[][..], |s| &s.alerts).iter();
        let alerts = Alerts { open: open.map(|a| wire::alert(a, self.about(a.subject.about))).collect() };
        out.alerts = news(&mut self.alerts, alerts);
        let bans = standing.and_then(|s| s.bans.as_deref()).map(wire::bans).unwrap_or_default();
        out.bans = news(&mut self.bans, bans);
        let in_index_options = |s: &Standing| s.index_options.iter().map(wire::index_position).collect();
        let index_options =
            IndexOptions { known: standing.is_some(), all: standing.map(in_index_options).unwrap_or_default() };
        out.index_options = news(&mut self.index_options, index_options);
        out.missing_sources.clone_from(&now.live.book().missing_sources);
        let has_other_sources = news(&mut self.missing_sources, out.missing_sources.clone()).is_some();
        let is_new = has_other_sources
            || out.accounts.is_some()
            || out.margin_files.is_some()
            || out.alerts.is_some()
            || out.bans.is_some()
            || out.index_options.is_some()
            || !(out.contracts.is_empty()
                && out.underlyings.is_empty()
                && out.marks.is_empty()
                && out.clients.is_empty());
        News { update: out, is_new }
    }

    /// Says which positions changed, and puts what is new about their contracts into `out`.
    fn positions(&mut self, live: &Live, out: &mut Update) -> BTreeMap<Arc<str>, Client> {
        let mut clients = BTreeMap::new();
        for (code, _) in live.changed_since(self.changes) {
            let mut views = live.positions_of(code);
            // a trade that was taken back leaves an empty position behind
            views.retain(|v| (v.holding.carried, v.holding.bought, v.holding.sold) != (0, 0, 0));
            views.iter().for_each(|view| self.contract(view, out));
            let told = &mut self.clients.entry(Arc::clone(code)).or_default().positions;
            let is_gone = |id: &i64| views.binary_search_by_key(id, |v| v.contract.id).is_err();
            let mut gone: Vec<i64> = told.keys().copied().filter(is_gone).collect();
            gone.sort_unstable();
            gone.iter().for_each(|id| _ = told.remove(id));
            let mut changed = Vec::new();
            for position in views.iter().map(wire::position) {
                if told.get(&position.contract) != Some(&position) {
                    changed.push(position);
                    told.insert(position.contract, position);
                }
            }
            if !(changed.is_empty() && gone.is_empty()) {
                let client = Client { code: code.to_string(), positions: changed, gone, state: None };
                clients.insert(Arc::clone(code), client);
            }
        }
        self.changes = live.changes();
        clients
    }

    fn contract(&mut self, view: &PositionView<'_>, out: &mut Update) {
        let (id, mark) = (view.contract.id, wire::mark(view));
        if let Some(told) = self.contracts.get_mut(&id) {
            out.marks.extend(news(&mut told.mark, mark));
            return;
        }
        let underlying = view.contract.underlying_id;
        out.contracts.push(wire::contract(view.segment, view.contract));
        out.marks.push(mark.clone());
        let name = margin::name(&view.contract.identity);
        self.contracts.insert(id, Told { segment: view.segment, underlying, name, mark });
    }

    /// Of every contract that somebody holds.
    fn underlyings(&mut self, market: Option<&Market>) -> Vec<Underlying> {
        let ids: BTreeSet<i64> = self.contracts.values().map(|c| c.underlying).collect();
        let mut out = Vec::new();
        for id in ids {
            let price = market.and_then(|m| m.spot(id)).map(wire::price);
            let told = self.underlyings.get(&id);
            if told.is_none_or(|u| u.price != price) {
                let now = Underlying { id, symbol: wire::symbol(id, &self.snapshot), price };
                self.underlyings.insert(id, now.clone());
                out.push(now);
            }
        }
        out
    }

    /// Adds to `clients` whoever stands differently than before.
    fn states(&mut self, now: &Picture<'_>, clients: &mut BTreeMap<Arc<str>, Client>) {
        let mut everybody: BTreeSet<Arc<str>> = self.clients.keys().cloned().collect();
        everybody.extend(now.funds.by_client.keys().map(|code| Arc::from(code.as_str())));
        everybody.extend(now.standing.iter().flat_map(|s| s.usage.keys().cloned()));
        for code in everybody {
            let state = self.state(&code, now);
            let told = self.clients.entry(Arc::clone(&code)).or_default();
            let is_empty = state.funds.is_none() && state.limits.is_empty() && state.booked == 0 && state.complete;
            if (told.state.is_none() && told.positions.is_empty() && is_empty) || told.state.as_ref() == Some(&state) {
                continue;
            }
            told.state = Some(state.clone());
            let client =
                clients.entry(code).or_insert_with_key(|c| Client { code: c.to_string(), ..Client::default() });
            client.state = Some(state);
        }
    }

    fn state(&self, code: &str, now: &Picture<'_>) -> State {
        let listed = self.in_list.get(code).map(|at| &self.snapshot.clients[*at]);
        let usage = now.standing.and_then(|s| s.usage.get(code));
        let booked: Decimal = now.live.booked_of(code).iter().map(|b| b.amount).sum();
        State {
            name: listed.map(|c| c.name.clone()).unwrap_or_default(),
            broker_account: listed.and_then(|c| c.broker_account.clone()).unwrap_or_default(),
            pending: listed.is_none(),
            complete: now.live.client(code).is_none_or(|c| c.complete),
            booked: wire::paise(booked),
            funds: now
                .funds
                .by_client
                .get(code)
                .map(|f| rpc::live::Funds { ledger: wire::paise(f.ledger), ad_hoc: wire::paise(f.ad_hoc) }),
            margin: now.margins.and_then(|m| Some(self.margin(m, code, m.clients.get(code)?))),
            limits: usage.into_iter().flat_map(|u| u.iter()).map(|u| wire::usage(u, self.about(u.about))).collect(),
        }
    }

    fn margin(&self, margins: &Margins, code: &str, of: &ClientMargin) -> Margin {
        let peaks = margins.peaks.get(code).map_or(&[][..], |p| p);
        let peak = |of: PeakOf| peaks.iter().find(|(what, _)| *what == of).map(|(_, p)| wire::peak(p));
        let mut sum = margin::Parts::default();
        let mut underlyings = Vec::new();
        let mut segments = Vec::new();
        for segment in &of.now.segments {
            let parts = segment.parts();
            add(&mut sum, &parts);
            let name: String = segment.segment.code().into();
            underlyings.extend(segment.underlyings.iter().map(|u| {
                let needed = as_it_stands(&u.parts);
                let saved = self.alone(of, segment.segment, u.underlying).map(|alone| wire::paise(alone - needed));
                let (segment, margin) = (name.clone(), wire::paise(needed));
                UnderlyingMargin { segment, underlying: u.underlying, margin, saved }
            }));
            let peak = peak(PeakOf::Segment(segment.segment));
            segments.push(SegmentMargin { segment: name, parts: Some(wire::parts(&parts, parts.total())), peak });
        }
        Margin {
            complete: of.is_complete(),
            missing: self.reasons(margins, of),
            total: Some(wire::parts(&sum, of.now.total())),
            tomorrow: wire::paise(of.tomorrow.total()),
            peak: peak(PeakOf::Everything),
            segments,
            underlyings,
            alone: (of.alone.iter())
                .map(|(contract, m)| ContractMargin { contract: *contract, margin: m.map(wire::paise) })
                .collect(),
        }
    }

    /// What the client's positions that depend on one underlying would need one by one.
    fn alone(&self, of: &ClientMargin, segment: Segment, underlying: i64) -> Option<Decimal> {
        let is_mine =
            |id: &i64| self.contracts.get(id).is_some_and(|c| (c.segment, c.underlying) == (segment, underlying));
        of.alone.iter().filter(|(id, _)| is_mine(id)).map(|(_, margin)| *margin).sum()
    }

    fn reasons(&self, margins: &Margins, of: &ClientMargin) -> Vec<String> {
        let mut out = Vec::new();
        if !margins.missing_sources.is_empty() {
            out.push(format!("The trades of {} cannot be read", margins.missing_sources.join(", ")));
        } else if !of.has_all_positions {
            out.push("Some positions are missing".to_string());
        }
        let missing = &of.now.missing;
        out.extend(missing.iter().take(REASONS).map(|Missing { contract, what }| {
            let known = self.contracts.get(contract).map(|c| c.name.clone());
            format!("{}: {}", known.unwrap_or_else(|| format!("Contract {contract}")), what.in_words())
        }));
        if missing.len() > REASONS {
            out.push(format!("and {} more", missing.len() - REASONS));
        }
        out
    }

    /// The part of a client's positions, in words.
    fn about(&self, about: About) -> String {
        match about {
            About::Everything => String::new(),
            About::Segment(segment) => segment.to_string(),
            About::Underlying(id) => wire::symbol(id, &self.snapshot),
            About::Contract(id) => self.contracts.get(&id).map(|c| c.name.clone()).unwrap_or_default(),
        }
    }
}

fn accounts(margins: &Margins) -> Vec<Account> {
    let account = |(code, of): (&Arc<str>, &Arc<margin::AccountMargin>)| Account {
        code: code.to_string(),
        margin: wire::paise(of.total()),
        complete: of.is_complete() && margins.missing_sources.is_empty(),
        saved_by_netting: wire::paise(of.saved_by_netting()),
        saved_by_cross_margin: wire::paise(of.cross.saved),
    };
    margins.accounts.iter().map(account).collect()
}

/// Of one underlying, where a credit lowers what the others of the segment need.
fn as_it_stands(parts: &margin::Parts) -> Decimal {
    parts.span + parts.exposure + parts.additional + parts.tender + parts.cash
}

/// Each segment stops at zero for itself, so its credit is no credit of the client.
fn add(sum: &mut margin::Parts, parts: &margin::Parts) {
    sum.span += parts.span.max(Decimal::ZERO);
    sum.exposure += parts.exposure;
    sum.additional += parts.additional;
    sum.tender += parts.tender;
    sum.cash += parts.cash;
    sum.delivery += parts.delivery;
}

/// Remembers `now`. `None` when it is what was `told`.
fn news<T: PartialEq + Clone>(told: &mut T, now: T) -> Option<T> {
    if *told == now {
        return None;
    }
    told.clone_from(&now);
    Some(now)
}

#[cfg(test)]
mod tests;
