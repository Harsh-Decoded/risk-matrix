//! The margins of every client and broker account, kept up to date. Only what a change can touch is calculated again.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use jiff::Timestamp;
use kernel::Segment;
use rust_decimal::Decimal;

use crate::domain::account::{AccountMargin, netted};
use crate::domain::basis::{Basis, On};
use crate::domain::cross::cross_margin;
use crate::domain::margin::{Margin, Parts, Prices, SegmentMargin, margin, margin_alone};
use crate::domain::peak::{PeakOf, Peaks};

/// What a client holds, as the positions say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientPositions {
    pub client: Arc<str>,
    /// The broker account that the client trades under.
    pub account: Option<Arc<str>>,
    /// Another number than before says that the past was corrected, and not only added to.
    pub restated: u64,
    /// False when something of the client is known to be missing.
    pub is_complete: bool,
    /// Contracts with the quantity brought into the day.
    pub carried: Vec<(i64, i64)>,
    /// Contracts with the quantity held now.
    pub held: Vec<(i64, i64)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClientMargin {
    /// With the newest files.
    pub now: Margin,
    /// With the day's first files: what the peak and the end of the day are measured by.
    pub for_the_peak: Margin,
    /// On the next trading day, when today's expiries are gone.
    pub tomorrow: Margin,
    /// What each contract that the client holds would need if it were the only one, `None` when something is missing for
    /// it. They add up to no margin that anybody pays: what they are more than `now` is what the positions offset.
    pub alone: BTreeMap<i64, Option<Decimal>>,
    /// Whether the positions are. A margin can be incomplete for reasons of its own.
    pub has_all_positions: bool,
}

impl ClientMargin {
    pub fn is_complete(&self) -> bool {
        self.has_all_positions && self.now.missing.is_empty()
    }
}

/// A price that a margin follows from. When none of them changes, neither does the margin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Priced {
    Contract(i64),
    Underlying(i64),
}

impl Priced {
    fn now(self, prices: &impl Prices) -> Option<Decimal> {
        match self {
            Self::Contract(id) => prices.of_contract(id),
            Self::Underlying(id) => prices.of_underlying(id),
        }
    }
}

type Used = BTreeMap<Priced, Option<Decimal>>;

/// Passes prices on and remembers them.
struct Remembering<'a, P> {
    prices: &'a P,
    used: RefCell<Used>,
}

impl<'a, P: Prices> Remembering<'a, P> {
    fn new(prices: &'a P) -> Self {
        Self { prices, used: RefCell::default() }
    }

    /// One price stays the same for a whole calculation, also when the market moves on.
    fn ask(&self, what: Priced) -> Option<Decimal> {
        *self.used.borrow_mut().entry(what).or_insert_with(|| what.now(self.prices))
    }
}

impl<P: Prices> Prices for Remembering<'_, P> {
    fn of_contract(&self, contract: i64) -> Option<Decimal> {
        self.ask(Priced::Contract(contract))
    }

    fn of_underlying(&self, underlying: i64) -> Option<Decimal> {
        self.ask(Priced::Underlying(underlying))
    }
}

fn have_moved(used: &Used, prices: &impl Prices) -> bool {
    used.iter().any(|(what, before)| what.now(prices) != *before)
}

struct Client {
    positions: ClientPositions,
    /// Positions or files are other ones than when the margin was calculated.
    is_stale: bool,
    margin: Arc<ClientMargin>,
    used: Used,
}

#[derive(Default)]
struct Account {
    clients: BTreeSet<Arc<str>>,
    is_stale: bool,
    margin: Arc<AccountMargin>,
    used: Used,
}

pub struct Live {
    newest: Arc<Basis>,
    first: Arc<Basis>,
    /// When the day's trading starts.
    start: Timestamp,
    clients: BTreeMap<Arc<str>, Client>,
    accounts: BTreeMap<Arc<str>, Account>,
    /// Accounts that take part in cross margin.
    with_cross_margin: BTreeSet<Arc<str>>,
    /// Whether trades of somebody unknown are missing, so that nobody's positions are certain.
    are_trades_missing: bool,
    peaks: Peaks,
    /// Clients whose peaks came from positions that were wrong, and whether the day's first files are other ones than
    /// before. Both wait for a calculation that counts: when the day is over, nothing could take the place of its peaks.
    corrected: BTreeSet<Arc<str>>,
    has_other_first_files: bool,
}

