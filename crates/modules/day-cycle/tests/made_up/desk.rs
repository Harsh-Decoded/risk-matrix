//! A desk with folders, a database and a clock of its own, on which the days run without a person.

use day_cycle::{Automatic, Folders, Job, RunResult, runs};
use jiff::SignedDuration;
use jiff::civil::{Date, date};
use kernel::{Check, Segment, State, ist};
use positions::client_days;
use rust_decimal::Decimal;
use sqlx::{PgConnection, PgPool};

use super::{Files, OPENING, nse};

pub const THURSDAY: Date = date(2026, 12, 24);
/// A holiday of shares and their derivatives. Currencies and MCX trade.
pub const FRIDAY: Date = date(2026, 12, 25);
pub const MONDAY: Date = date(2026, 12, 28);
/// The last day of the future.
pub const TUESDAY: Date = date(2026, 12, 29);
pub const WEDNESDAY: Date = date(2026, 12, 30);
pub const LAST: Date = date(2026, 12, 31);

pub const SHARE: &str = "C1,ACME,EQ,,,,10,1000,,\n";

pub struct Desk {
    db: PgPool,
    pub files: Files,
    pub automatic: Automatic,
}

impl Desk {
    pub fn new(db: PgPool) -> Self {
        let files = Files::new();
        files.holidays("25-Dec-2026");
        files.list("opening-file.txt", OPENING);
        files.clients();
        let automatic = Automatic::new(Self::folders(&files));
        Self { db, files, automatic }
    }

    pub fn folders(files: &Files) -> Folders {
        let of = |name: &str| files.0.join(name);
        Folders {
            days: files.0.clone(),
            downloads: of("downloads"),
            margin_files: of("kept"),
            opening: of("opening-file.txt"),
        }
    }

    pub async fn db(&self) -> sqlx::pool::PoolConnection<sqlx::Postgres> {
        self.db.acquire().await.unwrap()
    }

    /// What the program does in the first minute from this moment on.
    pub async fn at(&mut self, day: Date, hour: i8, minute: i8) -> Vec<Check> {
        let start = ist::at(day, hour, minute);
        let mut db = self.db().await;
        let mut last = Vec::new();
        for seconds in [0, 10, 65] {
            last = self.automatic.step(&mut db, start + SignedDuration::from_secs(seconds)).await.unwrap();
        }
        last
    }

    pub async fn step(&mut self, day: Date, hour: i8, minute: i8, second: i64) -> Vec<Check> {
        let now = ist::at(day, hour, minute) + SignedDuration::from_secs(second);
        self.automatic.step(&mut *self.db().await, now).await.unwrap()
    }

    /// The files of the exchanges for `day`, with the share at `share` and the future at `future` the day before.
    pub fn publish(&self, day: Date, of: Date, share: Decimal, future: Option<Decimal>) {
        self.files.whole_day(day, of);
        self.files.closing(day, ("NSE", "CM"), of, &[&format!("2885,INE002A01018,ACME,EQ,,,,{share},99,,{share},")]);
        if let Some(future) = future {
            self.prices_of_futures(day, of, future);
        }
    }

    pub fn contracts_of_january(&self, day: Date) {
        let columns = "FinInstrmId,UndrlygFinInstrmId,FinInstrmNm,TckrSymb,XpryDt,StrkPric,OptnTp,MinLot,BidIntrvl";
        // about as many as before, because a file with far fewer is refused
        let future: String = (11..15).map(|n| format!("{n},1,FUTIDX,NIFTY{n},1485441000,-1,XX,65,5\n")).collect();
        self.files.put(day, &nse("FO_contract", day), &format!("{columns}\n{future}"));
        let dollar = "1201,1,FUTCUR,USDINR,1485441000,-1,XX,1,25000,1000\n";
        self.files.put(day, &nse("CD_contract", day), &format!("{columns},Mltplr\n{dollar}"));
    }

    pub fn prices_of_futures(&self, day: Date, of: Date, price: Decimal) {
        let line = format!("10,,NIFTY,,2026-12-29,,,{price},1,{price},{price},65");
        self.files.closing(day, ("NSE", "FO"), of, &[&line]);
    }

    pub fn open(&self, day: Date, lines: &str) {
        self.files.put(day, &format!("open_{}.csv", day.strftime("%d%m%Y")), lines);
    }
}

pub fn check<'a>(checks: &'a [Check], name: &str) -> &'a Check {
    checks.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no {name} in {checks:?}"))
}

pub fn state(checks: &[Check], name: &str) -> State {
    check(checks, name).state
}

/// The made-up files hardly differ from day to day, which is a reason to look at them.
pub fn is_complete(checks: &[Check]) -> bool {
    checks.iter().any(|c| c.name == "Files of today" && c.detail.starts_with("complete since "))
}

/// What the client's day and month came to in a segment.
pub async fn gains(db: &mut PgConnection, day: Date, client: &str, segment: Segment) -> (Decimal, Decimal) {
    let all = client_days(db, (day, day), Some(&[client.into()])).await.unwrap();
    let mine = all.into_iter().find(|d| d.segment == segment).unwrap_or_else(|| panic!("{client} on {day}"));
    assert!(mine.result.is_complete, "{client} on {day}");
    (mine.result.gains.day, mine.result.gains.month)
}

/// The days that were loaded, each as often as it was, the first load first. Without those that failed.
pub async fn loads(db: &mut PgConnection) -> Vec<Date> {
    let runs = runs(db, 1000).await.unwrap();
    runs.into_iter()
        .rev()
        .filter(|r| r.job == Job::Load && r.result != RunResult::Failed)
        .filter_map(|r| r.day)
        .collect()
}
