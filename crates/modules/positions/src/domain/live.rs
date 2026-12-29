//! The positions of all clients while the market is open. A trade or a price changes only the positions it touches: their
//! old figures are taken out of every total and the new ones put in.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use jiff::civil::Date;
use kernel::Segment;
use market_data::{Greeks, Market, Slot};
use reference::{Contract, Owners, Snapshot};
use rust_decimal::Decimal;
use trades::{Gaps, Side, Standing, TradeChange, WaitingLine};

use crate::domain::book::{Book, ClientBook, Holding};
use crate::domain::corrections::{Felt, corrected};
use crate::domain::figures::{Basis, Figures, Kind, Mark, Sensitivity, Totals};
use crate::domain::opening::{Booked, Opening};
use crate::domain::price::{ValuationPrice, previous_price, valuation_price};
use crate::domain::rupees::rupees_per_unit;

/// What a total adds up.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TotalOf {
    Client(Arc<str>),
    /// Of a client in one segment.
    Segment(Arc<str>, Segment),
    /// Of a client in options, in futures or in shares.
    Kind(Arc<str>, Kind),
    /// Of a client in everything that depends on one underlying.
    Underlying(Arc<str>, i64),
    BrokerAccount(Arc<str>),
}

/// One position with its figures, for whoever shows it.
#[derive(Debug, Clone, Copy)]
pub struct PositionView<'a> {
    pub contract: &'a Contract,
    pub segment: Segment,
    pub holding: &'a Holding,
    /// Of the opening position, in the currency of the contract.
    pub cost: Decimal,
    pub mark: &'a Mark,
    pub figures: &'a Figures,
    /// What one unit of the contract's currency is worth. `None` when the rate is not known.
    pub rupees_per_unit: Option<Decimal>,
}

impl PositionView<'_> {
    /// The price where the open quantity breaks even: what was paid less what came in, for each unit.
    pub fn average(&self) -> Option<Decimal> {
        self.paid().checked_div(Decimal::from(self.holding.net()) * self.contract.terms.multiplier)
    }

    /// Since the start of the month less what was received, in the currency of the contract.
    pub fn paid(&self) -> Decimal {
        self.cost + (self.holding.bought_value - self.holding.sold_value) * self.contract.terms.multiplier
    }
}

/// A contract that somebody has a position in, with what all positions in it share.
#[derive(Debug, Clone, Copy)]
pub struct HeldContract<'a> {
    pub contract: &'a Contract,
    pub basis: &'a Basis,
    pub mark: &'a Mark,
}

struct ClientState {
    code: Arc<str>,
    pending: bool,
    broker_account: Option<Arc<str>>,
    positions: Vec<usize>,
    booked: Vec<Booked>,
    /// Lines of this client whose contract nobody recognised, by where they come from.
    unrecognised: u32,
    waiting: u32,
    /// How often the past of this client was corrected.
    restated: u64,
    /// The count of changes when a figure of the client changed last.
    changed: u64,
}

struct ContractState {
    segment: Segment,
    /// Place in the snapshot's segment.
    place: usize,
    basis: Basis,
    slot: Option<Slot>,
    /// The market's count of changes when the mark was made.
    seen: Option<u64>,
    mark: Mark,
    positions: Vec<usize>,
}

struct Position {
    client: usize,
    contract: usize,
    holding: Holding,
    cost: Decimal,
    figures: Figures,
    totals: Vec<usize>,
}

struct Counted {
    position: usize,
    side: Side,
    quantity: i64,
    value: Decimal,
}

pub struct Live {
    snapshot: Arc<Snapshot>,
    day: Date,
    /// Where each contract stands in the snapshot.
    places: HashMap<i64, (Segment, usize)>,
    owners: Owners,
    clients: Vec<ClientState>,
    contracts: Vec<ContractState>,
    contract_at: HashMap<i64, usize>,
    positions: Vec<Position>,
    position_at: HashMap<(usize, usize), usize>,
    totals: Vec<(TotalOf, Totals)>,
    total_at: HashMap<TotalOf, usize>,
    /// The trades that count, by their id.
    counted: HashMap<i64, Counted>,
    /// Trades of a contract that the snapshot does not have, with the client.
    unknown: HashMap<i64, usize>,
    missing_sources: Vec<String>,
    book: Arc<Book>,
    /// Clients whose finished book is out of date.
    touched: Vec<usize>,
    next_to_recount: usize,
    /// Rises whenever figures change.
    changes: u64,
}

impl Live {
    /// `before` is what this replaces, so that readers see which clients really changed.
    pub fn new(
        snapshot: Arc<Snapshot>,
        opening: &Opening,
        trades: &[TradeChange],
        gaps: &Gaps,
        before: Option<&Self>,
    ) -> Self {
        let places = snapshot.days.iter().flat_map(|(segment, day)| {
            day.contracts().iter().enumerate().map(move |(place, c)| (c.id, (*segment, place)))
        });
        let places = places.collect();
        let owners = Owners::new(&snapshot.clients);
        let clients = snapshot
            .clients
            .iter()
            .map(|c| ClientState::new(&c.code, false, c.broker_account.as_deref().map(Arc::from)))
            .collect();
        let mut out = Self {
            day: opening.day,
            places,
            owners,
            clients,
            contracts: Vec::new(),
            contract_at: HashMap::new(),
            positions: Vec::new(),
            position_at: HashMap::new(),
            totals: Vec::new(),
            total_at: HashMap::new(),
            counted: HashMap::new(),
            unknown: HashMap::new(),
            missing_sources: Vec::new(),
            book: Arc::new(Book { snapshot: snapshot.version, ..Book::default() }),
            touched: Vec::new(),
            next_to_recount: 0,
            // for whoever looked at the one before, every client is new
            changes: before.map_or(0, |b| b.changes) + 1,
            snapshot,
        };
        out.open(opening);
        out.count(trades);
        out.count_waiting(&gaps.waiting);
        out.missing_sources.clone_from(&gaps.sources);
        if let Some(before) = before {
            out.note_corrections(before);
        }
        out.publish(before.map(|b| &*b.book));
        let changes = out.changes;
        out.clients.iter_mut().for_each(|c| c.changed = changes);
        out
    }

