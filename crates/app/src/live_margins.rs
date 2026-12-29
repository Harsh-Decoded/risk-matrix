//! Keeps the margins of all clients up to date, and saves the day's peaks and samples.

use std::hash::{BuildHasher, Hasher, RandomState};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use jiff::Timestamp;
use jiff::civil::Date;
use kernel::{Check, State, ist};
use margin::{
    Bases, Keeper, Margins, Peaks, Sample, SampleMargin, SavedPeaks, day_record, planned_samples, trading_day,
};
use market_data::{CurrentMarket, Market};
use platform::board::Board;
use platform::db::{self, PgPool};
use platform::stop::Stop;
use positions::Book;
use reference::Snapshot;
use tokio::sync::watch;
use tokio::task::{JoinHandle, spawn_blocking};
use tokio::time::{Instant, sleep_until};

use crate::margins::CurrentBases;
use crate::settings::Installation;

const PART: &str = "Margins";
/// The clearing corporations look at the margins once a second at most.
const EVERY: Duration = Duration::from_millis(500);
const SAVE_EVERY: Duration = Duration::from_secs(2);
const VALID_FOR: Duration = Duration::from_secs(60);
/// New files of the day take a few seconds to read. Until then the last margins stay.
const MAY_WAIT: Duration = Duration::from_secs(60);
const AGAIN_AFTER_A_FAILURE: Duration = Duration::from_secs(10);

pub type CurrentBook = watch::Receiver<Option<Arc<Book>>>;
/// `None` until there are positions, prices and margin files of one day.
pub type CurrentMargins = watch::Receiver<Option<Arc<Margins>>>;

/// The files, prices and positions of one day.
pub type Together = (Arc<Bases>, Arc<Market>, Arc<Book>);

/// What the margins follow from. Each part is replaced as a whole when something in it is new.
#[derive(Clone)]
pub struct Sources {
    pub bases: CurrentBases,
    pub market: CurrentMarket,
    pub book: CurrentBook,
}

impl Sources {
    /// The newest of each, when all three are of the same day and the same data. After a load, and at midnight, one comes
    /// sooner than the others.
    pub fn together(&mut self) -> Option<Together> {
        let bases = self.bases.borrow().clone()?;
        let market = self.market.borrow().clone()?;
        let book = self.book.borrow_and_update().clone()?;
        let is_one_day = Arc::ptr_eq(&bases.day, market.day()) && book.snapshot == market.day().version;
        is_one_day.then_some((bases, market, book))
    }

    /// Ends when somebody's positions are other ones than those that were taken last.
    async fn new_positions(&mut self) {
        if self.book.changed().await.is_err() {
            // nobody will send any more
            std::future::pending::<()>().await;
        }
    }
}

/// Starts to put the margins into `newest`. The task ends after the stop signal, when all peaks are saved.
pub fn start(
    site: &Installation,
    board: Arc<Board>,
    sources: Sources,
    newest: watch::Sender<Option<Arc<Margins>>>,
    stop: Stop,
) -> Result<JoinHandle<()>> {
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    Ok(tokio::spawn(Work::new(db::pool(&login, 1), sources).run(board, newest, stop)))
}

struct Work {
    pool: PgPool,
    sources: Sources,
    keeper: Option<Keeper>,
    /// One at a time, beside the calculations, because the database can be slow or away.
    saving: Option<JoinHandle<Saved>>,
    saved_at: Instant,
    /// Why the last one failed.
    not_saved: Option<String>,
    calculated_at: Instant,
}

impl Work {
    fn new(pool: PgPool, sources: Sources) -> Self {
        let now = Instant::now();
        Self { pool, sources, keeper: None, saving: None, saved_at: now, not_saved: None, calculated_at: now }
    }

    async fn run(mut self, board: Arc<Board>, newest: watch::Sender<Option<Arc<Margins>>>, stop: Stop) {
        while !stop.requested() {
            let started = Instant::now();
            let mut has_failed = false;
            let mut checks = Vec::new();
            match self.calculate().await {
                Ok(Some(margins)) => {
                    let now = margins.at;
                    newest.send_replace(Some(Arc::new(margins)));
                    self.calculated_at = started;
                    self.save(now, true).await;
                    checks.extend(self.keeper.as_ref().map(|k| k.check(now)));
                }
                Ok(None) => {
                    self.save(Timestamp::now(), false).await;
                    let is_late = self.calculated_at.elapsed() > MAY_WAIT;
                    let state = if is_late { State::Warning } else { State::Waiting };
                    checks.push(Check::new(PART, state, "they wait for positions, prices and margin files of one day"));
                }
                Err(e) => {
                    tracing::error!(event = "margins.failed", "the margins cannot be calculated: {e:#}");
                    let last = newest.borrow().as_ref().map(|m| ist::from_utc(m.at).strftime("%H:%M:%S").to_string());
                    let last = last.map_or_else(String::new, |at| format!(", those of {at} stay"));
                    checks.push(Check::new(PART, State::Warning, format!("cannot be calculated now: {e}{last}")));
                    has_failed = true;
                }
            }
            checks.extend(self.not_saved.as_ref().map(|why| Check::new("Saved margins", State::Warning, why.as_str())));
            board.post(PART, VALID_FOR, checks);
            let wait = if has_failed { AGAIN_AFTER_A_FAILURE } else { EVERY };
            tokio::select! {
                () = sleep_until(started + wait) => {}
                () = self.sources.new_positions(), if !has_failed => {}
                () = stop.clone().wait() => {}
            }
        }
        let keeper = self.keeper.take();
        self.close(keeper).await;
    }