impl Live {
    /// The margins of one day. `peaks` are those kept so far.
    pub fn new(newest: Arc<Basis>, first: Arc<Basis>, start: Timestamp, peaks: Peaks) -> Self {
        Self {
            newest,
            first,
            start,
            clients: BTreeMap::new(),
            accounts: BTreeMap::new(),
            with_cross_margin: BTreeSet::new(),
            are_trades_missing: false,
            peaks,
            corrected: BTreeSet::new(),
            has_other_first_files: true,
        }
    }

    /// Other files of the same day, which can start earlier when a segment has joined it.
    pub fn use_files(&mut self, newest: Arc<Basis>, first: Arc<Basis>, start: Timestamp) {
        (self.newest, self.first, self.start) = (newest, first, start);
        self.has_other_first_files = true;
        self.start_over();
    }

    /// Whether the trades of an order system cannot be read now.
    pub fn miss_trades(&mut self, are_missing: bool) {
        if self.are_trades_missing != are_missing {
            self.are_trades_missing = are_missing;
            self.peaks.doubt_all(are_missing);
            self.start_over();
        }
    }

    fn start_over(&mut self) {
        self.clients.values_mut().for_each(|c| c.is_stale = true);
        self.accounts.values_mut().for_each(|a| a.is_stale = true);
    }

    /// The broker accounts that take part in cross margin.
    pub fn use_cross_margin(&mut self, accounts: BTreeSet<Arc<str>>) {
        for changed in accounts.symmetric_difference(&self.with_cross_margin) {
            if let Some(account) = self.accounts.get_mut(changed) {
                account.is_stale = true;
            }
        }
        self.with_cross_margin = accounts;
    }

    /// A client is new or holds something else than before.
    pub fn set(&mut self, positions: ClientPositions) {
        let client = Arc::clone(&positions.client);
        let before = self.clients.get(&client).map(|c| (c.positions.restated, c.positions.account.clone()));
        if let Some((restated, account)) = before {
            if restated != positions.restated {
                self.corrected.insert(Arc::clone(&client));
            }
            if account != positions.account {
                self.leave(&client, account);
            }
        }
        if let Some(account) = &positions.account {
            let account = self.accounts.entry(Arc::clone(account)).or_default();
            account.clients.insert(Arc::clone(&client));
            account.is_stale = true;
        }
        // until the next calculation the last margin stays
        let margin = self.clients.get(&client).map(|c| Arc::clone(&c.margin)).unwrap_or_default();
        self.clients.insert(client, Client { positions, is_stale: true, margin, used: Used::new() });
    }

    /// A client is not in the positions any more: nobody goes by this code.
    pub fn remove(&mut self, client: &Arc<str>) {
        if let Some(gone) = self.clients.remove(client) {
            self.leave(client, gone.positions.account);
            self.corrected.insert(Arc::clone(client));
        }
    }

    fn leave(&mut self, client: &Arc<str>, account: Option<Arc<str>>) {
        let Some(code) = account else { return };
        if let Some(account) = self.accounts.get_mut(&code) {
            account.clients.remove(client);
            account.is_stale = true;
            if account.clients.is_empty() {
                self.accounts.remove(&code);
            }
        }
    }