    /// Rises whenever figures change, also from one day to the next.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// The clients of which a figure changed after `changes` stood there, with their broker accounts.
    pub fn changed_since(&self, changes: u64) -> impl Iterator<Item = (&Arc<str>, Option<&Arc<str>>)> {
        self.clients.iter().filter(move |c| c.changed > changes).map(|c| (&c.code, c.broker_account.as_ref()))
    }

    pub fn snapshot(&self) -> &Arc<Snapshot> {
        &self.snapshot
    }

    pub fn day(&self) -> Date {
        self.day
    }

    /// The finished book. It is replaced as a whole when a quantity changes.
    pub fn book(&self) -> &Arc<Book> {
        &self.book
    }

    pub fn total(&self, of: &TotalOf) -> Option<&Totals> {
        self.total_at.get(of).map(|at| &self.totals[*at].1)
    }

    /// All totals of a client, in a fixed order.
    pub fn totals_of(&self, client: &str) -> Vec<(&TotalOf, &Totals)> {
        let is_mine = |of: &TotalOf| match of {
            TotalOf::Client(c) | TotalOf::Segment(c, _) | TotalOf::Kind(c, _) | TotalOf::Underlying(c, _) => {
                **c == *client
            }
            TotalOf::BrokerAccount(_) => false,
        };
        // a trade that was taken back leaves an empty total behind
        let says_something = |t: &Totals| *t != Totals::default();
        let totals = self.totals.iter().filter(|(of, t)| is_mine(of) && says_something(t));
        let mut out: Vec<_> = totals.map(|(of, t)| (of, t)).collect();
        out.sort_by_key(|(of, _)| *of);
        out
    }

    /// Whose code this is, or whose trades come under it.
    pub fn client(&self, code: &str) -> Option<&Arc<ClientBook>> {
        let at = self.owners.of_line(code, None)?;
        self.book.client(&self.clients[at].code)
    }

    /// The client whose trades in this contract come under a trade ID.
    pub fn client_under(&self, trade_id: &str, contract: i64) -> Option<&Arc<str>> {
        let at = self.owners.of_trade(trade_id, self.segment_of(contract))?;
        Some(&self.clients[at].code)
    }

    /// Any contract of the day, also one that nobody holds.
    pub fn contract_of_the_day(&self, id: i64) -> Option<(Segment, &Contract)> {
        let (segment, place) = *self.places.get(&id)?;
        Some((segment, &self.snapshot.days[&segment].contracts()[place]))
    }

