//! Joins live positions, prices and margin files, and keeps the margins of a day up to date with them.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::{Check, Segment, State, ist};
use market_data::Market;
use positions::{Book, ClientBook, valuation_price};
use reference::{Hours, Snapshot, in_words};
use rust_decimal::Decimal;

use crate::application::bases::Bases;
use crate::application::margins::Margins;
use crate::domain::closing::ClosingPrices;
use crate::domain::live::{ClientPositions, Live, SampleMargin};
use crate::domain::margin::Prices;
use crate::domain::peak::Peaks;
use crate::domain::sample::{Sample, SampleState, plan};

/// The latest trading day in a snapshot: the one that peaks and samples belong to.
pub fn trading_day(snapshot: &Snapshot) -> Option<Date> {
    snapshot.days.values().map(|d| d.date).max()
}

/// The hours of the segments that trade on the day.
fn hours(snapshot: &Snapshot) -> Vec<(Segment, Hours)> {
    let Some(day) = trading_day(snapshot) else { return Vec::new() };
    let is_loaded = |s: &Segment| snapshot.days.get(s).is_some_and(|d| d.date == day);
    let hours = |s| Some((s, snapshot.calendar.hours(s, day)?));
    Segment::ALL.into_iter().filter(is_loaded).filter_map(hours).collect()
}

/// The samples to take on the day of a snapshot, beyond those that are `known`. `random` gives any number.
pub fn planned_samples(snapshot: &Snapshot, known: &[Sample], random: impl FnMut() -> u64) -> Vec<Sample> {
    plan(&hours(snapshot), known, random)
}

/// Prices of the market. A share that nobody traded today stands at its last close.
struct MarketPrices<'a> {
    market: &'a Market,
    closing: &'a ClosingPrices,
    shares: &'a HashMap<i64, (Segment, usize)>,
}

impl Prices for MarketPrices<'_> {
    fn of_contract(&self, contract: i64) -> Option<Decimal> {
        let (segment, place) = self.shares.get(&contract)?;
        let contract = self.market.day().days.get(segment)?.contracts().get(*place)?;
        let quote = self.market.slot(contract.id).map(|slot| self.market.quote(slot)).unwrap_or_default();
        valuation_price(contract, &quote).map(|p| p.price)
    }

    fn of_underlying(&self, underlying: i64) -> Option<Decimal> {
        self.market.spot(underlying).or_else(|| self.closing.of_underlying(underlying))
    }
}

/// What follows from a snapshot.
struct Day {
    date: Date,
    hours: HashMap<Segment, Hours>,
    closing: ClosingPrices,
    /// Where each share stands in the snapshot.
    shares: HashMap<i64, (Segment, usize)>,
    /// The broker account of each client that has one.
    accounts: HashMap<String, Arc<str>>,
}

impl Day {
    fn new(snapshot: &Snapshot, date: Date) -> Self {
        let mut shares = HashMap::new();
        for segment in [Segment::NseCash, Segment::BseCash] {
            let contracts = snapshot.days.get(&segment).into_iter().flat_map(|d| d.contracts().iter().enumerate());
            shares.extend(contracts.map(|(place, c)| (c.id, (segment, place))));
        }
        let account = |c: &reference::Client| Some((c.code.clone(), Arc::from(c.broker_account.as_deref()?)));
        Self {
            date,
            hours: hours(snapshot).into_iter().collect(),
            closing: ClosingPrices::new(snapshot),
            shares,
            accounts: snapshot.clients.iter().filter_map(account).collect(),
        }
    }

    /// When the first of its segments opens.
    fn start(&self) -> Timestamp {
        self.hours.values().map(|h| h.open).min().unwrap_or_else(|| ist::at(self.date, 0, 0))
    }

    fn positions_of(&self, client: &ClientBook) -> ClientPositions {
        let quantities = |of: fn(&positions::Holding) -> i64| {
            client.holdings.iter().map(|h| (h.contract, of(h))).filter(|(_, quantity)| *quantity != 0).collect()
        };
        ClientPositions {
            client: Arc::clone(&client.client),
            account: self.accounts.get(&*client.client).cloned(),
            restated: client.restated,
            is_complete: client.complete,
            carried: quantities(|h| h.carried),
            held: quantities(|h| h.net()),
        }
    }
}

/// The broker accounts that take part in cross margin.
fn with_cross_margin(snapshot: &Snapshot) -> BTreeSet<Arc<str>> {
    let accounts = snapshot.broker_accounts.iter().filter(|a| a.has_cross_margin);
    accounts.map(|a| Arc::from(a.code.as_str())).collect()
}