    /// Calculates what has changed. `at_the_start` are the prices that the day began with. `counts` is false outside of
    /// the day, when a margin is no peak of it. Says how many clients were calculated.
    pub fn calculate(
        &mut self,
        prices: &impl Prices,
        at_the_start: &impl Prices,
        now: Timestamp,
        counts: bool,
    ) -> usize {
        if counts {
            std::mem::take(&mut self.corrected).iter().for_each(|client| self.peaks.start_again(client));
            if std::mem::take(&mut self.has_other_first_files) {
                self.peaks.keep_only_those_of(&self.first, self.start);
            }
        }
        let mut calculated = 0;
        let has_two = !Arc::ptr_eq(&self.newest, &self.first);
        for (code, client) in &mut self.clients {
            let needs_start = counts && self.peaks.needs_start(code);
            if !client.is_stale && !needs_start && !have_moved(&client.used, prices) {
                continue;
            }
            let prices = Remembering::new(prices);
            let of =
                |basis: &Basis, on, positions: &[(i64, i64)]| margin(basis, on, positions.iter().copied(), &prices);
            let positions = &client.positions;
            let margins = of(&self.newest, On::Today, &positions.held);
            let for_the_peak = if has_two { of(&self.first, On::Today, &positions.held) } else { margins.clone() };
            if counts {
                if needs_start {
                    let start = margin(&self.first, On::Today, positions.carried.iter().copied(), at_the_start);
                    let at = self.start.min(now);
                    self.peaks.see_start(code, &self.first, &start, positions.is_complete, at);
                }
                self.peaks.see(code, &self.first, &for_the_peak, positions.is_complete, now);
            }
            let tomorrow = of(&self.newest, On::Tomorrow, &positions.held);
            let alone = positions.held.iter().map(|p| (p.0, margin_alone(&self.newest, *p, &prices))).collect();
            let has_all_positions = positions.is_complete && !self.are_trades_missing;
            client.margin = Arc::new(ClientMargin { now: margins, for_the_peak, tomorrow, alone, has_all_positions });
            client.used = prices.used.into_inner();
            client.is_stale = false;
            calculated += 1;
        }
        self.calculate_accounts(prices);
        calculated
    }

    fn calculate_accounts(&mut self, prices: &impl Prices) {
        for (code, account) in &mut self.accounts {
            let clients = || account.clients.iter().filter_map(|code| self.clients.get(code));
            let of_clients = clients().map(|c| c.margin.now.total()).sum();
            let is_stale = account.is_stale || have_moved(&account.used, prices);
            if !is_stale && account.margin.of_clients == of_clients {
                continue;
            }
            let (margin, cross) = if is_stale {
                let prices = Remembering::new(prices);
                let held = netted(clients().flat_map(|c| c.positions.held.iter().copied()));
                let margin = margin(&self.newest, On::Today, held.iter().map(|(c, q)| (*c, *q)), &prices);
                let takes_part = self.with_cross_margin.contains(code);
                let cross = takes_part.then(|| cross_margin(&self.newest, &held, &margin, &prices));
                account.used = prices.used.into_inner();
                (margin, cross.unwrap_or_default())
            } else {
                (account.margin.margin.clone(), account.margin.cross.clone())
            };
            let has_all_positions = !self.are_trades_missing && clients().all(|c| c.positions.is_complete);
            account.margin = Arc::new(AccountMargin { margin, of_clients, cross, has_all_positions });
            account.is_stale = false;
        }
    }

    /// Every client with the margin of the last calculation.
    pub fn clients(&self) -> impl Iterator<Item = (&Arc<str>, &Arc<ClientMargin>)> {
        self.clients.iter().map(|(code, c)| (code, &c.margin))
    }

    pub fn accounts(&self) -> impl Iterator<Item = (&Arc<str>, &Arc<AccountMargin>)> {
        self.accounts.iter().map(|(code, a)| (code, &a.margin))
    }

    pub fn peaks(&self) -> &Peaks {
        &self.peaks
    }

    pub fn peaks_mut(&mut self) -> &mut Peaks {
        &mut self.peaks
    }

    /// The margins that a sample keeps, of every segment. `is_open` says which ones the clearing corporations look at then.
    pub fn sample(&self, is_open: impl Fn(Segment) -> bool) -> Vec<SampleMargin> {
        let mut out = Vec::new();
        for (code, client) in &self.clients {
            let margin = &client.margin.for_the_peak;
            let has_all = client.positions.is_complete && !self.are_trades_missing;
            let part = |part: &SegmentMargin| {
                let segment = part.segment;
                SampleMargin {
                    client: Arc::clone(code),
                    of: PeakOf::Segment(segment),
                    parts: part.parts(),
                    is_complete: has_all && margin.is_complete_in(segment, &self.first),
                    was_open: is_open(segment),
                    file: self.first.segments[&segment].file.as_ref().map(|f| Arc::clone(&f.name)),
                }
            };
            out.extend(margin.segments.iter().map(part));
            let is_nothing_known = margin.segments.is_empty() && !(has_all && margin.missing.is_empty());
            if is_nothing_known {
                out.push(SampleMargin {
                    client: Arc::clone(code),
                    of: PeakOf::Everything,
                    parts: Parts::default(),
                    is_complete: false,
                    was_open: true,
                    file: None,
                });
            }
        }
        out
    }
}