    /// The positions of a client, sorted by contract.
    pub fn positions_of(&self, client: &str) -> Vec<PositionView<'_>> {
        let Some(at) = self.owners.with_code(client) else { return Vec::new() };
        let mut out: Vec<_> = self.clients[at].positions.iter().map(|p| self.view(*p)).collect();
        out.sort_by_key(|v| v.contract.id);
        out
    }

    /// The contracts that these clients have positions in, or that anybody has.
    pub fn held_contracts(&self, clients: Option<&[String]>) -> Vec<HeldContract<'_>> {
        let places: BTreeSet<usize> = match clients {
            None => (0..self.contracts.len()).collect(),
            Some(codes) => {
                let clients = codes.iter().filter_map(|code| self.owners.with_code(code));
                clients.flat_map(|at| &self.clients[at].positions).map(|p| self.positions[*p].contract).collect()
            }
        };
        let states = places.into_iter().map(|at| &self.contracts[at]).filter(|c| !c.positions.is_empty());
        states
            .map(|c| HeldContract {
                contract: &self.snapshot.days[&c.segment].contracts()[c.place],
                basis: &c.basis,
                mark: &c.mark,
            })
            .collect()
    }

    /// What a client gained this month in contracts that have expired. It is in the client's totals.
    pub fn booked_of(&self, client: &str) -> &[Booked] {
        self.owners.with_code(client).map_or(&[], |at| &self.clients[at].booked)
    }

    /// The contracts with an option position, so that somebody calculates their Greeks.
    pub fn options(&self) -> Vec<i64> {
        let is_option = |at: usize| self.contracts[at].basis.kind == Kind::Option;
        let mut out: Vec<i64> = self.contract_at.iter().filter(|(_, at)| is_option(**at)).map(|(id, _)| *id).collect();
        out.sort_unstable();
        out
    }

    /// Of a contract that somebody holds, at its newest price.
    pub fn greeks(&self, contract: i64) -> Option<&Greeks> {
        self.contract_at.get(&contract).and_then(|at| self.contracts[*at].mark.greeks.as_ref())
    }

    pub fn len(&self) -> usize {
        self.positions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    /// How many trades count.
    pub fn trades(&self) -> usize {
        self.counted.len()
    }

    /// Positions with a price or a rate missing.
    pub fn in_doubt(&self) -> usize {
        self.positions.iter().filter(|p| p.figures.in_doubt).count()
    }

    /// Takes in changed trades. Says how many changed a position. A contract that nobody held before is at its price of
    /// the day before until the next call of `revalue`.
    pub fn apply(&mut self, trades: &[TradeChange], gaps: &Gaps) -> usize {
        self.changes += 1;
        let changed = self.count(trades);
        self.count_waiting(&gaps.waiting);
        self.missing_sources.clone_from(&gaps.sources);
        self.publish(None);
        changed
    }

    /// Takes in changed prices of the market of the same day. Says how many positions have other figures now.
    pub fn revalue(&mut self, market: &Market) -> usize {
        self.changes += 1;
        let mut changed = 0;
        for at in 0..self.contracts.len() {
            let state = &mut self.contracts[at];
            let contract = &self.snapshot.days[&state.segment].contracts()[state.place];
            if state.slot.is_none() {
                state.slot = market.slot(contract.id);
            }
            let count = state.slot.map(|slot| market.changes(slot));
            if state.seen.is_some() && state.seen == count {
                continue;
            }
            state.seen = count;
            let quote = state.slot.map(|slot| market.quote(slot)).unwrap_or_default();
            let mark = Mark { price: valuation_price(contract, &quote), greeks: quote.greeks };
            if mark == state.mark {
                continue;
            }
            state.mark = mark;
            for i in 0..self.contracts[at].positions.len() {
                self.refresh(self.contracts[at].positions[i]);
                changed += 1;
            }
        }
        changed
    }

    /// Values every position at a price from outside. A contract without one is valued like one that has no price in the
    /// market.
    pub fn revalue_at(&mut self, price: impl Fn(&Contract) -> Option<ValuationPrice>) {
        self.changes += 1;
        for at in 0..self.contracts.len() {
            let state = &mut self.contracts[at];
            let contract = &self.snapshot.days[&state.segment].contracts()[state.place];
            state.mark = Mark { price: price(contract), greeks: None };
            for i in 0..self.contracts[at].positions.len() {
                self.refresh(self.contracts[at].positions[i]);
            }
        }
    }

    /// Adds up the totals of the next `clients` clients again from their positions and corrects what differs. Says which
    /// totals were wrong. A broker account is checked when the round is complete.
    pub fn recount(&mut self, clients: usize) -> Vec<TotalOf> {
        let mut wrong = Vec::new();
        for _ in 0..clients.min(self.clients.len()) {
            let mut sums: BTreeMap<usize, Totals> = BTreeMap::new();
            let client = &self.clients[self.next_to_recount];
            for p in &client.positions {
                let position = &self.positions[*p];
                let figures = self.figures_of(position);
                for total in &position.totals {
                    *sums.entry(*total).or_default() += &Totals::from(&figures);
                }
            }
            if let Some(at) = self.total_at.get(&TotalOf::Client(Arc::clone(&client.code))) {
                sums.entry(*at).or_default().money.month_mtm += client.booked.iter().map(|b| b.amount).sum::<Decimal>();
            }
            sums.retain(|at, _| !matches!(self.totals[*at].0, TotalOf::BrokerAccount(_)));
            self.correct(sums, &mut wrong);
            self.next_to_recount += 1;
            if self.next_to_recount == self.clients.len() {
                self.next_to_recount = 0;
                self.recount_accounts(&mut wrong);
            }
        }
        wrong
    }

    fn recount_accounts(&mut self, wrong: &mut Vec<TotalOf>) {
        let mut sums: BTreeMap<usize, Totals> = BTreeMap::new();
        for client in &self.clients {
            let Some(account) = &client.broker_account else { continue };
            let account = self.total_at.get(&TotalOf::BrokerAccount(Arc::clone(account)));
            let own = self.total(&TotalOf::Client(Arc::clone(&client.code)));
            if let (Some(account), Some(own)) = (account, own) {
                *sums.entry(*account).or_default() += own;
            }
        }
        self.correct(sums, wrong);
    }

    fn correct(&mut self, sums: BTreeMap<usize, Totals>, wrong: &mut Vec<TotalOf>) {
        for (at, sum) in sums {
            let (of, held) = &mut self.totals[at];
            if *held != sum {
                *held = sum;
                wrong.push(of.clone());
            }
        }
    }

    fn view(&self, position: usize) -> PositionView<'_> {
        let p = &self.positions[position];
        let c = &self.contracts[p.contract];
        PositionView {
            contract: &self.snapshot.days[&c.segment].contracts()[c.place],
            segment: c.segment,
            holding: &p.holding,
            cost: p.cost,
            mark: &c.mark,
            figures: &p.figures,
            rupees_per_unit: c.basis.rupees_per_unit,
        }
    }

    fn open(&mut self, opening: &Opening) {
        for line in &opening.lines {
            let client = self.client_by_code(&line.client, self.segment_of(line.contract));
            let Some(contract) = self.contract(line.contract) else {
                self.clients[client].unrecognised += 1;
                self.touched.push(client);
                continue;
            };
            let at = self.position(client, contract);
            let position = &mut self.positions[at];
            position.holding.carried += line.quantity;
            position.cost += line.cost;
            self.refresh(at);
        }
        for booked in &opening.booked {
            let client = self.client_by_code(&booked.client, booked.segment);
            self.clients[client].booked.push(booked.clone());
            for total in self.common_totals(client) {
                self.totals[total].1.money.month_mtm += booked.amount;
            }
        }
        for code in &opening.unrecognised {
            for client in self.everybody_under(code) {
                self.clients[client].unrecognised += 1;
                self.touched.push(client);
            }
        }
    }

    fn count(&mut self, trades: &[TradeChange]) -> usize {
        let mut changed = 0;
        let (mut gone, mut new) = (Vec::new(), Vec::new());
        // what the opening positions contain already must not come on top again
        let day = self.day;
        for trade in trades.iter().filter(|t| t.day >= day) {
            let counts = trade.standing == Standing::Counts;
            match (counts, self.counted.remove(&trade.id)) {
                (true, Some(same)) => {
                    self.counted.insert(trade.id, same);
                }
                (true, None) => {
                    if self.add(trade) {
                        new.push(self.felt(&self.counted[&trade.id]));
                        changed += 1;
                    }
                }
                (false, Some(old)) => {
                    self.trade(&old, -1);
                    gone.push(self.felt(&old));
                    self.touched.push(self.positions[old.position].client);
                    changed += 1;
                }
                (false, None) => {
                    self.unknown.remove(&trade.id);
                }
            }
        }
        for client in corrected(gone, new) {
            if let Some(at) = self.owners.with_code(&client) {
                self.clients[at].restated += 1;
            }
        }
        changed
    }

    fn add(&mut self, trade: &TradeChange) -> bool {
        let client = self.client_by_trade_id(&trade.trade_id, self.segment_of(trade.contract));
        let Some(contract) = self.contract(trade.contract) else {
            self.unknown.insert(trade.id, client);
            self.touched.push(client);
            return false;
        };
        let position = self.position(client, contract);
        let value = trade.price * Decimal::from(trade.quantity);
        let counted = Counted { position, side: trade.side, quantity: trade.quantity, value };
        self.trade(&counted, 1);
        self.counted.insert(trade.id, counted);
        true
    }

    /// Puts a trade into its position, or takes it out with -1.
    fn trade(&mut self, trade: &Counted, sign: i64) {
        let holding = &mut self.positions[trade.position].holding;
        let (quantity, value) = (trade.quantity * sign, trade.value * Decimal::from(sign));
        match trade.side {
            Side::Buy => {
                holding.bought += quantity;
                holding.bought_value += value;
            }
            Side::Sell => {
                holding.sold += quantity;
                holding.sold_value += value;
            }
        }
        self.refresh(trade.position);
    }

    fn count_waiting(&mut self, lines: &[WaitingLine]) {
        let mut waiting: HashMap<usize, u32> = HashMap::new();
        for line in lines {
            let clients = match line.segment {
                Some(_) => vec![self.client_by_trade_id(&line.trade_id, line.segment)],
                None => self.everybody_under(&line.trade_id),
            };
            for client in clients {
                *waiting.entry(client).or_default() += 1;
            }
        }
        for client in self.unknown.values() {
            *waiting.entry(*client).or_default() += 1;
        }
        for (at, client) in self.clients.iter_mut().enumerate() {
            let now = waiting.get(&at).copied().unwrap_or(0);
            if client.waiting != now {
                client.waiting = now;
                self.touched.push(at);
            }
        }
    }

    /// Calculates the figures of a position again and carries the difference into its totals.
    fn refresh(&mut self, at: usize) {
        let figures = self.figures_of(&self.positions[at]);
        let position = &mut self.positions[at];
        let (old, new) = (Totals::from(&position.figures), Totals::from(&figures));
        position.figures = figures;
        self.clients[position.client].changed = self.changes;
        for total in &position.totals {
            let sum = &mut self.totals[*total].1;
            *sum -= &old;
            *sum += &new;
        }
    }

    fn figures_of(&self, position: &Position) -> Figures {
        let contract = &self.contracts[position.contract];
        Figures::new(&position.holding, position.cost, &contract.basis, &contract.mark)
    }

    fn segment_of(&self, contract: i64) -> Option<Segment> {
        self.places.get(&contract).map(|(segment, _)| *segment)
    }

    fn client_by_code(&mut self, code: &str, segment: Option<Segment>) -> usize {
        self.owners.of_line(code, segment).unwrap_or_else(|| self.pending(code))
    }

    fn client_by_trade_id(&mut self, id: &str, segment: Option<Segment>) -> usize {
        self.owners.of_trade(id, segment).unwrap_or_else(|| self.pending(id))
    }

    /// Whose a line can be when its segment is not known. Each of them can have a position that is not the true one.
    fn everybody_under(&mut self, code: &str) -> Vec<usize> {
        let mut found = self.owners.everybody_under(code);
        if found.is_empty() {
            found.push(self.pending(code));
        }
        found
    }

    fn pending(&mut self, code: &str) -> usize {
        self.clients.push(ClientState::new(code, true, None));
        let at = self.clients.len() - 1;
        self.owners.add(code, at);
        at
    }

    fn contract(&mut self, id: i64) -> Option<usize> {
        if let Some(at) = self.contract_at.get(&id) {
            return Some(*at);
        }
        let (segment, place) = *self.places.get(&id)?;
        let day = &self.snapshot.days[&segment];
        let contract = &day.contracts()[place];
        let basis = Basis {
            // without zeros at the end, or long products would be rounded and the totals no longer exact
            multiplier: contract.terms.multiplier.normalize(),
            rupees_per_unit: rupees_per_unit(&self.snapshot, segment, contract.identity.symbol())
                .map(|rate| rate.normalize()),
            previous: previous_price(contract).map(|p| p.price),
            open: day.date >= self.day,
            kind: Kind::of(&contract.identity),
        };
        // until the market is looked at for the first time, the day before is all that is known
        let mark = Mark { price: previous_price(contract), greeks: None };
        self.contracts.push(ContractState {
            segment,
            place,
            basis,
            slot: None,
            seen: None,
            mark,
            positions: Vec::new(),
        });
        let at = self.contracts.len() - 1;
        self.contract_at.insert(id, at);
        Some(at)
    }

    fn position(&mut self, client: usize, contract: usize) -> usize {
        self.touched.push(client);
        if let Some(at) = self.position_at.get(&(client, contract)) {
            return *at;
        }
        let state = &self.contracts[contract];
        let (segment, place) = (state.segment, state.place);
        let of = &self.snapshot.days[&segment].contracts()[place];
        let (id, underlying, kind) = (of.id, of.underlying_id, state.basis.kind);
        let code = Arc::clone(&self.clients[client].code);
        let mut totals = self.common_totals(client);
        totals.push(self.total_place(TotalOf::Segment(Arc::clone(&code), segment)));
        totals.push(self.total_place(TotalOf::Kind(Arc::clone(&code), kind)));
        totals.push(self.total_place(TotalOf::Underlying(code, underlying)));
        // a position without any quantity adds nothing, whatever its price is
        let figures = Figures { sensitivity: Some(Sensitivity::default()), ..Figures::default() };
        let holding = Holding { contract: id, ..Holding::default() };
        self.positions.push(Position { client, contract, holding, cost: Decimal::ZERO, figures, totals });
        let at = self.positions.len() - 1;
        self.position_at.insert((client, contract), at);
        self.clients[client].positions.push(at);
        self.contracts[contract].positions.push(at);
        at
    }

    /// The totals that everything of a client belongs to.
    fn common_totals(&mut self, client: usize) -> Vec<usize> {
        let (code, account) = (Arc::clone(&self.clients[client].code), self.clients[client].broker_account.clone());
        let mut out = vec![self.total_place(TotalOf::Client(code))];
        out.extend(account.map(|a| self.total_place(TotalOf::BrokerAccount(a))));
        out
    }

    fn total_place(&mut self, of: TotalOf) -> usize {
        *self.total_at.entry(of).or_insert_with_key(|of| {
            self.totals.push((of.clone(), Totals::default()));
            self.totals.len() - 1
        })
    }

    /// Finds the clients whose past is another one than it was before.
    fn note_corrections(&mut self, before: &Self) {
        let mut found = HashSet::new();
        if before.day == self.day {
            let gone = before.counted.iter().filter(|(id, _)| !self.counted.contains_key(id));
            let new = self.counted.iter().filter(|(id, _)| !before.counted.contains_key(id));
            found = corrected(gone.map(|(_, t)| before.felt(t)).collect(), new.map(|(_, t)| self.felt(t)).collect());
            for (id, new) in &self.counted {
                let Some(old) = before.counted.get(id) else { continue };
                let (from, to) = (before.positions[old.position].client, self.positions[new.position].client);
                let (from, to) = (&before.clients[from].code, &self.clients[to].code);
                if from != to {
                    // this was the trade of `to` all the time
                    found.extend([Arc::clone(from), Arc::clone(to)]);
                }
            }
        }
        for at in 0..self.clients.len() {
            let code = &self.clients[at].code;
            let Some(old) = before.owners.with_code(code) else { continue };
            let is_corrected = before.day != self.day || found.contains(code) || before.opened(old) != self.opened(at);
            self.clients[at].restated = before.clients[old].restated + u64::from(is_corrected);
        }
    }

    /// What the client brought into the day, and how many lines of it nobody recognised.
    fn opened(&self, client: usize) -> (u32, Vec<(i64, i64)>) {
        let client = &self.clients[client];
        let holdings = client.positions.iter().map(|p| &self.positions[*p].holding);
        let mut carried: Vec<_> = holdings.filter(|h| h.carried != 0).map(|h| (h.contract, h.carried)).collect();
        carried.sort_unstable();
        (client.unrecognised, carried)
    }

    fn felt(&self, trade: &Counted) -> Felt {
        let position = &self.positions[trade.position];
        Felt {
            client: Arc::clone(&self.clients[position.client].code),
            contract: position.holding.contract,
            side: trade.side,
            quantity: trade.quantity,
            value: trade.value,
        }
    }

    /// Makes the finished book for everyone whose holdings changed.
    fn publish(&mut self, before: Option<&Book>) {
        let mut touched = std::mem::take(&mut self.touched);
        touched.sort_unstable();
        touched.dedup();
        let old = before.unwrap_or(&self.book);
        let number = old.number + 1;
        let mut changed: Vec<Arc<ClientBook>> = Vec::with_capacity(touched.len());
        let mut any = before.is_some() || old.missing_sources != self.missing_sources;
        for at in touched {
            let mut new = self.client_book(at);
            match old.client(&new.client) {
                Some(same) if new.says_the_same_as(same) => new.version = same.version,
                _ => (new.version, any) = (number, true),
            }
            changed.push(Arc::new(new));
        }
        if !any {
            return;
        }
        // after a new day nobody is taken over: every client with a position was touched
        let kept = if before.is_some() { &[][..] } else { &old.clients[..] };
        let mut clients: Vec<_> =
            kept.iter().filter(|c| !changed.iter().any(|n| n.client == c.client)).cloned().collect();
        clients.extend(changed);
        clients.sort_by(|a, b| a.client.cmp(&b.client));
        let (snapshot, missing_sources) = (self.snapshot.version, self.missing_sources.clone());
        self.book = Arc::new(Book { snapshot, number, missing_sources, clients });
    }

    fn client_book(&self, at: usize) -> ClientBook {
        let c = &self.clients[at];
        let holdings = c.positions.iter().map(|p| &self.positions[*p].holding);
        // a trade that was taken back can leave nothing behind
        let mut holdings: Vec<Holding> = holdings.filter(|h| !h.is_empty()).cloned().collect();
        holdings.sort_by_key(|h| h.contract);
        ClientBook {
            client: Arc::clone(&c.code),
            pending: c.pending,
            version: 0,
            restated: c.restated,
            complete: c.unrecognised + c.waiting == 0,
            holdings,
        }
    }
}