    async fn calculate(&mut self) -> Result<Option<Margins>> {
        let Some((bases, market, book)) = self.sources.together() else { return Ok(None) };
        let mut keeper = match self.keeper.take() {
            Some(keeper) if keeper.follows(&bases) => keeper,
            Some(mut keeper) if trading_day(&bases.day) == Some(keeper.trading_day()) => {
                keeper.renew(bases);
                keeper
            }
            before => {
                self.close(before).await;
                match open(&self.pool, bases).await? {
                    Some(keeper) => keeper,
                    None => return Ok(None),
                }
            }
        };
        // a fault in it ends only this one calculation, and the next one starts from what is saved
        let work = move || {
            let margins = keeper.calculate(&book, &market, Timestamp::now());
            (keeper, margins)
        };
        let (keeper, margins) = spawn_blocking(work).await.context("a calculation stopped in the middle")?;
        self.keeper = Some(keeper);
        Ok(Some(margins))
    }

    /// Takes in what became of the last saving and starts the next one when it is time. Samples are taken only from
    /// margins that are `fresh`.
    async fn save(&mut self, now: Timestamp, fresh: bool) {
        let Some(keeper) = &mut self.keeper else { return };
        if self.saving.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(saving) = self.saving.take()
        {
            self.not_saved = match saving.await {
                Ok(saved) => saved.tell(keeper),
                Err(e) => Some(format!("saving stopped in the middle: {e}")),
            };
        }
        let samples = if fresh { keeper.due(now) } else { Vec::new() };
        let to_plan = keeper.needs_plan().cloned();
        let wait = match &self.not_saved {
            Some(_) => AGAIN_AFTER_A_FAILURE,
            None if samples.is_empty() && to_plan.is_none() => SAVE_EVERY,
            None => Duration::ZERO,
        };
        if self.saving.is_some() || self.saved_at.elapsed() < wait {
            return;
        }
        self.saved_at = Instant::now();
        let peaks = keeper.peaks_mut().take_unsaved();
        if !(peaks.is_empty() && samples.is_empty() && to_plan.is_none()) {
            let saving = ToSave { day: keeper.trading_day(), peaks, samples, to_plan, at: now };
            self.saving = Some(tokio::spawn(saving.save(self.pool.clone())));
        }
    }

    /// Saves what is left of a day, before another one takes its place or the program ends.
    async fn close(&mut self, keeper: Option<Keeper>) {
        let Some(mut keeper) = keeper else { return };
        if let Some(saving) = self.saving.take()
            && let Ok(saved) = saving.await
        {
            saved.tell(&mut keeper);
        }
        let peaks = keeper.peaks_mut().take_unsaved();
        if !peaks.is_empty() {
            let (day, at) = (keeper.trading_day(), Timestamp::now());
            ToSave { day, peaks, samples: vec![], to_plan: None, at }.save(self.pool.clone()).await;
        }
    }
}

/// Starts a day, or goes on with it after a restart.
async fn open(pool: &PgPool, bases: Arc<Bases>) -> Result<Option<Keeper>> {
    let Some(day) = trading_day(&bases.day) else { return Ok(None) };
    let mut db = pool.acquire().await.context("reading the peaks of the day")?;
    let peaks = Peaks::resume(day_record::peaks(&mut db, day).await.context("reading the peaks of the day")?);
    tracing::info!(event = "margins.day_opened", %day, "margins are kept for the day");
    Ok(Keeper::new(bases, peaks))
}

/// The samples of the segments that are loaded, beyond those that are planned already. Nobody can take samples of a day
/// that is over.
fn more_samples(of: &Snapshot, day: Date, known: &[Sample]) -> Vec<Sample> {
    if day < ist::now().date() {
        return Vec::new();
    }
    planned_samples(of, known, || RandomState::new().build_hasher().finish())
}

struct ToSave {
    day: Date,
    peaks: Vec<SavedPeaks>,
    samples: Vec<(Sample, Vec<SampleMargin>)>,
    /// The day whose samples have to be planned.
    to_plan: Option<Arc<Snapshot>>,
    at: Timestamp,
}