/// A client's margin in one segment at the moment of a sample. It stands for everything only when nothing is known of
/// the client but that something is missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SampleMargin {
    pub client: Arc<str>,
    pub of: PeakOf,
    pub parts: Parts,
    pub is_complete: bool,
    /// Whether the segment traded or closed at the moment.
    pub was_open: bool,
    pub file: Option<Arc<str>>,
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use jiff::ToSpan;
    use rust_decimal::dec;

    use super::*;
    use crate::domain::made_up::*;

    /// One price for every share. It counts how often somebody asks.
    struct Market {
        price: Cell<Decimal>,
    }

    impl Prices for Market {
        fn of_contract(&self, _: i64) -> Option<Decimal> {
            Some(self.price.get())
        }

        fn of_underlying(&self, _: i64) -> Option<Decimal> {
            Some(self.price.get())
        }
    }

    struct Desk {
        future: i64,
        far_future: i64,
        share: i64,
        live: Live,
        market: Market,
    }

    fn at(minute: i64) -> Timestamp {
        Timestamp::from_second(1_800_000_000).unwrap() + minute.minutes()
    }

    impl Desk {
        /// On the expiry day of the first future.
        fn new() -> Self {
            let mut day = Day::new(JAN);
            let future = day.future(Segment::NseFo, "ALPHA", JAN);
            let far_future = day.future(Segment::NseFo, "ALPHA", FEB);
            let share = day.share("BETA", Some(dec!(20)));
            let basis = Arc::new(day.basis());
            let live = Live::new(Arc::clone(&basis), basis, at(0), Peaks::default());
            Self { future, far_future, share, live, market: Market { price: Cell::new(dec!(1000)) } }
        }

        fn set(&mut self, client: &str, account: Option<&str>, held: &[(i64, i64)]) {
            self.live.set(ClientPositions {
                client: client.into(),
                account: account.map(Arc::from),
                restated: 0,
                is_complete: true,
                carried: vec![],
                held: held.to_vec(),
            });
        }

        fn calculate(&mut self, minute: i64) -> usize {
            self.live.calculate(&self.market, &Market { price: Cell::new(dec!(1000)) }, at(minute), true)
        }

        fn margin(&self, client: &str) -> Arc<ClientMargin> {
            Arc::clone(&self.live.clients[client].margin)
        }

        /// The highest margin of a client today.
        fn peak(&self, client: &str) -> Decimal {
            self.live.peaks().of(client, PeakOf::Everything).map_or(Decimal::ZERO, |p| p.margin)
        }

        fn account(&self, code: &str) -> Arc<AccountMargin> {
            Arc::clone(&self.live.accounts[code].margin)
        }
    }

    #[test]
    fn only_what_a_change_touches_is_calculated_again() {
        let mut desk = Desk::new();
        desk.set("FUTURES", None, &[(desk.future, 100)]);
        desk.set("SHARES", None, &[(desk.share, 10)]);
        assert_eq!(desk.calculate(0), 2);
        assert_eq!(desk.calculate(1), 0, "nothing has changed");
        desk.market.price.set(dec!(1100));
        assert_eq!(desk.calculate(2), 1, "only shares follow their price");
        assert_eq!(desk.margin("SHARES").now.total(), dec!(2200));
        desk.set("FUTURES", None, &[(desk.future, 200)]);
        assert_eq!(desk.calculate(3), 1);
        let basis = Arc::clone(&desk.live.newest);
        desk.live.use_files(Arc::clone(&basis), basis, at(0));
        assert_eq!(desk.calculate(4), 2, "other files touch everybody");
    }

    #[test]
    fn tomorrows_margin_leaves_out_what_expires_today() {
        let mut desk = Desk::new();
        desk.set("C1", None, &[(desk.future, 100), (desk.far_future, 100)]);
        desk.set("C2", None, &[(desk.far_future, 100)]);
        desk.calculate(0);
        let (one, two) = (desk.margin("C1"), desk.margin("C2"));
        assert!(one.now.total() > two.now.total());
        assert_eq!(one.tomorrow, two.tomorrow);
    }

    #[test]
    fn r16_the_margin_of_each_position_alone_follows_its_quantity_and_price() {
        let mut desk = Desk::new();
        let (future, share) = (desk.future, desk.share);
        desk.set("C1", None, &[(future, 100), (share, 10)]);
        desk.calculate(0);
        assert_eq!(desk.margin("C1").alone, BTreeMap::from([(future, Some(dec!(13500))), (share, Some(dec!(2000)))]));
        desk.market.price.set(dec!(1100));
        desk.set("C1", None, &[(future, -200), (share, 10)]);
        desk.calculate(1);
        assert_eq!(desk.margin("C1").alone, BTreeMap::from([(future, Some(dec!(27000))), (share, Some(dec!(2200)))]));
        desk.set("C1", None, &[(share, 10)]);
        desk.calculate(2);
        assert_eq!(desk.margin("C1").alone.keys().collect::<Vec<_>>(), [&share]);
    }

    #[test]
    fn r10_an_account_follows_its_clients() {
        let mut desk = Desk::new();
        desk.set("C1", Some("A"), &[(desk.future, 300)]);
        desk.set("C2", Some("A"), &[(desk.future, -300), (desk.share, 10)]);
        desk.calculate(0);
        let account = desk.account("A");
        assert_eq!(account.margin.total(), dec!(2000), "the futures cancel each other out");
        assert_eq!(account.of_clients, desk.margin("C1").now.total() + desk.margin("C2").now.total());

        desk.market.price.set(dec!(500));
        desk.calculate(1);
        assert_eq!(desk.account("A").margin.total(), dec!(1000));

        desk.set("C2", Some("B"), &[(desk.future, -300)]);
        desk.calculate(2);
        assert_eq!(desk.account("A").margin, desk.margin("C1").now);
        assert_eq!(desk.account("B").saved_by_netting(), dec!(0));
        desk.live.remove(&"C2".into());
        assert_eq!(desk.live.accounts().map(|(code, _)| &**code).collect::<Vec<_>>(), ["A"]);
    }

    #[test]
    fn e5_an_account_is_incomplete_when_one_of_its_clients_is() {
        let mut desk = Desk::new();
        desk.set("C1", Some("A"), &[(desk.future, 300)]);
        desk.set("C2", Some("A"), &[]);
        desk.calculate(0);
        assert!(desk.account("A").is_complete());
        let positions = desk.live.clients["C2"].positions.clone();
        desk.live.set(ClientPositions { is_complete: false, ..positions });
        desk.calculate(1);
        assert!(!desk.margin("C2").is_complete() && !desk.account("A").is_complete());
    }

    #[test]
    fn e5_while_the_trades_of_an_order_system_are_missing_no_margin_is_complete() {
        let mut desk = Desk::new();
        desk.set("C1", Some("A"), &[(desk.future, 300)]);
        desk.calculate(0);
        desk.live.peaks_mut().take_unsaved();
        let is_complete = |desk: &mut Desk| {
            let peaks = desk.live.peaks_mut().take_unsaved();
            let peak = peaks[0].1.iter().all(|(_, p)| p.is_complete);
            let sample = desk.live.sample(|_| true)[0].is_complete;
            [desk.margin("C1").is_complete(), desk.account("A").is_complete(), sample, peak]
        };
        desk.live.miss_trades(true);
        desk.calculate(1);
        assert_eq!(is_complete(&mut desk), [false; 4]);
        desk.live.miss_trades(false);
        desk.calculate(2);
        assert_eq!(is_complete(&mut desk), [true; 4]);
        desk.live.miss_trades(false);
        assert!(desk.live.peaks_mut().take_unsaved().is_empty());
    }

    #[test]
    fn r11_cross_margin_is_switched_on_for_single_accounts() {
        let mut day = Day::new(MONDAY);
        let (future, share) = (day.future(Segment::NseFo, "ALPHA", JAN), day.share("ALPHA", Some(dec!(20))));
        let basis = Arc::new(day.basis());
        let mut desk = Desk::new();
        desk.live.use_files(Arc::clone(&basis), basis, at(0));
        for account in ["A", "B"] {
            desk.set(&format!("{account}1"), Some(account), &[(future, -100)]);
            desk.set(&format!("{account}2"), Some(account), &[(share, 100)]);
        }
        desk.live.use_cross_margin(BTreeSet::from(["A".into()]));
        desk.calculate(0);
        let whole = desk.account("B").total();
        assert_eq!((desk.account("A").margin.total(), desk.account("A").total()), (whole, whole / dec!(4)));

        desk.live.use_cross_margin(BTreeSet::from(["B".into()]));
        assert_eq!(desk.calculate(1), 0, "the clients stay as they are");
        assert_eq!((desk.account("A").total(), desk.account("B").total()), (whole, whole / dec!(4)));
    }

    #[test]
    fn r12_a_trade_never_starts_the_peak_again_and_a_correction_does() {
        let mut desk = Desk::new();
        let positions = |restated, carried, held| ClientPositions {
            client: "C1".into(),
            account: None,
            restated,
            is_complete: true,
            carried: vec![(1, carried)],
            held: vec![(1, held)],
        };
        assert_eq!(desk.future, 1);
        desk.live.set(positions(0, 500, 100));
        desk.calculate(5);
        let start = desk.peak("C1");
        assert!(start > desk.margin("C1").now.total(), "the start of the day counts");
        assert_eq!(desk.live.peaks().of("C1", PeakOf::Everything).unwrap().at, at(0));
        desk.live.set(positions(0, 500, 50));
        desk.calculate(6);
        assert_eq!(desk.peak("C1"), start);
        desk.live.set(positions(1, 200, 50));
        desk.calculate(7);
        assert_eq!(desk.peak("C1"), start / dec!(500) * dec!(200));
    }

    #[test]
    fn outside_of_the_day_a_margin_is_no_peak() {
        let mut desk = Desk::new();
        let positions = |restated, held| ClientPositions {
            client: "C1".into(),
            account: None,
            restated,
            is_complete: true,
            carried: vec![],
            held: vec![(1, held)],
        };
        desk.live.set(positions(0, 100));
        desk.live.calculate(&desk.market, &desk.market, at(0), false);
        assert_eq!(desk.peak("C1"), dec!(0));
        assert!(desk.margin("C1").now.total() > dec!(0));
        assert_eq!(desk.calculate(1), 1, "the start of the day is still to be seen");
        let peak = desk.peak("C1");
        assert!(peak > dec!(0));

        // when the day is over, a correction or other files leave its peaks as they are
        desk.live.set(positions(1, 10));
        let other = Arc::new(Day::new(JAN).basis());
        desk.live.use_files(Arc::clone(&other), other, at(0));
        desk.live.calculate(&desk.market, &desk.market, at(2), false);
        assert_eq!(desk.peak("C1"), peak);
        desk.live.peaks_mut().take_unsaved();
        desk.live.remove(&"C1".into());
        desk.live.calculate(&desk.market, &desk.market, at(3), false);
        assert_eq!((desk.peak("C1"), desk.live.peaks_mut().take_unsaved()), (peak, vec![]));
    }

    #[test]
    fn r12_the_start_of_the_day_has_the_prices_of_the_start() {
        let mut desk = Desk::new();
        desk.live.set(ClientPositions {
            client: "C1".into(),
            account: None,
            restated: 0,
            is_complete: true,
            carried: vec![(desk.share, 100)],
            held: vec![],
        });
        desk.market.price.set(dec!(1500));
        desk.calculate(300);
        assert_eq!(desk.peak("C1"), dec!(20000), "a fifth of 1,000 and not of 1,500");
    }

    #[test]
    fn r13_a_sample_has_every_segment_and_says_which_of_them_count_then() {
        let mut desk = Desk::new();
        desk.set("C1", None, &[(desk.future, 100), (desk.share, 10)]);
        desk.set("C2", None, &[(desk.future, 100), (999, 1)]);
        desk.set("C3", None, &[(999, 1)]);
        desk.calculate(0);
        let all = desk.live.sample(|s| s == Segment::NseCash);
        let [cash, future, other, unknown] = &all[..] else { panic!("{all:?}") };
        assert_eq!((&*cash.client, cash.parts.cash, cash.is_complete, &cash.file), ("C1", dec!(2000), true, &None));
        assert_eq!((&*future.client, future.is_complete, future.file.is_some()), ("C1", true, true));
        assert_eq!((cash.was_open, future.was_open, other.was_open), (true, false, false));
        assert_eq!((&*other.client, other.is_complete), ("C2", false), "one of its contracts is unknown");
        assert_eq!((&*unknown.client, unknown.of, unknown.is_complete), ("C3", PeakOf::Everything, false));
        assert!(unknown.was_open);
    }
}