pub struct Keeper {
    day: Day,
    bases: Arc<Bases>,
    live: Live,
    samples: Vec<Sample>,
    /// Whether the samples are those of all segments that are loaded.
    has_plan: bool,
    /// The number of the book that was taken in, and the version of each client in it.
    book: Option<u64>,
    versions: HashMap<Arc<str>, u64>,
    /// Order systems whose trades that book does not have.
    missing_sources: Vec<String>,
}

impl Keeper {
    /// `peaks` are those kept so far. `None` for a snapshot without any trading day.
    pub fn new(bases: Arc<Bases>, peaks: Peaks) -> Option<Self> {
        let day = Day::new(&bases.day, trading_day(&bases.day)?);
        let mut live = Live::new(Arc::clone(&bases.newest), Arc::clone(&bases.first), day.start(), peaks);
        live.use_cross_margin(with_cross_margin(&bases.day));
        Some(Self {
            day,
            bases,
            live,
            samples: Vec::new(),
            has_plan: false,
            book: None,
            versions: HashMap::new(),
            missing_sources: Vec::new(),
        })
    }

    pub fn trading_day(&self) -> Date {
        self.day.date
    }

    pub fn follows(&self, bases: &Arc<Bases>) -> bool {
        Arc::ptr_eq(&self.bases, bases)
    }

    /// Newer contracts, clients or files of the same day. What the clients held before stays known, so that a
    /// correction that comes with them is noticed.
    pub fn renew(&mut self, bases: Arc<Bases>) {
        self.day = Day::new(&bases.day, self.day.date);
        self.live.use_files(Arc::clone(&bases.newest), Arc::clone(&bases.first), self.day.start());
        self.live.use_cross_margin(with_cross_margin(&bases.day));
        // a segment that was not loaded before has moments of its own
        self.has_plan &= Arc::ptr_eq(&self.bases.day, &bases.day);
        self.bases = bases;
        self.book = None;
        self.versions.clear();
    }

    /// The day whose samples are not planned yet.
    pub fn needs_plan(&self) -> Option<&Arc<Snapshot>> {
        (!self.has_plan).then_some(&self.bases.day)
    }

    /// The samples as they are planned for the segments of `day`.
    pub fn use_plan(&mut self, day: &Arc<Snapshot>, samples: Vec<Sample>) {
        self.samples = samples;
        self.has_plan = Arc::ptr_eq(&self.bases.day, day);
    }

    /// Brings all margins up to date. The book and the market are of the same snapshot as the files.
    pub fn calculate(&mut self, book: &Book, market: &Market, now: Timestamp) -> Margins {
        self.take_in(book);
        let Day { closing, shares, .. } = &self.day;
        // before and after its day a margin is no peak of the day
        let counts = ist::from_utc(now).date() == self.day.date;
        self.live.calculate(&MarketPrices { market, closing, shares }, closing, now, counts);
        let peaks = |client: &Arc<str>| (Arc::clone(client), self.live.peaks().all_of(client));
        Margins {
            day: Arc::clone(&self.bases.day),
            bases: Arc::clone(&self.bases),
            at: now,
            missing_sources: self.missing_sources.clone(),
            clients: self.live.clients().map(|(code, m)| (Arc::clone(code), Arc::clone(m))).collect(),
            accounts: self.live.accounts().map(|(code, m)| (Arc::clone(code), Arc::clone(m))).collect(),
            peaks: self.live.clients().map(|(code, _)| peaks(code)).collect(),
        }
    }

    fn take_in(&mut self, book: &Book) {
        if self.book == Some(book.number) {
            return;
        }
        let known: Vec<Arc<str>> = self.live.clients().map(|(code, _)| code).cloned().collect();
        for client in known.iter().filter(|code| book.client(code).is_none()) {
            self.live.remove(client);
            self.versions.remove(client);
        }
        for client in &book.clients {
            if self.versions.insert(Arc::clone(&client.client), client.version) != Some(client.version) {
                self.live.set(self.day.positions_of(client));
            }
        }
        self.live.miss_trades(!book.missing_sources.is_empty());
        self.missing_sources.clone_from(&book.missing_sources);
        self.book = Some(book.number);
    }

    /// The samples whose moment has come, with the margins to keep for them.
    pub fn due(&self, now: Timestamp) -> Vec<(Sample, Vec<SampleMargin>)> {
        let due = self.samples.iter().filter(|s| s.state(now) == SampleState::Due);
        let covers = |sample: &Sample, segment| self.day.hours.get(&segment).is_some_and(|h| sample.covers(h));
        due.map(|sample| (*sample, self.live.sample(|segment| covers(sample, segment)))).collect()
    }