struct Saved {
    at: Timestamp,
    peaks_left: Vec<Arc<str>>,
    samples: Vec<i16>,
    planned: Option<(Arc<Snapshot>, Vec<Sample>)>,
    problem: Option<String>,
}

impl ToSave {
    async fn save(self, pool: PgPool) -> Saved {
        let mut out = Saved { at: self.at, peaks_left: vec![], samples: vec![], planned: None, problem: None };
        let clients = || self.peaks.iter().map(|(client, _)| Arc::clone(client)).collect();
        match pool.acquire().await {
            Ok(mut db) => {
                if let Err(e) = day_record::save_peaks(&mut db, self.day, &self.peaks).await {
                    (out.peaks_left, out.problem) = (clients(), Some(e.to_string()));
                }
                for (sample, margins) in &self.samples {
                    match day_record::save_sample(&mut db, self.day, sample.number, self.at, margins).await {
                        Ok(()) => out.samples.push(sample.number),
                        Err(e) => out.problem = Some(e.to_string()),
                    }
                }
                if let Some(of) = self.to_plan {
                    match day_record::samples(&mut db, self.day, |known| more_samples(&of, self.day, known)).await {
                        Ok(samples) => out.planned = Some((of, samples)),
                        Err(e) => out.problem = Some(e.to_string()),
                    }
                }
            }
            Err(e) => (out.peaks_left, out.problem) = (clients(), Some(e.to_string())),
        }
        if let Some(problem) = &out.problem {
            tracing::warn!(event = "margins.not_saved", "peaks or samples cannot be saved: {problem}");
        }
        out
    }
}

