//! Days that nobody runs, from made-up files to a real PostgreSQL, with a clock of its own. `scripts/check.sh` starts one
//! and runs these too.

mod made_up;

use day_cycle::{Automatic, Folders, Job, RunResult, Wish, ask, requests, runs, standing};
use jiff::SignedDuration;
use jiff::civil::{Date, date};
use kernel::Segment::{self, Mcx, NseCash, NseCurrency, NseFo};
use kernel::{Check, State, ist};
use made_up::{Files, OPENING, mcx, nse};
use positions::{client_days, closed_segments};
use rust_decimal::{Decimal, dec};
use sqlx::{PgConnection, PgPool};

const THURSDAY: Date = date(2026, 12, 24);
/// A holiday of shares and their derivatives. Currencies and MCX trade.
const FRIDAY: Date = date(2026, 12, 25);
const MONDAY: Date = date(2026, 12, 28);
/// The last day of the future.
const TUESDAY: Date = date(2026, 12, 29);
const WEDNESDAY: Date = date(2026, 12, 30);
const LAST: Date = date(2026, 12, 31);

struct Desk {
    db: PgPool,
    files: Files,
    automatic: Automatic,
}

impl Desk {
    fn new(db: PgPool) -> Self {
        let files = Files::new();
        files.holidays("25-Dec-2026");
        files.list("opening-file.txt", OPENING);
        files.clients();
        let automatic = Automatic::new(Self::folders(&files));
        Self { db, files, automatic }
    }

    fn folders(files: &Files) -> Folders {
        let of = |name: &str| files.0.join(name);
        Folders {
            days: files.0.clone(),
            downloads: of("downloads"),
            margin_files: of("kept"),
            opening: of("opening-file.txt"),
        }
    }

    async fn db(&self) -> sqlx::pool::PoolConnection<sqlx::Postgres> {
        self.db.acquire().await.unwrap()
    }

    /// What the program does in the first minute from this moment on.
    async fn at(&mut self, day: Date, hour: i8, minute: i8) -> Vec<Check> {
        let start = ist::at(day, hour, minute);
        let mut db = self.db().await;
        let mut last = Vec::new();
        for seconds in [0, 10, 65] {
            last = self.automatic.step(&mut db, start + SignedDuration::from_secs(seconds)).await.unwrap();
        }
        last
    }

    async fn step(&mut self, day: Date, hour: i8, minute: i8, second: i64) -> Vec<Check> {
        let now = ist::at(day, hour, minute) + SignedDuration::from_secs(second);
        self.automatic.step(&mut *self.db().await, now).await.unwrap()
    }

    /// The files of the exchanges for `day`, with the share at `share` and the future at `future` the day before.
    fn publish(&self, day: Date, of: Date, share: Decimal, future: Option<Decimal>) {
        self.files.whole_day(day, of);
        self.files.closing(day, ("NSE", "CM"), of, &[&format!("2885,INE002A01018,ACME,EQ,,,,{share},99,,{share},")]);
        if let Some(future) = future {
            self.prices_of_futures(day, of, future);
        }
    }

    fn contracts_of_january(&self, day: Date) {
        let columns = "FinInstrmId,UndrlygFinInstrmId,FinInstrmNm,TckrSymb,XpryDt,StrkPric,OptnTp,MinLot,BidIntrvl";
        // about as many as before, because a file with far fewer is refused
        let future: String = (11..15).map(|n| format!("{n},1,FUTIDX,NIFTY{n},1485441000,-1,XX,65,5\n")).collect();
        self.files.put(day, &nse("FO_contract", day), &format!("{columns}\n{future}"));
        let dollar = "1201,1,FUTCUR,USDINR,1485441000,-1,XX,1,25000,1000\n";
        self.files.put(day, &nse("CD_contract", day), &format!("{columns},Mltplr\n{dollar}"));
    }

    fn prices_of_futures(&self, day: Date, of: Date, price: Decimal) {
        let line = format!("10,,NIFTY,,2026-12-29,,,{price},1,{price},{price},65");
        self.files.closing(day, ("NSE", "FO"), of, &[&line]);
    }

    fn open(&self, day: Date, lines: &str) {
        self.files.put(day, &format!("open_{}.csv", day.strftime("%d%m%Y")), lines);
    }
}

fn check<'a>(checks: &'a [Check], name: &str) -> &'a Check {
    checks.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no {name} in {checks:?}"))
}

fn state(checks: &[Check], name: &str) -> State {
    check(checks, name).state
}