    pub fn was_taken(&mut self, number: i16, at: Timestamp) {
        for sample in self.samples.iter_mut().filter(|s| s.number == number) {
            sample.taken_at = Some(at);
        }
    }

    pub fn peaks_mut(&mut self) -> &mut Peaks {
        self.live.peaks_mut()
    }

    /// How the margins are doing in words.
    pub fn check(&self, now: Timestamp) -> Check {
        let mut incomplete = Vec::new();
        let mut held = BTreeSet::new();
        for (code, margin) in self.live.clients() {
            if !margin.is_complete() || !margin.for_the_peak.missing.is_empty() {
                incomplete.push(&**code);
            }
            held.extend(margin.now.segments.iter().map(|s| s.segment));
        }
        let clients = self.live.clients().count();
        let clients = if clients == 1 { "1 client".to_string() } else { format!("{clients} clients") };
        let mut problems = Vec::new();
        if !self.missing_sources.is_empty() {
            let missing = self.missing_sources.join(", ");
            problems.push(format!("none is complete, because the trades of {missing} cannot be read"));
        } else if !incomplete.is_empty() {
            let some = incomplete.iter().take(5).copied().collect::<Vec<_>>().join(", ");
            problems.push(format!("not complete for {} of them, such as {some}", incomplete.len()));
        }
        let is_old = |s: &Segment| self.bases.newest.segments[s].file.as_ref().is_some_and(|f| f.is_old);
        let old: Vec<String> = held.iter().filter(|s| is_old(s)).map(Segment::to_string).collect();
        if !old.is_empty() {
            problems.push(format!("with the SPAN file of the trading day before for {}", old.join(", ")));
        }
        let missed = self.samples.iter().filter(|s| s.state(now) == SampleState::Missed).count();
        if missed > 0 {
            problems.push(format!("{missed} of {} moments of the day were missed", self.samples.len()));
        }
        let state = if problems.is_empty() { State::Ok } else { State::Warning };
        problems.insert(0, format!("{clients} on {}", in_words(self.day.date)));
        Check::new("Margins", state, problems.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use market_data::Quote;
    use positions::Holding;
    use reference::{BrokerAccount, Client, ClientStatus, Pan};
    use rust_decimal::dec;

    use super::*;
    use crate::domain::made_up;
    use crate::domain::made_up::{JAN, MONDAY};
    use crate::domain::peak::PeakOf;

    /// One future and one share on a made-up day. The future needs 135 rupees a unit, the share a fifth of its price.
    struct Desk {
        day: made_up::Day,
        future: i64,
        share: i64,
    }

    impl Desk {
        fn new() -> Self {
            let mut day = made_up::Day::new(MONDAY);
            let future = day.future(Segment::NseFo, "ALPHA", JAN);
            let share = day.share("ALPHA", Some(dec!(20)));
            Self { day, future, share }
        }

        /// The clients C1 and C2 trade under the broker account HOUSE.
        fn snapshot(&self, version: i64) -> Arc<Snapshot> {
            let client = |code: &str| Client {
                code: code.into(),
                name: code.into(),
                status: ClientStatus::Open,
                pan: None,
                broker_account: Some("HOUSE".into()),
                trade_ids: vec![],
            };
            let pan = Pan::new("ABCDE1234F").unwrap();
            let house = BrokerAccount { code: "HOUSE".into(), name: "House".into(), pan, has_cross_margin: true };
            let clients = vec![client("C1"), client("C2")];
            Arc::new(Snapshot { version, clients, broker_accounts: vec![house], ..self.day.snapshot() })
        }

        fn bases(&self, snapshot: i64) -> Arc<Bases> {
            Arc::new(Bases::made_up(self.snapshot(snapshot), self.day.basis()))
        }

        fn keeper(&self) -> Keeper {
            Keeper::new(self.bases(1), Peaks::default()).unwrap()
        }

        fn market(&self, share: Option<Decimal>) -> Market {
            let quote = Quote { last: share, traded_today: share.is_some(), ..Quote::default() };
            Market::made_up(self.snapshot(1), [(self.share, quote)])
        }
    }

    fn holding(contract: i64, carried: i64, bought: i64) -> Holding {
        Holding { contract, carried, bought, ..Holding::default() }
    }

    fn numbered(book: Book, number: u64, restated: u64) -> Book {
        let clients = book.clients.iter().map(|c| ClientBook { version: number, restated, ..(**c).clone() });
        Book { number, clients: clients.map(Arc::new).collect(), ..book }
    }

    fn noon() -> Timestamp {
        ist::at(MONDAY, 12, 0)
    }

    #[test]
    fn live_positions_and_prices_lead_to_the_margins_of_clients_and_accounts() {
        let desk = Desk::new();
        let mut keeper = desk.keeper();
        let book = [("C1", vec![holding(desk.future, 0, -100)]), ("C2", vec![holding(desk.share, 40, 60)])];
        let margins = keeper.calculate(&Book::from_holdings(1, book), &desk.market(Some(dec!(1000))), noon());
        let of = |client: &str| margins.clients[client].now.total();
        assert_eq!((of("C1"), of("C2")), (dec!(13500), dec!(20000)));
        // the future offsets the share, and a quarter of both margins is left
        assert_eq!(margins.accounts["HOUSE"].total(), dec!(8375));
        assert_eq!(margins.peaks["C2"].iter().map(|(of, p)| (*of, p.margin)).next().unwrap().1, dec!(20000));

        let margins = keeper.calculate(&Book::from_holdings(1, []), &desk.market(None), noon());
        assert_eq!(margins.clients.len(), 2, "the same book is not taken in twice");
        let margins = keeper.calculate(&numbered(Book::from_holdings(1, []), 2, 0), &desk.market(None), noon());
        assert!(margins.clients.is_empty() && margins.accounts.is_empty());
    }

    #[test]
    fn e4_a_share_without_any_price_makes_the_margin_incomplete() {
        let desk = Desk::new();
        let mut keeper = desk.keeper();
        let book = Book::from_holdings(1, [("C1", vec![holding(desk.share, 100, 0)])]);
        let margins = keeper.calculate(&book, &desk.market(None), noon());
        assert!(!margins.clients["C1"].is_complete());
        let check = keeper.check(noon());
        assert_eq!(check.state, State::Warning);
        assert_eq!(check.detail, "1 client on 04 Jan 2027; not complete for 1 of them, such as C1");
        keeper.calculate(&book, &desk.market(Some(dec!(900))), noon());
        assert_eq!(keeper.check(noon()).state, State::Ok);
    }

    #[test]
    fn r12_a_correction_that_comes_with_newer_data_starts_the_peak_again() {
        let desk = Desk::new();
        let mut keeper = desk.keeper();
        let market = desk.market(None);
        let book = |quantity| Book::from_holdings(1, [("C1", vec![holding(desk.future, quantity, 0)])]);
        let peak = |margins: &Margins| margins.peaks["C1"][0].1.margin;
        assert_eq!(peak(&keeper.calculate(&book(500), &market, noon())), dec!(67500));
        keeper.renew(desk.bases(2));
        let same = keeper.calculate(&numbered(book(100), 2, 0), &market, noon());
        assert_eq!((same.day.version, peak(&same)), (2, dec!(67500)), "a smaller position leaves the peak");
        keeper.renew(desk.bases(3));
        assert_eq!(peak(&keeper.calculate(&numbered(book(100), 3, 1), &market, noon())), dec!(13500));
    }

    #[test]
    fn r12_a_margin_of_another_day_is_no_peak() {
        let desk = Desk::new();
        let mut keeper = desk.keeper();
        let book = Book::from_holdings(1, [("C1", vec![holding(desk.future, 100, 0)])]);
        let evening_before = ist::at(MONDAY.yesterday().unwrap(), 20, 0);
        let margins = keeper.calculate(&book, &desk.market(None), evening_before);
        assert!(margins.peaks["C1"].is_empty() && margins.clients["C1"].now.total() > Decimal::ZERO);
        assert_eq!(keeper.calculate(&book, &desk.market(None), noon()).peaks["C1"].len(), 2);
    }

    #[test]
    fn r13_a_sample_is_due_once_and_a_late_one_is_missed() {
        let desk = Desk::new();
        let mut keeper = desk.keeper();
        let day = Arc::clone(keeper.needs_plan().unwrap());
        let samples = planned_samples(&day, &[], || 0);
        let (first, count) = (samples[0], samples.len());
        keeper.use_plan(&day, samples);
        assert!(keeper.needs_plan().is_none());
        keeper.calculate(
            &Book::from_holdings(1, [("C1", vec![holding(desk.future, 100, 0), holding(desk.share, 1, 0)])]),
            &desk.market(Some(dec!(1000))),
            first.at,
        );
        let due = keeper.due(first.at);
        assert_eq!(due.iter().map(|(s, _)| s.number).collect::<Vec<_>>(), [first.number]);
        assert_eq!(
            due[0].1.iter().map(|m| m.of).collect::<Vec<_>>(),
            [Segment::NseCash, Segment::NseFo].map(PeakOf::Segment)
        );
        keeper.was_taken(first.number, first.at);
        assert!(keeper.due(first.at).is_empty());
        let evening = ist::at(MONDAY, 23, 0);
        let missed = format!("{} of {count} moments of the day were missed", count - 1);
        assert!(keeper.check(evening).detail.ends_with(&missed), "{}", keeper.check(evening).detail);
    }

    #[test]
    fn r13_the_samples_are_planned_again_when_a_segment_can_have_joined_the_day() {
        let desk = Desk::new();
        let mut keeper = desk.keeper();
        let bases = Arc::clone(&keeper.bases);
        keeper.use_plan(&bases.day, vec![]);
        keeper.renew(Arc::new((*bases).clone()));
        assert!(keeper.needs_plan().is_none(), "only the files are other ones");
        keeper.renew(desk.bases(2));
        keeper.use_plan(&bases.day, vec![]);
        assert_eq!(keeper.needs_plan().unwrap().version, 2, "that plan was of the segments before");
    }

    #[test]
    fn e5_an_order_system_without_trades_is_named() {
        let desk = Desk::new();
        let mut keeper = desk.keeper();
        let book = Book::from_holdings(1, [("C1", vec![holding(desk.future, 100, 0)])]);
        let missing = Book { missing_sources: vec!["Dealers".into()], ..book.clone() };
        let margins = keeper.calculate(&missing, &desk.market(None), noon());
        assert!(!margins.clients["C1"].is_complete());
        assert!(margins.explain("C1").unwrap().contains("NOT COMPLETE. The trades of Dealers cannot be read.\n"));
        let detail = "1 client on 04 Jan 2027; none is complete, because the trades of Dealers cannot be read";
        assert_eq!(keeper.check(noon()).detail, detail);
        // the clients keep their versions when only the trades have come
        let margins = keeper.calculate(&Book { number: 2, ..book }, &desk.market(None), noon());
        assert!(margins.clients["C1"].is_complete() && keeper.check(noon()).state == State::Ok);
    }

    #[test]
    fn e1_the_status_says_which_margins_follow_from_an_old_file() {
        let desk = Desk::new();
        let mut basis = desk.day.basis();
        basis.segments.get_mut(&Segment::NseFo).unwrap().file.as_mut().unwrap().is_old = true;
        let bases = Bases::made_up(desk.snapshot(1), basis);
        let mut keeper = Keeper::new(Arc::new(bases), Peaks::default()).unwrap();
        let mut check = |held| {
            keeper.calculate(&numbered(held, 1, 0), &desk.market(Some(dec!(1000))), noon());
            keeper.book = None;
            keeper.versions.clear();
            keeper.check(noon())
        };
        assert_eq!(check(Book::from_holdings(1, [("C1", vec![holding(desk.share, 1, 0)])])).state, State::Ok);
        let old = check(Book::from_holdings(1, [("C1", vec![holding(desk.future, 1, 0)])]));
        let detail = "1 client on 04 Jan 2027; with the SPAN file of the trading day before for NSE F&O";
        assert_eq!((old.state, &*old.detail), (State::Warning, detail));
    }

    #[test]
    fn r14_the_margin_of_a_client_and_of_an_account_is_explained_with_its_files_and_peaks() {
        let desk = Desk::new();
        let mut keeper = desk.keeper();
        let book = [("C1", vec![holding(desk.future, 0, -100)]), ("C2", vec![holding(desk.share, 40, 60)])];
        let margins = keeper.calculate(&Book::from_holdings(1, book), &desk.market(Some(dec!(1000))), noon());
        let has = |code: &str, lines: &[&str]| {
            let text = margins.explain(code).unwrap();
            // the amounts stand in a column
            let words: Vec<String> = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
            for line in lines {
                assert!(words.iter().any(|l| l == line), "no line {line:?} in:\n{text}");
            }
        };
        has(
            "C1",
            &[
                "Client C1, 04 Jan 2027 at 12:00:00",
                "NSE F&O on 04 Jan 2027, with made up",
                "Total margin 13500.00",
                "Tomorrow 13500.00 without what expires today",
                "Highest today 13500.00 at 12:00:00",
                "NSE F&O 13500.00 at 12:00:00, with made up",
                "Each position alone",
                "13500.00 NSE F&O ALPHA 28 Jan 2027 future",
            ],
        );
        has(
            "HOUSE",
            &[
                "Broker account HOUSE, 04 Jan 2027 at 12:00:00",
                "Total with cross margin 8375.00",
                "Its clients one by one 33500.00",
            ],
        );
        assert_eq!(margins.explain("C3"), None);
    }
}