impl Saved {
    /// Tells the keeper what is saved and what has to be tried again. Returns what went wrong, in words.
    fn tell(self, keeper: &mut Keeper) -> Option<String> {
        self.samples.iter().for_each(|number| keeper.was_taken(*number, self.at));
        if let Some((day, samples)) = self.planned {
            keeper.use_plan(&day, samples);
        }
        keeper.peaks_mut().not_saved(self.peaks_left);
        self.problem.map(|_| "peaks and samples cannot be saved now, it is tried again".into())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use kernel::Segment;
    use margin::{Basis, CashRates, PeakOf, Rates, rate_files};
    use platform::stop;
    use positions::Holding;
    use reference::{ClosingPrices, Contract, DayState, Identity, SegmentDay, Terms, Underlying, UnderlyingKind};
    use rpc::margins::MarginSource;
    use rust_decimal::{Decimal, dec};
    use tokio::time::sleep;

    use super::*;
    use crate::show_margins::Answers;

    /// A day with one share that closed at 1000 rupees.
    fn day(version: i64, date: Date) -> Arc<Snapshot> {
        let share = Contract {
            id: 1,
            identity: Identity::Cash { symbol: "ALPHA".into(), series: Some("EQ".into()) },
            terms: Terms {
                token: 1,
                name: None,
                lot_size: 1,
                multiplier: Decimal::ONE,
                tick_size: None,
                units: Decimal::ONE,
                asset_code: None,
            },
            underlying_id: 1,
            closing: Some(ClosingPrices { close: Some(dec!(1000)), ..ClosingPrices::default() }),
        };
        let alpha = Underlying { kind: UnderlyingKind::Share, symbol: "ALPHA".into(), isin: None };
        Arc::new(Snapshot {
            version,
            days: HashMap::from([(Segment::NseCash, SegmentDay::new(date, DayState::Ready, vec![share]))]),
            underlyings: HashMap::from([(1, alpha)]),
            ..Snapshot::default()
        })
    }

    /// The share needs a fifth of its price.
    fn files(day: &Arc<Snapshot>) -> Arc<Bases> {
        let cash = "10,04012027,0.00,0000001\n20,ALPHA,EQ,INE000A01010,16.50,0.00,16.50,3.50,0.00,20.00\n";
        let cash = CashRates::new(rate_files::cash(cash.as_bytes()).unwrap().1.good);
        let mut bases = Bases::default();
        bases.newest = Arc::new(Basis::new(day, HashMap::new(), &Rates { cash, ..Rates::default() }));
        (bases.first, bases.day) = (Arc::clone(&bases.newest), Arc::clone(day));
        Arc::new(bases)
    }

    /// The other parts of core.
    struct Core {
        bases: watch::Sender<Option<Arc<Bases>>>,
        market: watch::Sender<Option<Arc<Market>>>,
        book: watch::Sender<Option<Arc<Book>>>,
    }

    impl Core {
        fn new() -> Self {
            Self { bases: watch::Sender::new(None), market: watch::Sender::new(None), book: watch::Sender::new(None) }
        }

        fn sources(&self) -> Sources {
            Sources { bases: self.bases.subscribe(), market: self.market.subscribe(), book: self.book.subscribe() }
        }

        /// The client C1 brings shares into the day.
        fn load(&self, day: &Arc<Snapshot>, shares: i64) {
            let held = Holding { contract: 1, carried: shares, ..Holding::default() };
            self.bases.send_replace(Some(files(day)));
            self.market.send_replace(Some(Arc::new(Market::new(Arc::clone(day)))));
            self.book.send_replace(Some(Arc::new(Book::from_holdings(day.version, [("C1", vec![held])]))));
        }
    }

    #[test]
    fn files_and_prices_of_two_days_are_not_used_together_although_nothing_was_loaded_between_them() {
        let (core, today) = (Core::new(), ist::now().date());
        core.load(&day(7, today), 1);
        assert!(core.sources().together().is_some());
        // at midnight the version stays the same
        core.market.send_replace(Some(Arc::new(Market::new(day(7, today.tomorrow().unwrap())))));
        assert!(core.sources().together().is_none());
    }

    #[test]
    fn e4_core_tells_the_margin_of_a_lot_or_why_there_is_none() {
        let core = Core::new();
        let (_, margins) = watch::channel(None);
        let answers = Answers { margins, sources: core.sources() };
        assert!(answers.lot_margins(&[1]).unwrap_err().starts_with("there are no margins yet"));
        assert!(answers.deliveries().is_err() && answers.explain("C1").is_err());
        core.load(&day(7, ist::now().date()), 1);
        let lots = answers.lot_margins(&[1, 2]).unwrap();
        assert_eq!(lots.len(), 1, "the day has no contract 2");
        let bought = lots[0].bought.as_ref().unwrap();
        assert_eq!((&*bought.missing, &*bought.total, &*bought.cash), ("", "200", "200"));
        assert!(answers.deliveries().unwrap().is_empty());
        let mut without_rates = Bases::default();
        without_rates.day = day(7, ist::now().date());
        core.market.send_replace(Some(Arc::new(Market::new(Arc::clone(&without_rates.day)))));
        core.bases.send_replace(Some(Arc::new(without_rates)));
        let bought = answers.lot_margins(&[1]).unwrap()[0].bought.clone().unwrap();
        assert!(!bought.missing.is_empty() && bought.total.is_empty(), "{bought:?}");
    }

    #[sqlx::test(migrations = "../../migrations")]
    #[ignore = "needs a database"]
    async fn e6_peaks_are_saved_when_the_program_is_stopped_and_go_on_after_it(pool: PgPool) {
        let today = day(7, ist::now().date());
        let run = async |shares| {
            let core = Core::new();
            core.load(&today, shares);
            let (newest, mut margins) = watch::channel(None);
            let (stopper, stop) = stop::channel();
            let task = tokio::spawn(Work::new(pool.clone(), core.sources()).run(Arc::default(), newest, stop));
            margins.changed().await.unwrap();
            let seen: Arc<Margins> = margins.borrow().clone().unwrap();
            stopper.stop();
            task.await.unwrap();
            let peak = seen.peaks["C1"].iter().find(|(of, _)| *of == PeakOf::Everything).unwrap().1.margin;
            (seen.clients["C1"].now.total(), peak)
        };
        assert_eq!(run(100).await, (dec!(20000), dec!(20000)));
        assert_eq!(run(10).await, (dec!(2000), dec!(20000)), "the peak is known from before");
        let mut db = pool.acquire().await.unwrap();
        let planned = day_record::samples(&mut db, ist::now().date(), |_| vec![]).await.unwrap();
        assert_eq!(planned.is_empty(), today.calendar.hours(Segment::NseCash, ist::now().date()).is_none());
    }

    #[sqlx::test(migrations = "../../migrations")]
    #[ignore = "needs a database"]
    async fn e7_when_a_calculation_fails_the_last_margins_stay_and_the_status_says_so(pool: PgPool) {
        let (core, today) = (Core::new(), ist::now().date());
        core.load(&day(7, today), 100);
        let (newest, mut margins) = watch::channel(None);
        let (_stopper, stop) = stop::channel();
        let board = Arc::new(Board::default());
        tokio::spawn(Work::new(pool.clone(), core.sources()).run(Arc::clone(&board), newest, stop));
        margins.changed().await.unwrap();
        // another day needs its peaks from the database
        pool.close().await;
        core.load(&day(8, today.tomorrow().unwrap()), 1);
        let check = loop {
            let checks = board.read();
            if let Some(check) = checks.into_iter().find(|c| c.name == PART && c.state == State::Warning) {
                break check;
            }
            sleep(Duration::from_millis(20)).await;
        };
        assert!(check.detail.starts_with("cannot be calculated now: reading the peaks of the day, those of "));
        assert_eq!(margins.borrow().as_ref().unwrap().day.version, 7);
    }
}