/// The made-up files hardly differ from day to day, which is a reason to look at them.
fn is_complete(checks: &[Check]) -> bool {
    checks.iter().any(|c| c.name == "Files of today" && c.detail.starts_with("complete since "))
}

/// What the client's day and month came to in a segment.
async fn gains(db: &mut PgConnection, day: Date, client: &str, segment: Segment) -> (Decimal, Decimal) {
    let all = client_days(db, (day, day), Some(&[client.into()])).await.unwrap();
    let mine = all.into_iter().find(|d| d.segment == segment).unwrap_or_else(|| panic!("{client} on {day}"));
    assert!(mine.result.is_complete, "{client} on {day}");
    (mine.result.gains.day, mine.result.gains.month)
}

/// The days that were loaded, each as often as it was, the first load first.
async fn loads(db: &mut PgConnection) -> Vec<Date> {
    let runs = runs(db, 1000).await.unwrap();
    runs.into_iter().rev().filter(|r| r.job == Job::Load).filter_map(|r| r.day).collect()
}

const SHARE: &str = "C1,ACME,EQ,,,,10,1000,,\n";

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a4_five_trading_days_with_a_holiday_an_expiry_and_a_late_file_run_without_a_person(pool: PgPool) {
    let mut desk = Desk::new(pool);
    let both = format!("{SHARE}C2,NIFTY,,29-12-2026,,,65,1625000,,\n");

    desk.publish(THURSDAY, date(2026, 12, 23), dec!(100), Some(dec!(25000)));
    desk.open(THURSDAY, &both);
    let checks = desk.at(THURSDAY, 7, 30).await;
    assert!(is_complete(&checks), "{checks:?}");

    // the evening before a holiday, and the holiday itself
    desk.publish(MONDAY, THURSDAY, dec!(101), Some(dec!(25010)));
    desk.files.remove(MONDAY, "BhavCopy_MCX_CO_0_0_0_20261224_F_0000.csv");
    desk.files.remove(MONDAY, "BhavCopy_NSE_CD_0_0_0_20261224_F_0000.csv");
    desk.at(THURSDAY, 19, 0).await;
    let mut db = desk.db().await;
    assert!(closed_segments(&mut db, THURSDAY).await.unwrap().contains(&NseFo), "before the night");
    let monday = standing(&mut db, MONDAY).await.unwrap().unwrap().report.to_string();
    assert!(monday.contains("MCX           not ready: 25 Dec 2026 comes first"), "{monday}");
    desk.files.put(FRIDAY, "MCXScrips.bcp", &mcx("7"));
    let currencies = std::fs::read_to_string(desk.files.0.join("2026-12-28").join(nse("CD_contract", MONDAY))).unwrap();
    desk.files.put(FRIDAY, &nse("CD_contract", FRIDAY), &currencies);
    let (gold, dollar) = ("7,,GOLD,,2026-12-31,0,,149000,148000,,149000,5", "1200,,USDINR,,2026-12-29,,,90,90,,90,5");
    desk.files.closing(FRIDAY, ("MCX", "CO"), THURSDAY, &[gold]);
    desk.files.closing(FRIDAY, ("NSE", "CD"), THURSDAY, &[dollar]);
    desk.open(FRIDAY, "C3,GOLD,,31-12-2026,,,1,1490000,,\n");
    desk.at(FRIDAY, 7, 30).await;
    assert_eq!(closed_segments(&mut db, THURSDAY).await.unwrap(), Segment::ALL);

    desk.files.closing(MONDAY, ("MCX", "CO"), FRIDAY, &[gold]);
    desk.files.closing(MONDAY, ("NSE", "CD"), FRIDAY, &[dollar]);
    desk.files.remove(MONDAY, "DailyIndexFile24122026.csv");
    let index = "Index Name,Index Date,Closing Value\nMCXBULLDEX,25122026,30000\n";
    desk.files.put(MONDAY, "DailyIndexFile25122026.csv", index);
    desk.open(MONDAY, &both);
    let checks = desk.at(MONDAY, 7, 30).await;
    assert!(is_complete(&checks), "{checks:?}");

    // the prices of the futures come only the next morning
    desk.publish(TUESDAY, MONDAY, dec!(103), None);
    desk.files.remove(TUESDAY, "BhavCopy_NSE_FO_0_0_0_20261228_F_0000.csv");
    desk.open(TUESDAY, &both);
    let checks = desk.at(TUESDAY, 8, 50).await;
    assert_eq!(state(&checks, "Files of today"), State::Warning, "{checks:?}");
    assert_eq!(state(&checks, "Days to close"), State::Warning, "{checks:?}");
    desk.prices_of_futures(TUESDAY, MONDAY, dec!(25030));
    let checks = desk.at(TUESDAY, 9, 40).await;
    assert!(is_complete(&checks), "{checks:?}");
    assert_eq!(state(&checks, "Days to close"), State::Ok, "{checks:?}");

    // after its last day the future is gone from the contracts and from the opening file
    let after = date(2027, 1, 1);
    let prices = [(WEDNESDAY, TUESDAY, dec!(102)), (LAST, WEDNESDAY, dec!(104)), (after, LAST, dec!(107))];
    for (day, of, share) in prices {
        desk.publish(day, of, share, (of == TUESDAY).then_some(dec!(25060)));
        desk.contracts_of_january(day);
        if of > TUESDAY {
            desk.files.closing(day, ("NSE", "FO"), of, &["11,,NIFTY11,,2027-01-26,,,25100,1,25100,25100,65"]);
            desk.files.closing(day, ("NSE", "CD"), of, &["1201,,USDINR,,2027-01-26,,,90,90,,90,5"]);
        }
        desk.at(of, 20, 0).await;
        desk.open(day, SHARE);
        desk.at(day, 7, 30).await;
    }

    for day in [THURSDAY, MONDAY, TUESDAY, WEDNESDAY, LAST] {
        assert_eq!(closed_segments(&mut db, day).await.unwrap(), Segment::ALL, "{day}");
    }
    assert_eq!(closed_segments(&mut db, FRIDAY).await.unwrap(), [NseCurrency, Mcx]);
    let (_, before) = gains(&mut db, THURSDAY, "C1", NseCash).await;
    let mut sum = Decimal::ZERO;
    for day in [MONDAY, TUESDAY, WEDNESDAY, LAST] {
        sum += gains(&mut db, day, "C1", NseCash).await.0;
    }
    let (_, month) = gains(&mut db, LAST, "C1", NseCash).await;
    assert_eq!((sum, month), (month - before, dec!(70)), "the days add up to the month");
    // 65 for each of 50 points since Monday, and 60 since the start
    assert_eq!(gains(&mut db, TUESDAY, "C2", NseFo).await, (dec!(65) * dec!(30), dec!(65) * dec!(60)));

    let all = runs(&mut db, 1000).await.unwrap();
    assert!(all.iter().all(|r| r.result != RunResult::Failed), "{all:#?}");
    let loads = all.iter().filter(|r| r.job == Job::Load).count();
    assert!((9..=20).contains(&loads), "{loads} loads for eleven moments with new files");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r3_a_run_that_finds_nothing_new_leaves_no_entry(pool: PgPool) {
    let mut desk = Desk::new(pool);
    desk.publish(TUESDAY, MONDAY, dec!(101), Some(dec!(25010)));
    desk.open(TUESDAY, SHARE);
    desk.at(TUESDAY, 7, 30).await;
    let mut db = desk.db().await;
    let before = runs(&mut db, 1000).await.unwrap();
    assert_eq!(before.len(), 1, "{before:#?}");
    assert_eq!((before[0].job, before[0].day), (Job::Load, Some(TUESDAY)));
    let version = reference::data_version(&mut db).await.unwrap();

    // the program was started again
    desk.automatic = Automatic::new(Desk::folders(&desk.files));
    desk.at(TUESDAY, 12, 0).await;
    let folder = desk.files.0.join(TUESDAY.to_string());
    std::fs::File::open(folder.join("funds.csv")).unwrap().set_modified(std::time::SystemTime::now()).unwrap();
    desk.at(TUESDAY, 12, 5).await;
    assert_eq!(runs(&mut db, 1000).await.unwrap(), before);
    assert_eq!(reference::data_version(&mut db).await.unwrap(), version, "core has nothing to read again");
    let stands = standing(&mut db, TUESDAY).await.unwrap().unwrap();
    assert!(!stands.report.to_string().contains("nothing to do"), "{}", stands.report);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_after_a_stop_the_days_that_were_missed_are_loaded_before_today_when_their_files_are_there(pool: PgPool) {
    let mut desk = Desk::new(pool);
    desk.publish(THURSDAY, date(2026, 12, 23), dec!(100), Some(dec!(25000)));
    desk.open(THURSDAY, SHARE);
    desk.at(THURSDAY, 7, 30).await;
    let mut db = desk.db().await;

    // the program stood still from Thursday noon to Tuesday, or the database came back as it was then, and there are files
    // of the days between
    desk.open(THURSDAY, "C1,ACME,EQ,,,,20,1960,,\n");
    desk.publish(MONDAY, THURSDAY, dec!(101), Some(dec!(25010)));
    desk.open(MONDAY, SHARE);
    desk.publish(TUESDAY, MONDAY, dec!(102), Some(dec!(25020)));
    desk.open(TUESDAY, SHARE);
    desk.automatic = Automatic::new(Desk::folders(&desk.files));
    let checks = desk.at(TUESDAY, 7, 30).await;
    assert!(is_complete(&checks), "{checks:?}");
    assert_eq!(loads(&mut db).await, [THURSDAY, THURSDAY, MONDAY, TUESDAY], "a day cannot be loaded after a later one");
    let opened = positions::read_opening(&mut db, THURSDAY).await.unwrap().unwrap();
    assert_eq!(opened.lines[0].quantity, 20);
    assert_eq!(gains(&mut db, MONDAY, "C1", NseCash).await, (dec!(10), dec!(20)), "Monday is closed too");
    let entries = runs(&mut db, 1000).await.unwrap().len();
    desk.at(TUESDAY, 7, 40).await;
    assert_eq!(runs(&mut db, 1000).await.unwrap().len(), entries);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_today_waits_for_nothing_when_a_missed_day_has_no_files_or_cannot_be_loaded(pool: PgPool) {
    let mut desk = Desk::new(pool);
    desk.publish(THURSDAY, date(2026, 12, 23), dec!(100), Some(dec!(25000)));
    desk.open(THURSDAY, SHARE);
    desk.at(THURSDAY, 7, 30).await;
    let mut db = desk.db().await;

    desk.publish(TUESDAY, MONDAY, dec!(102), Some(dec!(25020)));
    desk.open(TUESDAY, SHARE);
    // where nothing can be looked for
    std::fs::write(desk.files.0.join(FRIDAY.to_string()), "").unwrap();
    desk.automatic = Automatic::new(Desk::folders(&desk.files));
    let checks = desk.at(TUESDAY, 7, 30).await;
    assert!(is_complete(&checks), "{checks:?}");
    assert_eq!(state(&checks, "Files of the days"), State::Failed);
    assert_eq!(loads(&mut db).await, [THURSDAY, TUESDAY]);

    std::fs::remove_file(desk.files.0.join(FRIDAY.to_string())).unwrap();
    // too late: contracts are kept from day to day
    desk.publish(MONDAY, THURSDAY, dec!(101), Some(dec!(25010)));
    let checks = desk.at(TUESDAY, 8, 0).await;
    assert!(is_complete(&checks), "{checks:?}");
    assert!(standing(&mut db, MONDAY).await.unwrap().is_none());
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_after_a_start_today_waits_while_somebody_copies_files_of_the_days_before(pool: PgPool) {
    let mut desk = Desk::new(pool);
    desk.publish(MONDAY, THURSDAY, dec!(101), Some(dec!(25010)));
    desk.at(MONDAY, 7, 30).await;
    let mut db = desk.db().await;
    desk.publish(TUESDAY, MONDAY, dec!(102), Some(dec!(25020)));
    desk.publish(WEDNESDAY, TUESDAY, dec!(103), Some(dec!(25030)));
    desk.automatic = Automatic::new(Desk::folders(&desk.files));
    for second in [0, 8, 16] {
        desk.open(TUESDAY, &format!("C{second},ACME,EQ,,,,10,1000,,\n"));
        desk.step(WEDNESDAY, 7, 0, second).await;
    }
    assert_eq!(loads(&mut db).await, [MONDAY]);
    desk.step(WEDNESDAY, 7, 0, 26).await;
    assert_eq!(loads(&mut db).await, [MONDAY, TUESDAY, WEDNESDAY]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r12_a_corrected_file_of_a_day_that_has_ended_is_loaded_and_the_day_closed_again(pool: PgPool) {
    let mut desk = Desk::new(pool);
    desk.publish(MONDAY, THURSDAY, dec!(101), Some(dec!(25010)));
    desk.open(MONDAY, SHARE);
    desk.at(MONDAY, 7, 30).await;
    desk.publish(TUESDAY, MONDAY, dec!(103), Some(dec!(25020)));
    desk.at(MONDAY, 19, 0).await;
    let mut db = desk.db().await;
    assert_eq!(gains(&mut db, MONDAY, "C1", NseCash).await, (dec!(20), dec!(30)));
    let entries = runs(&mut db, 1000).await.unwrap().len();
    desk.at(TUESDAY, 0, 5).await;
    assert_eq!(runs(&mut db, 1000).await.unwrap().len(), entries, "the day has only become the one before");

    desk.open(MONDAY, "C1,ACME,EQ,,,,20,2000,,\n");
    desk.at(TUESDAY, 9, 0).await;
    assert_eq!(gains(&mut db, MONDAY, "C1", NseCash).await, (dec!(40), dec!(60)));

    // the closing prices of Monday stand in Tuesday's folder
    let corrected = "2885,INE002A01018,ACME,EQ,,,,104,99,,104,";
    desk.files.closing(TUESDAY, ("NSE", "CM"), MONDAY, &[corrected]);
    desk.at(LAST, 8, 0).await;
    assert_eq!(gains(&mut db, MONDAY, "C1", NseCash).await, (dec!(60), dec!(80)), "on the third day after it");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e1_a_load_that_fails_is_named_and_tried_again(pool: PgPool) {
    let mut desk = Desk::new(pool);
    desk.publish(TUESDAY, MONDAY, dec!(101), Some(dec!(25010)));
    desk.open(TUESDAY, SHARE);
    // a file where the folder for margin files belongs
    desk.files.list("kept", "x");
    let checks = desk.at(TUESDAY, 7, 30).await;
    assert_eq!(state(&checks, "Load of a day"), State::Failed, "{checks:?}");
    desk.at(TUESDAY, 7, 40).await;
    let mut db = desk.db().await;
    let failed = runs(&mut db, 10).await.unwrap();
    assert_eq!(failed.len(), 1, "the same fault has one entry: {failed:#?}");
    assert_eq!((failed[0].job, failed[0].result), (Job::Load, RunResult::Failed));
    std::fs::remove_file(desk.files.0.join("kept")).unwrap();
    let checks = desk.at(TUESDAY, 7, 50).await;
    assert_eq!(state(&checks, "Files of today"), State::Ok, "{checks:?}");
    assert!(checks.iter().all(|c| c.name != "Load of a day"), "{checks:?}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e1_e3_after_a_load_that_loses_the_database_the_next_one_tells_the_programs(pool: PgPool) {
    let mut desk = Desk::new(pool.clone());
    desk.publish(TUESDAY, MONDAY, dec!(101), Some(dec!(25010)));
    desk.open(TUESDAY, SHARE);
    desk.at(TUESDAY, 7, 30).await;
    let mut db = desk.db().await;
    let before = (reference::data_version(&mut db).await.unwrap(), runs(&mut db, 100).await.unwrap().len());

    // the connection breaks when all files are stored, and nobody has been told
    let fault = "CREATE FUNCTION fault() RETURNS trigger LANGUAGE plpgsql AS
                 $$ BEGIN PERFORM pg_terminate_backend(pg_backend_pid()); RETURN NEW; END $$;
                 CREATE TRIGGER fault BEFORE UPDATE ON reference.data_version FOR EACH ROW
                 WHEN (NEW.version <> OLD.version) EXECUTE FUNCTION fault()";
    sqlx::raw_sql(fault).execute(&mut *db).await.unwrap();
    desk.files.closing(TUESDAY, ("NSE", "CM"), MONDAY, &["2885,INE002A01018,ACME,EQ,,,,103,99,,103,"]);
    let mut own = pool.acquire().await.unwrap().detach();
    let at = |second| ist::at(TUESDAY, 9, 0) + SignedDuration::from_secs(second);
    desk.automatic.step(&mut own, at(0)).await.unwrap();
    assert!(desk.automatic.step(&mut own, at(10)).await.is_err());
    sqlx::raw_sql("DROP TRIGGER fault ON reference.data_version").execute(&mut *db).await.unwrap();
    assert_eq!(reference::data_version(&mut db).await.unwrap(), before.0);

    let checks = desk.at(TUESDAY, 9, 5).await;
    assert!(is_complete(&checks), "{checks:?}");
    let day = reference::read_snapshot(&mut db, TUESDAY).await.unwrap();
    let close = day.days[&NseCash].by_token(2885).unwrap().closing.as_ref().unwrap().close;
    assert_eq!(close, Some(dec!(103)));
    assert!(day.version > before.0, "the programs still have the price from before");
    let entries = runs(&mut db, 100).await.unwrap();
    assert_eq!(entries.len(), before.1 + 1, "{entries:#?}");
    let text = "a load before this one broke off, and what it has stored counts from now on; no file is new, and the day is ready";
    assert_eq!(entries[0].summary, text);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e2_somebody_else_who_goes_on_changing_the_days_is_named(pool: PgPool) {
    let mut desk = Desk::new(pool.clone());
    desk.publish(TUESDAY, MONDAY, dec!(101), Some(dec!(25010)));
    desk.open(TUESDAY, SHARE);
    let mut other = pool.acquire().await.unwrap();
    sqlx::query("SELECT pg_advisory_lock(1)").execute(&mut *other).await.unwrap();
    for (minute, second) in [(0, 0), (0, 10), (1, 15)] {
        let checks = desk.step(TUESDAY, 9, minute, second).await;
        assert!(checks.iter().all(|c| c.name != "Changes of the days"), "a load takes a moment: {checks:?}");
        assert_eq!(state(&checks, "Days to close"), State::Waiting, "nobody has looked: {checks:?}");
    }
    let checks = desk.step(TUESDAY, 9, 2, 20).await;
    let text = "somebody else has been changing them since 09:00 on 29 Dec, so nothing is loaded or closed";
    let busy = check(&checks, "Changes of the days");
    assert_eq!((busy.state, &busy.detail[..]), (State::Failed, text));

    sqlx::query("SELECT pg_advisory_unlock(1)").execute(&mut *other).await.unwrap();
    let checks = desk.at(TUESDAY, 9, 4).await;
    assert!(checks.iter().all(|c| c.name != "Changes of the days"), "{checks:?}");
    assert!(is_complete(&checks), "{checks:?}");
    assert_eq!(state(&checks, "Days to close"), State::Ok, "{checks:?}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r2_a_client_who_is_entered_on_a_page_gets_the_funds_of_the_file(pool: PgPool) {
    let mut desk = Desk::new(pool);
    desk.publish(TUESDAY, MONDAY, dec!(101), Some(dec!(25010)));
    desk.files.put(TUESDAY, "funds.csv", "code,ledger,ad_hoc\nC1,1000,0\nC9,70,0\n");
    desk.at(TUESDAY, 7, 30).await;
    let mut db = desk.db().await;
    let nine = "code,name,status,pan,broker_account,trade_ids\nC9,Nine,open,ABCDE1239F,,T9\n";
    let nine = reference::files::clients::clients(nine.as_bytes()).unwrap().good;
    reference::store_clients(&mut db, None, Some(&nine)).await.unwrap();
    desk.at(TUESDAY, 8, 0).await;
    let funds = reference::read_funds(&mut db, TUESDAY).await.unwrap();
    assert_eq!(funds.by_client.get("C9").map(|f| f.total()), Some(dec!(70)));
    let stands = standing(&mut db, TUESDAY).await.unwrap().unwrap().report.to_string();
    assert!(!stands.contains("C9"), "{stands}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r7_a_listed_session_on_a_weekend_is_a_trading_day(pool: PgPool) {
    let sunday = date(2026, 12, 27);
    let mut desk = Desk::new(pool);
    let text = "segment,date,open,close,occasion\nNSECM,27-12-2026,18:00,19:00,Diwali\n";
    desk.files.list("special-sessions.csv", text);
    let contracts = "FinInstrmId,TckrSymb,SctySrs,FinInstrmNm,ISIN,NewBrdLotQty,BidIntrvl,DelFlg\n\
                     2885,ACME,EQ,ACME LTD,INE002A01018,1,10,N\n";
    desk.files.put(sunday, &nse("CM_security", sunday), contracts);
    let checks = desk.at(sunday, 7, 30).await;
    assert_eq!(state(&checks, "Files of today"), State::Waiting, "the list has just made it a trading day: {checks:?}");
    desk.at(sunday, 7, 35).await;
    let day = reference::read_snapshot(&mut *desk.db().await, sunday).await.unwrap();
    assert_eq!(day.days[&NseCash].date, sunday);
    let hours = day.calendar.hours(NseCash, sunday).unwrap();
    assert_eq!(hours.open, ist::at(sunday, 18, 0));
    assert_eq!(day.calendar.previous_trading_day(NseCash, MONDAY), sunday);
    assert_eq!(day.calendar.previous_trading_day(NseFo, MONDAY), THURSDAY);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_person_can_ask_for_a_load_with_doubtful_files_and_gets_an_answer(pool: PgPool) {
    let mut desk = Desk::new(pool);
    desk.publish(TUESDAY, MONDAY, dec!(101), Some(dec!(25010)));
    desk.files.nse_fo(TUESDAY, 30, 65);
    desk.at(TUESDAY, 7, 30).await;
    desk.files.nse_fo(TUESDAY, 3, 65);
    let checks = desk.at(TUESDAY, 7, 40).await;
    let files = checks.iter().find(|c| c.name == "Files of today").unwrap();
    assert!(files.detail.contains("NSE F&O contracts refused: "), "{files:?}");

    let mut db = desk.db().await;
    let id = ask(&mut db, TUESDAY, Wish::LoadDoubtful).await.unwrap();
    assert_eq!(ask(&mut db, TUESDAY, Wish::LoadDoubtful).await.unwrap(), id, "asking twice changes nothing");
    assert_eq!(requests(&mut db, 5).await.unwrap()[0].ended, None);
    let checks = desk.at(TUESDAY, 7, 50).await;
    let done = requests(&mut db, 5).await.unwrap().remove(0);
    let answer = done.answer.as_deref().unwrap();
    assert!(answer.starts_with("loaded: NSE F&O contracts") && !answer.contains("refused"), "{answer}");
    assert!(done.ended >= done.started && done.started >= Some(done.asked));
    let files = checks.iter().find(|c| c.name == "Files of today").unwrap();
    assert!(!files.detail.contains("refused"), "{files:?}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r2_a_load_that_a_person_asks_for_waits_until_the_files_are_written(pool: PgPool) {
    let mut desk = Desk::new(pool);
    desk.publish(TUESDAY, MONDAY, dec!(101), Some(dec!(25010)));
    desk.at(TUESDAY, 7, 30).await;
    let mut db = desk.db().await;
    let started = async |db: &mut PgConnection| requests(db, 1).await.unwrap()[0].started;
    desk.files.put(TUESDAY, "funds.csv", "code,ledger,ad_hoc\nC1,10");
    ask(&mut db, TUESDAY, Wish::Load).await.unwrap();
    desk.step(TUESDAY, 8, 0, 0).await;
    desk.files.put(TUESDAY, "funds.csv", "code,ledger,ad_hoc\nC1,1000,0\nC2,500,0\n");
    desk.step(TUESDAY, 8, 0, 9).await;
    desk.step(TUESDAY, 8, 0, 18).await;
    assert_eq!(started(&mut db).await, None, "the file was still being written nine seconds ago");
    desk.step(TUESDAY, 8, 0, 19).await;
    assert!(started(&mut db).await.is_some());
    let done = requests(&mut db, 1).await.unwrap().remove(0);
    assert_eq!(done.answer.as_deref(), Some("loaded: Funds"));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r3_a_load_that_a_person_asks_for_and_that_fails_is_among_the_runs(pool: PgPool) {
    let mut desk = Desk::new(pool.clone());
    // not beside the lists, where a change is a reason to load
    let kept = desk.files.0.join("inner/kept");
    desk.automatic = Automatic::new(Folders { margin_files: kept.clone(), ..Desk::folders(&desk.files) });
    desk.publish(TUESDAY, MONDAY, dec!(101), Some(dec!(25010)));
    desk.open(TUESDAY, SHARE);
    desk.at(TUESDAY, 7, 30).await;
    // the clients of the first load are a reason to look once more
    desk.at(TUESDAY, 7, 40).await;
    let mut db = desk.db().await;
    std::fs::rename(&kept, kept.with_file_name("away")).unwrap();
    std::fs::write(&kept, "x").unwrap();
    ask(&mut db, TUESDAY, Wish::Load).await.unwrap();
    let checks = desk.at(TUESDAY, 8, 0).await;
    let failed = runs(&mut db, 1).await.unwrap().remove(0);
    assert_eq!((failed.job, failed.day, failed.result), (Job::Load, Some(TUESDAY), RunResult::Failed));
    let answer = requests(&mut db, 1).await.unwrap().remove(0).answer.unwrap();
    assert_eq!(answer, format!("it was not possible: {}", failed.summary));
    assert!(checks.iter().all(|c| c.name != "Load of a day"), "the person has read the answer: {checks:?}");

    // and so is one of the command
    let places = desk.files.places(&kept, None);
    day_cycle::load_day(&mut db, &places, TUESDAY, false).await.unwrap_err();
    let entries = runs(&mut db, 10).await.unwrap();
    assert_eq!(entries.iter().filter(|r| r.result == RunResult::Failed).count(), 2, "{entries:#?}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r28_old_rows_and_files_go_at_night_and_what_is_in_use_stays(pool: PgPool) {
    let mut desk = Desk::new(pool);
    desk.files.list("other-names.csv", "segment,name,symbol\nNSEFO,NIF,NIFTY\n");
    desk.publish(MONDAY, THURSDAY, dec!(101), Some(dec!(25010)));
    desk.files.span(MONDAY, MONDAY, "nsccl.20261228.i02.spn", "NIFTY");
    desk.open(MONDAY, &format!("{SHARE}C1,NOBODY,EQ,,,,10,1000,,\n"));
    desk.at(MONDAY, 7, 30).await;
    let mut db = desk.db().await;
    async fn count(db: &mut PgConnection, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
    }
    const FILES: &str = "SELECT count(*) FROM margin.day_file";
    const LINES: &str = "SELECT count(*) FROM positions.opening_left_out";
    const INDICES: &str = "SELECT count(*) FROM reference.index_close";
    let kept = |desk: &Desk| std::fs::read_dir(desk.files.0.join("kept/2026-12-28")).map_or(0, |f| f.count());
    assert_eq!((count(&mut db, FILES).await, count(&mut db, LINES).await), (12, 1));
    let before = (count(&mut db, INDICES).await, kept(&desk));
    assert!(before.0 > 0 && before.1 > 4, "{before:?}");

    let night = |day: Date| (day, 2, 0);
    let (day, hour, minute) = night(date(2027, 3, 28));
    desk.at(day, hour, minute).await;
    assert_eq!(count(&mut db, LINES).await, 1, "ninety days are not over");
    let (day, hour, minute) = night(date(2027, 3, 29));
    desk.at(day, hour, minute).await;
    assert_eq!((count(&mut db, LINES).await, count(&mut db, INDICES).await), (0, 0));
    assert_eq!((count(&mut db, FILES).await, kept(&desk)), (4, 4), "the last SPAN file of each segment");
    let last: String = sqlx::query_scalar("SELECT file_name FROM margin.day_file WHERE kind = 'span NSEFO'")
        .fetch_one(&mut *db)
        .await
        .unwrap();
    assert_eq!(last, "nsccl.20261228.i02.spn");
    let cleaned = runs(&mut db, 1).await.unwrap().remove(0);
    assert_eq!(cleaned.job, Job::CleanUp);
    assert!(cleaned.summary.starts_with("deleted: "), "{}", cleaned.summary);

    // the desk may have changed a list on a page since, so its old file must not come back
    let version = count(&mut db, "SELECT count(*) FROM day_cycle.input_file WHERE input = 'other names'").await;
    desk.at(date(2027, 3, 29), 7, 30).await;
    let now = count(&mut db, "SELECT count(*) FROM day_cycle.input_file WHERE input = 'other names'").await;
    assert_eq!((version, now), (1, 1));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r28_r29_downloads_go_after_ninety_days_except_what_no_exchange_gives_twice(pool: PgPool) {
    let mut desk = Desk::new(pool);
    let downloads = desk.files.0.join("downloads");
    let names = |folder: &str| {
        let Ok(files) = std::fs::read_dir(downloads.join(folder)) else { return vec![] };
        let mut names: Vec<_> = files.map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    let put = |folder: &str, name: &str| {
        std::fs::create_dir_all(downloads.join(folder)).unwrap();
        std::fs::write(downloads.join(folder).join(name), "x").unwrap();
    };
    put("2026-12-24", "ind_close_all_23122026.csv");
    for name in ["BSE_EQ_SCRIP_28122026.csv", "MCXScrips.bcp", "NSE_FO_contract_24122026.csv", "fo_secban_28122026.csv"]
    {
        put("2026-12-28", name);
    }
    put("2026-12-29", "fo_secban_29122026.csv");
    put("certificates", "0.der");
    put("", "holidays-downloaded.json");

    desk.at(date(2027, 3, 29), 2, 0).await;
    assert_eq!(names("2026-12-28"), ["BSE_EQ_SCRIP_28122026.csv", "MCXScrips.bcp"]);
    assert_eq!(names("2026-12-29"), ["fo_secban_29122026.csv"], "ninety days are not over");
    assert_eq!(names(""), ["2026-12-28", "2026-12-29", "certificates", "holidays-downloaded.json"]);
    assert_eq!(names("certificates"), ["0.der"]);
    let all = runs(&mut *desk.db().await, 5).await.unwrap();
    let cleaned = all.iter().find(|r| r.job == Job::CleanUp).unwrap();
    assert!(cleaned.summary.contains("3 downloads"), "{}", cleaned.summary);
}