impl ClientState {
    fn new(code: &str, pending: bool, broker_account: Option<Arc<str>>) -> Self {
        Self {
            code: code.into(),
            pending,
            broker_account,
            positions: Vec::new(),
            booked: Vec::new(),
            unrecognised: 0,
            waiting: 0,
            restated: 0,
            changed: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use kernel::ist;
    use market_data::{Mark as TradeMark, News, Quote};
    use reference::{
        Client, ClientStatus, ClosingPrices, DayState, Identity, SegmentDay, Side as OptionSide, Terms, TradeId,
    };
    use rust_decimal::dec;

    use super::*;
    use crate::domain::opening::OpeningLine;

    const DAY: Date = date(2026, 12, 29);
    const SHARE: i64 = 10;
    const SHARE_FUTURE: i64 = 11;
    const INDEX_OPTION: i64 = 12;
    const GOLD: i64 = 20;
    /// The underlying of the share and its future.
    const COMPANY: i64 = 1;

    fn contract(id: i64, underlying_id: i64, identity: Identity, multiplier: Decimal) -> Contract {
        let previous = Some(dec!(100));
        Contract {
            id,
            identity,
            terms: Terms {
                token: id,
                name: None,
                lot_size: 1,
                multiplier,
                tick_size: None,
                units: Decimal::ONE,
                asset_code: None,
            },
            underlying_id,
            closing: Some(ClosingPrices { close: previous, settlement: previous, ..ClosingPrices::default() }),
        }
    }

    fn client(code: &str, trade_ids: &[&str], account: Option<&str>) -> Client {
        Client {
            code: code.into(),
            name: code.into(),
            status: ClientStatus::Open,
            pan: None,
            broker_account: account.map(String::from),
            trade_ids: trade_ids.iter().map(|t| TradeId::everywhere(t)).collect(),
        }
    }

    fn snapshot(clients: Vec<Client>) -> Arc<Snapshot> {
        let expiry = date(2027, 1, 27);
        let one = Decimal::ONE;
        let cash = contract(SHARE, COMPANY, Identity::Cash { symbol: "SHARE".into(), series: None }, one);
        let future = contract(SHARE_FUTURE, COMPANY, Identity::Future { symbol: "SHARE".into(), expiry }, one);
        let option = Identity::Option { symbol: "INDEX".into(), expiry, strike: dec!(25000), side: OptionSide::Call };
        let option = contract(INDEX_OPTION, 2, option, one);
        let gold = contract(GOLD, 3, Identity::Future { symbol: "GOLD".into(), expiry }, dec!(100));
        let day = |contracts| SegmentDay::new(DAY, DayState::Ready, contracts);
        let days = [
            (Segment::NseCash, day(vec![cash])),
            (Segment::NseFo, day(vec![future, option])),
            (Segment::Mcx, day(vec![gold])),
        ];
        Arc::new(Snapshot { version: 5, days: days.into(), clients, ..Snapshot::default() })
    }

    fn clients() -> Vec<Client> {
        vec![client("C1", &["T1", "T1B"], Some("HOUSE")), client("C2", &["T2"], Some("HOUSE")), client("C3", &[], None)]
    }

    /// At 90 each.
    fn line(client: &str, contract: i64, quantity: i64) -> OpeningLine {
        OpeningLine { client: client.into(), contract, quantity, cost: Decimal::from(quantity * 90) }
    }

    fn booked(client: &str, amount: Decimal) -> Booked {
        let segment = Some(Segment::NseFo);
        Booked { client: client.into(), segment, contract: "INDEX 01 Dec 2026 future".into(), amount }
    }

    fn opening(lines: Vec<OpeningLine>) -> Opening {
        Opening { day: DAY, lines, booked: vec![], unrecognised: vec![] }
    }

    fn trade(id: i64, trade_id: &str, contract: i64, side: Side, quantity: i64, price: Decimal) -> TradeChange {
        let standing = Standing::Counts;
        TradeChange { number: id, id, day: DAY, contract, trade_id: trade_id.into(), side, quantity, price, standing }
    }

    fn last(price: Decimal) -> Quote {
        Quote { last: Some(price), traded_today: true, ..Quote::default() }
    }

    fn market() -> Market {
        let quotes = [
            (SHARE, last(dec!(110))),
            (SHARE_FUTURE, last(dec!(112))),
            (INDEX_OPTION, last(dec!(95))),
            (GOLD, last(dec!(101))),
        ];
        Market::made_up(snapshot(clients()), quotes)
    }

    fn some_trades() -> Vec<TradeChange> {
        vec![
            trade(1, "T1", SHARE_FUTURE, Side::Buy, 10, dec!(111)),
            trade(2, "T2", SHARE_FUTURE, Side::Sell, 10, dec!(111)),
            trade(3, "T1B", GOLD, Side::Buy, 2, dec!(100.5)),
        ]
    }

    fn live(opening: &Opening, trades: &[TradeChange]) -> Live {
        let mut out = Live::new(snapshot(clients()), opening, trades, &Gaps::default(), None);
        out.revalue(&market());
        out
    }

    fn of_client(code: &str) -> TotalOf {
        TotalOf::Client(code.into())
    }

    fn day_mtm(live: &Live, of: TotalOf) -> Decimal {
        live.total(&of).unwrap_or_else(|| panic!("no total of {of:?}")).money.day_mtm
    }

    #[test]
    fn totals_add_up_per_underlying_segment_client_and_broker_account() {
        let live = live(&opening(vec![line("C1", SHARE, 100), line("C1", INDEX_OPTION, -20)]), &some_trades());
        // 100 shares gained 10 each, 10 futures 1 each, 2 lots of gold half a rupee × 100, the sold option 5 each
        let c1 = |of: fn(Arc<str>) -> TotalOf| day_mtm(&live, of("C1".into()));
        assert_eq!(c1(|c| TotalOf::Underlying(c, COMPANY)), dec!(1010));
        assert_eq!(c1(|c| TotalOf::Segment(c, Segment::NseFo)), dec!(110));
        assert_eq!(c1(|c| TotalOf::Segment(c, Segment::Mcx)), dec!(100));
        assert_eq!(c1(TotalOf::Client), dec!(1210));
        assert_eq!(day_mtm(&live, of_client("C2")), dec!(-10));
        assert_eq!(day_mtm(&live, TotalOf::BrokerAccount("HOUSE".into())), dec!(1200));
        assert_eq!(c1(|c| TotalOf::Kind(c, Kind::Option)), dec!(100));
        let options = live.total(&TotalOf::Kind("C1".into(), Kind::Option)).unwrap().money;
        assert_eq!((options.value, options.cost), (dec!(-1900), dec!(-1800)));
    }

    #[test]
    fn each_contract_is_told_once_and_to_a_client_only_the_own_ones() {
        let live = live(&opening(vec![line("C1", SHARE, 100)]), &some_trades());
        let held = |clients: Option<&[String]>| {
            let mut ids: Vec<i64> = live.held_contracts(clients).iter().map(|c| c.contract.id).collect();
            ids.sort_unstable();
            ids
        };
        assert_eq!(held(None), [SHARE, SHARE_FUTURE, GOLD]);
        assert_eq!(held(Some(&["C2".into()])), [SHARE_FUTURE]);
        assert_eq!(held(Some(&["C2".into(), "C1".into()])), held(None));
        assert!(held(Some(&["NOBODY".into()])).is_empty());
    }

    #[test]
    fn a_price_changes_the_positions_in_its_contract_and_nothing_else() {
        let mut live = live(&opening(vec![line("C1", SHARE, 100)]), &some_trades());
        let market = market();
        let book = Arc::clone(live.book());
        assert_eq!(live.revalue(&market), 0);
        let news = News::Trade { token: SHARE_FUTURE, price: dec!(115), mark: TradeMark::Quantity(1) };
        market.take(Segment::NseFo, &news, ist::at(DAY, 10, 0));
        assert_eq!(live.revalue(&market), 2);
        assert_eq!(day_mtm(&live, of_client("C2")), dec!(-40));
        assert_eq!(day_mtm(&live, TotalOf::BrokerAccount("HOUSE".into())), dec!(1100));
        assert!(Arc::ptr_eq(&book, live.book()), "a price is not a change of the book");
    }

    #[test]
    fn only_the_clients_whose_figures_changed_are_named() {
        let mut live = live(&opening(vec![line("C1", SHARE, 100)]), &some_trades());
        let market = market();
        let since = |live: &Live, changes| {
            let mut codes: Vec<String> = live.changed_since(changes).map(|(code, _)| code.to_string()).collect();
            codes.sort();
            codes
        };
        assert_eq!(since(&live, 0), ["C1", "C2", "C3"], "for whoever comes new, everyone changed");
        let seen = live.changes();
        live.revalue(&market);
        assert!(since(&live, seen).is_empty());

        let news = News::Trade { token: GOLD, price: dec!(102), mark: TradeMark::Quantity(1) };
        market.take(Segment::Mcx, &news, ist::at(DAY, 10, 0));
        live.revalue(&market);
        assert_eq!(since(&live, seen), ["C1"]);
        let seen = live.changes();
        live.apply(&[trade(4, "T2", SHARE, Side::Buy, 1, dec!(100))], &Gaps::default());
        assert_eq!(since(&live, seen), ["C2"]);

        // positions that are built again say that everyone changed
        let seen = live.changes();
        let again = Live::new(snapshot(clients()), &opening(vec![]), &[], &Gaps::default(), Some(&live));
        assert_eq!(since(&again, seen).len(), 3);
    }

    #[test]
    fn t3_t5_only_a_trade_that_counts_is_in_the_position() {
        let mut live = live(&opening(vec![]), &some_trades());
        let repeat =
            TradeChange { standing: Standing::Repeat, ..trade(4, "T1", SHARE_FUTURE, Side::Buy, 10, dec!(111)) };
        assert_eq!(live.apply(std::slice::from_ref(&repeat), &Gaps::default()), 0);
        let before = Arc::clone(live.book().client("C1").unwrap());

        // the source that was first drops the trade, and the other one takes its place
        let dropped = TradeChange { standing: Standing::Replaced, ..some_trades()[0].clone() };
        let instead = TradeChange { standing: Standing::Counts, ..repeat };
        assert_eq!(live.apply(&[dropped, instead.clone()], &Gaps::default()), 2);
        assert_eq!(**live.book().client("C1").unwrap(), *before, "nothing changed for the client");

        // and then the other one drops it too
        live.apply(&[TradeChange { standing: Standing::Replaced, ..instead }], &Gaps::default());
        let c1 = live.book().client("C1").unwrap();
        assert_eq!(c1.holdings.iter().map(|h| h.contract).collect::<Vec<_>>(), [GOLD]);
        assert!(c1.restated > before.restated);
    }

    #[test]
    fn o5_a_corrected_opening_line_restates_its_client_and_nobody_else() {
        let lines = || vec![line("C1", SHARE, 100), line("C2", SHARE, 1), line("C3", GOLD, 1)];
        let before = live(&opening(lines()), &some_trades());
        let restated = |live: &Live| ["C1", "C2", "C3"].map(|c| live.book().client(c).unwrap().restated);
        let after = |opening: &Opening, trades: &[TradeChange]| {
            restated(&Live::new(snapshot(clients()), opening, trades, &Gaps::default(), Some(&before)))
        };
        assert_eq!(restated(&before), [0, 0, 0]);
        assert_eq!(after(&opening(lines()), &some_trades()), [0, 0, 0], "the same file again");
        let mut corrected = lines();
        corrected[0].quantity = 90;
        assert_eq!(after(&opening(corrected), &some_trades()), [1, 0, 0]);
        let unknown = Opening { unrecognised: vec!["C2".into()], ..opening(lines()) };
        assert_eq!(after(&unknown, &some_trades()), [0, 1, 0]);

        let mut trades = some_trades();
        trades.push(trade(4, "C3", SHARE, Side::Buy, 1, dec!(100)));
        assert_eq!(after(&opening(lines()), &trades), [0, 0, 0], "a new trade corrects nothing");
        trades[1].standing = Standing::Replaced;
        assert_eq!(after(&opening(lines()), &trades), [0, 1, 0]);
        let another_day = Opening { day: DAY.tomorrow().unwrap(), ..opening(lines()) };
        assert_eq!(after(&another_day, &[]), [1, 1, 1]);
    }

    #[test]
    fn t6_an_unknown_trade_id_is_a_pending_client_until_the_list_names_the_owner() {
        let trades = [trade(1, "T9", SHARE, Side::Buy, 5, dec!(100))];
        let before = live(&opening(vec![line("T9", GOLD, 1), line("C2", SHARE, 1)]), &trades);
        let pending = before.book().client("T9").unwrap();
        assert!(pending.pending);
        assert_eq!(pending.holdings.len(), 2);

        let mut list = clients();
        list[2].trade_ids.push(TradeId::everywhere("T9"));
        let opening = opening(vec![line("T9", GOLD, 1), line("C2", SHARE, 1)]);
        let after = Live::new(snapshot(list), &opening, &trades, &Gaps::default(), Some(&before));
        assert!(after.book().client("T9").is_none());
        let owner = after.book().client("C3").unwrap();
        assert_eq!((owner.pending, owner.holdings.len()), (false, 2));
        assert_eq!((owner.restated, after.book().client("C2").unwrap().restated), (1, 0));
    }

    #[test]
    fn t6_a_trade_id_of_two_clients_goes_by_the_segment_of_the_contract() {
        let mut list = clients();
        list[2].trade_ids.push(TradeId { id: "T1".into(), segment: Some(Segment::Mcx) });
        let trades = [
            trade(1, "T1", SHARE_FUTURE, Side::Buy, 10, dec!(111)),
            trade(2, "T1", GOLD, Side::Sell, 2, dec!(100)),
            trade(3, "T1", SHARE, Side::Buy, 7, dec!(100)),
        ];
        let opening = Opening {
            booked: vec![Booked { segment: Some(Segment::Mcx), ..booked("T1", dec!(25)) }],
            ..opening(vec![line("T1", GOLD, 5), line("T1", SHARE, 1)])
        };
        let mut live = Live::new(snapshot(list), &opening, &trades, &Gaps::default(), None);
        let net = |live: &Live, code: &str| -> Vec<(i64, i64)> {
            live.book().client(code).unwrap().holdings.iter().map(|h| (h.contract, h.net())).collect()
        };
        assert_eq!(net(&live, "C1"), [(SHARE, 8), (SHARE_FUTURE, 10)]);
        assert_eq!(net(&live, "C3"), [(GOLD, 3)]);
        assert_eq!(live.clients[2].booked.len(), 1);
        assert!(live.book().client("T1").is_none());

        let complete = |live: &Live| ["C1", "C3"].map(|code| live.book().client(code).unwrap().complete);
        let waiting =
            |segment| Gaps { waiting: vec![WaitingLine { segment, trade_id: "T1".into() }], ..Gaps::default() };
        live.apply(&[], &waiting(Some(Segment::Mcx)));
        assert_eq!(complete(&live), [true, false]);
        live.apply(&[], &waiting(None));
        assert_eq!(complete(&live), [false, false]);
        assert!(live.book().client("C2").is_none_or(|c| c.complete));
    }

    #[test]
    fn t7_a_client_with_a_line_whose_contract_is_unknown_is_not_complete() {
        let mut live = live(&opening(vec![]), &some_trades());
        assert!(live.book().client("C1").unwrap().complete);
        live.apply(
            &[],
            &Gaps { waiting: vec![WaitingLine { segment: None, trade_id: "T1B".into() }], ..Gaps::default() },
        );
        assert!(!live.book().client("C1").unwrap().complete);
        assert!(live.book().client("C2").unwrap().complete);
        live.apply(&[], &Gaps::default());
        assert!(live.book().client("C1").unwrap().complete);
        live.apply(&[trade(9, "T2", 999, Side::Buy, 1, dec!(1))], &Gaps::default());
        assert!(!live.book().client("C2").unwrap().complete);
    }

    #[test]
    fn o1_trades_from_before_the_opening_are_in_it_already() {
        let early = TradeChange { day: date(2026, 12, 28), ..some_trades()[0].clone() };
        let live = live(&opening(vec![line("C1", SHARE_FUTURE, 10)]), &[early]);
        assert_eq!(live.book().client("C1").unwrap().holdings[0].net(), 10);
    }

    #[test]
    fn o3_several_lines_for_one_client_and_contract_are_added_up() {
        let live = live(&opening(vec![line("C1", SHARE, 100), line("C1", SHARE, -30), line("T1", SHARE, 5)]), &[]);
        assert_eq!(live.len(), 1);
        assert_eq!(live.book().client("C1").unwrap().holdings[0].carried, 75);
        // 75 are worth 110 now and cost 90 each
        assert_eq!(live.total(&of_client("C1")).unwrap().money.month_mtm, dec!(1500));
    }

    #[test]
    fn o4_what_was_booked_this_month_counts_for_the_client_and_the_broker_account() {
        let booked = Opening { booked: vec![booked("C2", dec!(-750))], ..opening(vec![line("C2", SHARE, 10)]) };
        let live = live(&booked, &[]);
        assert_eq!(live.total(&of_client("C2")).unwrap().money.month_mtm, dec!(-550));
        assert_eq!(live.total(&TotalOf::BrokerAccount("HOUSE".into())).unwrap().money.month_mtm, dec!(-550));
        assert_eq!(live.total(&TotalOf::Segment("C2".into(), Segment::NseCash)).unwrap().money.month_mtm, dec!(200));
        assert_eq!(live.total(&of_client("C2")).unwrap().money.day_mtm, dec!(100));
    }

    #[test]
    fn e1_a_source_that_cannot_be_read_makes_the_book_uncertain_and_changes_no_client() {
        let mut live = live(&opening(vec![line("C1", SHARE, 100)]), &[]);
        let before = Arc::clone(live.book());
        live.apply(&[], &Gaps { sources: vec!["One".into()], ..Gaps::default() });
        let after = live.book();
        assert_eq!((&after.missing_sources[..], &after.clients), (&["One".to_string()][..], &before.clients));
        assert!(after.number > before.number);
        live.apply(&[], &Gaps::default());
        assert!(live.book().missing_sources.is_empty());
    }

    #[test]
    fn e7_an_opening_line_without_a_contract_leaves_its_client_incomplete() {
        let missing = Opening { unrecognised: vec!["C1".into()], ..opening(vec![line("C2", SHARE, 1)]) };
        let live = live(&missing, &[]);
        assert!(!live.book().client("C1").unwrap().complete);
        assert!(live.book().client("C2").unwrap().complete);
    }

    #[test]
    fn m5_a_total_that_is_wrong_is_found_and_corrected() {
        let opening = Opening { booked: vec![booked("C1", dec!(7))], ..opening(vec![line("C1", SHARE, 100)]) };
        let mut live = live(&opening, &some_trades());
        assert_eq!(live.recount(100), [], "nothing is wrong");
        let right = *live.total(&of_client("C1")).unwrap();
        for of in [of_client("C1"), TotalOf::BrokerAccount("HOUSE".into())] {
            let at = live.total_at[&of];
            live.totals[at].1.money.day_mtm += dec!(0.01);
        }
        assert_eq!(live.recount(100), [of_client("C1"), TotalOf::BrokerAccount("HOUSE".into())]);
        assert_eq!(live.total(&of_client("C1")), Some(&right));
        assert_eq!(live.recount(100), []);
    }

    #[test]
    fn e9_after_a_restart_everything_is_as_before() {
        let opening = opening(vec![line("C1", SHARE, 100), line("C3", INDEX_OPTION, 5)]);
        let (mut step_by_step, mut all) = (live(&opening, &[]), some_trades());
        for t in some_trades() {
            step_by_step.apply(&[t], &Gaps::default());
            step_by_step.revalue(&market());
        }
        let dropped = TradeChange { standing: Standing::Replaced, ..all[0].clone() };
        step_by_step.apply(std::slice::from_ref(&dropped), &Gaps::default());
        all[0] = dropped;
        let again = live(&opening, &all);
        for code in ["C1", "C2", "C3"] {
            assert_eq!(step_by_step.totals_of(code), again.totals_of(code));
            let (one, other) = (step_by_step.book().client(code).unwrap(), again.book().client(code).unwrap());
            assert_eq!((&one.holdings, one.complete), (&other.holdings, other.complete));
        }
    }

    #[test]
    fn only_a_client_who_changed_has_a_new_version() {
        let mut live = live(&opening(vec![line("C1", SHARE, 100), line("C2", SHARE, 1)]), &[]);
        let version = |live: &Live, code: &str| live.book().client(code).unwrap().version;
        let (c1, c2) = (version(&live, "C1"), version(&live, "C2"));
        live.apply(&[trade(1, "T1", SHARE, Side::Sell, 5, dec!(100))], &Gaps::default());
        assert!(version(&live, "C1") > c1);
        assert_eq!(version(&live, "C2"), c2);

        // and loading the same day again changes nobody
        let trades = [trade(1, "T1", SHARE, Side::Sell, 5, dec!(100))];
        let opening = opening(vec![line("C1", SHARE, 100), line("C2", SHARE, 1)]);
        let again = Live::new(snapshot(clients()), &opening, &trades, &Gaps::default(), Some(&live));
        assert_eq!(version(&again, "C1"), version(&live, "C1"));
        assert!(again.book().number > live.book().number);
    }

    #[test]
    fn a_position_that_is_closed_within_the_day_keeps_its_gain() {
        let trades = [trade(1, "T1", SHARE, Side::Buy, 5, dec!(100)), trade(2, "T1", SHARE, Side::Sell, 5, dec!(103))];
        let live = live(&opening(vec![]), &trades);
        let total = live.total(&of_client("C1")).unwrap();
        assert_eq!((total.money.day_mtm, total.money.exposure, total.money.sold), (dec!(15), dec!(0), dec!(515)));
        assert_eq!(live.positions_of("C1").len(), 1);
    }
}
