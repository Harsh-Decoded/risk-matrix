//! The morning after a day on which contracts ended, from made-up files in a real PostgreSQL. `scripts/check.sh` starts one
//! and runs these too.

mod made_up;

use day_cycle::{
    Automatic, Folders, Job, LoadError, Report, RunResult, Wish, ask, close_days, load_day, load_day_at, open_from_own,
    runs,
};
use jiff::civil::{Date, date};
use kernel::Segment::{NseCash, NseFo};
use kernel::{Check, State, ist};
use made_up::{Files, OPENING, nse};
use positions::{
    Becomes, Closing, Comparison, Layout, OpenedBy, opened_by, opening_left_out, read_opening, settlements,
};
use rust_decimal::{Decimal, dec};
use sqlx::{PgConnection, PgPool};

const MONDAY: Date = date(2026, 12, 28);
const TUESDAY: Date = date(2026, 12, 29);
const WEDNESDAY: Date = date(2026, 12, 30);
const THURSDAY: Date = date(2026, 12, 31);

/// Tuesday is closed. On it a future and an option on ACME ended, whose share closed at 110.
async fn tuesday(db: &mut PgConnection) -> Files {
    let files = Files::new();
    files.holidays("25-Dec-2026");
    files.whole_day(TUESDAY, MONDAY);
    // expires at 14:30 UTC on Tuesday
    files.put(
        TUESDAY,
        &nse("FO_contract", TUESDAY),
        "FinInstrmId,UndrlygFinInstrmId,FinInstrmNm,TckrSymb,XpryDt,StrkPric,OptnTp,MinLot,BidIntrvl\n\
         10,1,FUTIDX,NIFTY,1483021800,-1,XX,65,5\n\
         20,2885,FUTSTK,ACME,1483021800,-1,XX,5,5\n\
         21,2885,OPTSTK,ACME,1483021800,10000,CE,5,5\n",
    );
    let before = ["20,,ACME,,2026-12-29,,,106,100,100,106,5", "21,,ACME,,2026-12-29,100.00,CE,8,8,100,8,5"];
    files.closing(TUESDAY, ("NSE", "FO"), MONDAY, &before);
    let lines = "C1,ACME,EQ,,,,10,1000,,\nC1,ACME,,29-12-2026,,,5,530,,\nC1,ACME,,29-12-2026,100,CE,,,5,40\n\
                 C2,GOLD,,31-12-2026,,,1,14900000,,\n";
    files.put(TUESDAY, "open_29122026.csv", lines);
    load(db, &files, TUESDAY).await;
    files.whole_day(WEDNESDAY, TUESDAY);
    files.closing(WEDNESDAY, ("NSE", "CM"), TUESDAY, &["2885,INE002A01018,ACME,EQ,,,,110,99,,110,"]);
    let ended = ["20,,ACME,,2026-12-29,,,110,100,110,110,5", "21,,ACME,,2026-12-29,100.00,CE,9,8,110,110,5"];
    files.closing(WEDNESDAY, ("NSE", "FO"), TUESDAY, &ended);
    load(db, &files, WEDNESDAY).await;
    close_days(db, WEDNESDAY).await.unwrap();
    files
}

async fn load(db: &mut PgConnection, files: &Files, day: Date) -> Report {
    let (layout, kept) = (Layout::read(OPENING).unwrap(), files.0.join("kept"));
    load_day(db, &files.places(&kept, Some(&layout)), day, false).await.unwrap()
}

async fn compared(db: &mut PgConnection) -> Comparison {
    let calendar = reference::calendar(db).await.unwrap();
    let before = positions::before(db, &calendar, WEDNESDAY).await.unwrap();
    positions::compare_opening(db, WEDNESDAY, &before).await.unwrap().unwrap()
}

/// The future of January on ACME and calls on it, with tokens from `first`. The strikes are in paise.
fn on_acme(files: &Files, day: Date, first: u32, lot: u32, strikes: [u32; 3]) {
    let mut text = "FinInstrmId,UndrlygFinInstrmId,FinInstrmNm,TckrSymb,XpryDt,StrkPric,OptnTp,MinLot,BidIntrvl\n\
                    10,1,FUTIDX,NIFTY,1485613800,-1,XX,65,5\n"
        .to_string();
    text += &format!("20,2885,FUTSTK,ACME,1485613800,-1,XX,{lot},5\n");
    for (token, strike) in (first..).zip(strikes) {
        text += &format!("{token},2885,OPTSTK,ACME,1485613800,{strike},CE,{lot},5\n");
    }
    files.put(day, &nse("FO_contract", day), &text);
}

/// Over the night after Tuesday one share of ACME becomes two. Nobody has loaded Wednesday yet.
async fn before_a_split(db: &mut PgConnection) -> Files {
    let files = Files::new();
    files.holidays("25-Dec-2026");
    files.company_actions("ACME,Face Value Split (Sub-Division) - From Rs 10/- To Rs 5/-,30-Dec-2026\n");
    files.whole_day(TUESDAY, MONDAY);
    on_acme(&files, TUESDAY, 21, 50, [9000, 10000, 11000]);
    let before = ["20,,ACME,,2027-01-28,,,106,100,100,106,5", "22,,ACME,,2027-01-28,100.00,CE,8,8,100,8,5"];
    files.closing(TUESDAY, ("NSE", "FO"), MONDAY, &before);
    let lines = "C1,ACME,EQ,,,,10,1000,,\nC1,ACME,,28-01-2027,,,50,5300,,\nC1,ACME,,28-01-2027,100,CE,,,50,400\n";
    files.put(TUESDAY, "open_29122026.csv", lines);
    load(db, &files, TUESDAY).await;
    files.whole_day(WEDNESDAY, TUESDAY);
    on_acme(&files, WEDNESDAY, 31, 100, [4500, 5000, 5500]);
    files.closing(WEDNESDAY, ("NSE", "CM"), TUESDAY, &["2885,INE002A01018,ACME,EQ,,,,110,99,,110,"]);
    let closed = ["20,,ACME,,2027-01-28,,,112,106,110,112,5", "22,,ACME,,2027-01-28,100.00,CE,9,8,110,9,5"];
    files.closing(WEDNESDAY, ("NSE", "FO"), TUESDAY, &closed);
    files
}

fn notes(report: &Report, what: &str) -> Vec<String> {
    report.files.iter().filter(|f| f.what == what).flat_map(|f| [&f.notes[..], &f.changes].concat()).collect()
}

/// By client, with the quantity and the cost.
async fn opening(db: &mut PgConnection) -> Vec<(String, i64, Decimal)> {
    let opening = read_opening(db, WEDNESDAY).await.unwrap().unwrap();
    opening.lines.into_iter().map(|l| (l.client, l.quantity, l.cost)).collect()
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r11_on_its_last_day_an_option_ends_at_what_it_is_worth_when_exercised(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let _files = tuesday(&mut db).await;
    let held = positions::closed_positions(&mut db, TUESDAY, None).await.unwrap();
    let option = held.into_iter().map(|(_, p)| p).find(|p| p.quantity == -5).unwrap();
    // the call at 100 was last traded at 9, and the exchange writes the price of the share as its settlement
    assert_eq!(option.price, Some(dec!(10)));
    assert_eq!(option.gains.unwrap().month, dec!(-10), "sold for 40, and worth 50 at the end");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r20_the_shares_of_contracts_that_ended_are_named(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let _files = tuesday(&mut db).await;
    let settled = settlements(&mut db, TUESDAY).await.unwrap();
    assert_eq!(settled.open, []);
    let mut deliveries: Vec<_> = settled
        .all
        .iter()
        .map(|s| match s.becomes {
            Becomes::Delivery { quantity, price, .. } => (s.quantity, quantity, price),
            ref other => panic!("{other:?}"),
        })
        .collect();
    deliveries.sort_unstable();
    assert_eq!(deliveries, [(-5, -5, dec!(100)), (5, 5, dec!(110))]);

    let open = "DELETE FROM positions.closing WHERE segment IN ('NSECM', 'NSEFO')";
    sqlx::query(open).execute(&mut *db).await.unwrap();
    let settled = settlements(&mut db, TUESDAY).await.unwrap();
    assert_eq!((settled.all, settled.open), (vec![], vec![NseFo]), "nobody knows yet what ended, and shares never end");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r16_r17_the_file_of_the_broker_is_compared_and_stays_as_it_is(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let files = tuesday(&mut db).await;
    // ten shares, five more at 110, and five given away at 100
    files.put(WEDNESDAY, "open_30122026.csv", "C1,ACME,EQ,,,,10,1050,,\nC2,GOLD,,31-12-2026,,,1,14900000,,\n");
    load(&mut db, &files, WEDNESDAY).await;
    assert_eq!(compared(&mut db).await, Comparison { differences: vec![], compared: 2 });

    files.put(WEDNESDAY, "open_30122026.csv", "C1,ACME,EQ,,,,12,1050,,\nC2,GOLD,,31-12-2026,,,1,14900000,,\n");
    load(&mut db, &files, WEDNESDAY).await;
    let found = compared(&mut db).await.differences;
    assert_eq!((found.len(), found[0].ours.quantity, found[0].broker.quantity), (1, 10, 12));
    assert_eq!(opening(&mut db).await[0], ("C1".into(), 12, dec!(1050)), "what the broker says opens the day");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r18_a_day_can_open_from_our_own_positions_until_the_file_comes(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let files = tuesday(&mut db).await;
    let too_early = open_from_own(&mut db, date(2026, 12, 31)).await;
    assert!(matches!(too_early, Err(LoadError::NotPossible(_))), "Wednesday is not closed: {too_early:?}");

    let done = open_from_own(&mut db, WEDNESDAY).await.unwrap();
    assert_eq!(done, "opened from our own positions, without the broker's file: 2 positions of 2 clients");
    let own = [("C1".to_string(), 10, dec!(1050)), ("C2".to_string(), 1, dec!(14900000))];
    assert_eq!(opening(&mut db).await, own);
    let booked = read_opening(&mut db, WEDNESDAY).await.unwrap().unwrap().booked;
    // the future gained 20, and the option brought in 40
    assert_eq!(booked.iter().map(|b| b.amount).collect::<Vec<_>>(), [dec!(40), dec!(20)]);
    assert_eq!(runs(&mut db, 1).await.unwrap()[0].job, Job::OpenFromOwn);
    let again = open_from_own(&mut db, WEDNESDAY).await.unwrap();
    assert!(again.contains("nothing has changed"), "{again}");
    // a load without the broker's file leaves it alone
    load(&mut db, &files, WEDNESDAY).await;
    assert_eq!(opened_by(&mut db, WEDNESDAY).await.unwrap(), Some(OpenedBy::Own));

    // the same positions, and still it is the broker's file that counts from now on
    files.put(WEDNESDAY, "open_30122026.csv", "C1,ACME,EQ,,,,10,1050,,\nC2,GOLD,,31-12-2026,,,1,14900000,,\n");
    load(&mut db, &files, WEDNESDAY).await;
    assert_eq!(opened_by(&mut db, WEDNESDAY).await.unwrap(), Some(OpenedBy::Broker));
    let too_late = open_from_own(&mut db, WEDNESDAY).await;
    assert!(matches!(too_late, Err(LoadError::NotPossible(_))), "{too_late:?}");
}

/// The line of the status page about the opening positions, and what a step does.
struct Page {
    automatic: Automatic,
    pool: PgPool,
}

impl Page {
    fn new(files: &Files, pool: &PgPool) -> Self {
        let settings = files.0.join("opening-file.txt");
        std::fs::write(&settings, OPENING).unwrap();
        let folders = Folders {
            days: files.0.clone(),
            downloads: files.0.join("downloads"),
            margin_files: files.0.join("kept"),
            opening: settings,
        };
        Self { automatic: Automatic::new(folders), pool: pool.clone() }
    }

    /// So many seconds after nine on Wednesday, for the opening of that day.
    async fn at(&mut self, seconds: i64) -> Option<Check> {
        self.all_at(seconds).await.into_iter().find(|c| c.name == "Opening positions")
    }

    async fn all_at(&mut self, seconds: i64) -> Vec<Check> {
        let now = ist::at(WEDNESDAY, 9, 0) + jiff::SignedDuration::from_secs(seconds);
        let mut checks = self.automatic.step(&mut self.pool.acquire().await.unwrap(), now).await.unwrap();
        checks.retain(|c| c.name.starts_with("Opening positions"));
        checks
    }
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r18_an_opening_from_our_own_positions_that_is_out_of_date_is_named(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let files = tuesday(&mut db).await;
    let mut page = Page::new(&files, &pool);
    page.at(0).await;
    ask(&mut db, WEDNESDAY, Wish::OpenFromOwn).await.unwrap();
    let text = "30 Dec 2026 was opened from our own closing positions, because the broker's file is missing";
    assert_eq!(page.at(20).await.unwrap().detail, text);

    let lines = "C1,ACME,EQ,,,,15,1500,,\nC1,ACME,,29-12-2026,,,5,530,,\nC1,ACME,,29-12-2026,100,CE,,,5,40\n\
                 C2,GOLD,,31-12-2026,,,1,14900000,,\n";
    files.put(TUESDAY, "open_29122026.csv", lines);
    page.at(40).await;
    let old = page.at(60).await.unwrap();
    let more =
        "; for one client something of the day before has changed since: open the day from our own positions again";
    assert_eq!(old.detail, format!("{text}{more}"));

    ask(&mut db, WEDNESDAY, Wish::OpenFromOwn).await.unwrap();
    assert_eq!(page.at(80).await.unwrap().detail, text);
    assert_eq!(opening(&mut db).await[0], ("C1".into(), 15, dec!(1550)));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r18_what_was_missing_on_the_day_before_is_still_missing(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let files = tuesday(&mut db).await;
    let lines = "C1,ACME,EQ,,,,10,1000,,\nC1,ACME,,29-12-2026,,,5,530,,\nC1,ACME,,29-12-2026,100,CE,,,5,40\n\
                 C2,GOLD,,31-12-2026,,,1,14900000,,\nC2,NEWCO,,28-01-2027,,,500,50000,,\n";
    files.put(TUESDAY, "open_29122026.csv", lines);
    load(&mut db, &files, TUESDAY).await;
    sqlx::query("INSERT INTO trades.source (name, segment, trading_day, problem) VALUES ('One', $2, $1::date, 'x')")
        .bind(TUESDAY.to_string())
        .bind(NseFo.code())
        .execute(&mut *db)
        .await
        .unwrap();
    close_days(&mut db, WEDNESDAY).await.unwrap();

    let done = open_from_own(&mut db, WEDNESDAY).await.unwrap();
    assert!(done.ends_with(", 3 left out, see left-out"), "{done}");
    let left_out = opening_left_out(&mut db, WEDNESDAY).await.unwrap();
    assert_eq!((left_out[0].client.as_str(), left_out[0].contract.contains("NEWCO")), ("C2", true), "{left_out:?}");
    let of_everybody: Vec<_> = left_out[1..].iter().map(|l| (l.client.as_str(), l.reason.as_str())).collect();
    let why = "the trades of One on 29 Dec 2026 could not be read";
    assert_eq!(of_everybody, [("C1", why), ("C2", why)]);
    assert_eq!(runs(&mut db, 1).await.unwrap()[0].result, RunResult::Look);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r18_our_own_positions_do_not_open_a_day_after_a_segment_that_was_never_loaded(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let files = before_a_split(&mut db).await;
    files.remove(WEDNESDAY, &nse("FO_contract", WEDNESDAY));
    let lines = "C1,ACME,EQ,,,,20,1000,,\nC1,ACME,,28-01-2027,,,50,5300,,\n";
    files.put(WEDNESDAY, "open_30122026.csv", lines);
    load(&mut db, &files, WEDNESDAY).await;
    files.whole_day(THURSDAY, WEDNESDAY);
    load(&mut db, &files, THURSDAY).await;
    let closings = close_days(&mut db, THURSDAY).await.unwrap();
    let of = |day, segment| closings.iter().find(|c| (c.day, c.segment) == (day, segment)).map(|c| c.closing);
    assert_eq!(of(WEDNESDAY, NseFo), Some(Closing::NeverLoaded));
    assert!(matches!(of(WEDNESDAY, NseCash), Some(Closing::Done { .. })));
    assert_eq!(of(MONDAY, NseFo), None, "nothing was loaded before it");

    let calendar = reference::calendar(&mut db).await.unwrap();
    let before = positions::before(&mut db, &calendar, THURSDAY).await.unwrap();
    assert!(before.open.contains(&(NseFo, WEDNESDAY)), "{before:?}");
    let refused = open_from_own(&mut db, THURSDAY).await.unwrap_err().to_string();
    assert!(refused.contains("NSE F&O of 30 Dec 2026") && refused.contains("not closed"), "{refused}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r17_r18_the_status_page_says_who_opened_the_day_and_what_differs(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let files = tuesday(&mut db).await;
    let mut page = Page::new(&files, &pool);
    assert_eq!(page.at(0).await, None, "nothing has opened Wednesday");

    ask(&mut db, WEDNESDAY, Wish::OpenFromOwn).await.unwrap();
    let own = page.at(5).await.unwrap();
    assert_eq!(own.state, State::Warning);
    assert!(own.detail.contains("from our own closing positions"), "{}", own.detail);

    files.put(WEDNESDAY, "open_30122026.csv", "C1,ACME,EQ,,,,12,1050,,\nC2,GOLD,,31-12-2026,,,1,14900000,,\n");
    page.at(10).await;
    let different = page.at(25).await.unwrap();
    assert_eq!(different.state, State::Warning);
    let text = "1 of 2 positions in the broker's file of 30 Dec 2026 are not the same as ours: see compare-opening";
    assert_eq!(different.detail, text);

    files.put(WEDNESDAY, "open_30122026.csv", "C1,ACME,EQ,,,,10,1050,,\nC2,GOLD,,31-12-2026,,,1,14900000,,\n");
    page.at(30).await;
    let same = page.at(45).await.unwrap();
    assert_eq!((same.state, same.detail.contains("are also ours")), (State::Ok, true), "{}", same.detail);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r18_the_warning_stays_all_day_also_when_the_next_day_is_loaded(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let files = tuesday(&mut db).await;
    let mut page = Page::new(&files, &pool);
    ask(&mut db, WEDNESDAY, Wish::OpenFromOwn).await.unwrap();
    assert_eq!(page.at(0).await.unwrap().state, State::Warning);

    files.whole_day(THURSDAY, WEDNESDAY);
    files.put(THURSDAY, "open_31122026.csv", "C1,ACME,EQ,,,,10,1050,,\nC2,GOLD,,31-12-2026,,,1,14900000,,\n");
    let evening = 10 * 3600;
    page.all_at(evening).await;
    let lines = page.all_at(evening + 15).await;
    let names: Vec<_> = lines.iter().map(|c| &c.name[..]).collect();
    assert_eq!(names, ["Opening positions", "Opening positions of 31 Dec 2026"]);
    assert!(lines[0].detail.starts_with("30 Dec 2026 was opened from our own closing positions"), "{lines:?}");
    assert!(lines[1].detail.contains("the broker's file of 31 Dec 2026"), "{lines:?}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r22_a_split_changes_quantities_and_prices_and_leaves_the_value(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let files = before_a_split(&mut db).await;
    let report = load(&mut db, &files, WEDNESDAY).await;
    let said = "ACME: a company action changed 4 contracts, 100 are what 50 were";
    assert_eq!(notes(&report, "NSE F&O contracts")[1], said, "{report}");
    let day = reference::read_snapshot(&mut db, WEDNESDAY).await.unwrap();
    let close = |segment, token| day.days[&segment].by_token(token).unwrap().closing.as_ref().unwrap().close.unwrap();
    assert_eq!((close(NseCash, 2885), close(NseFo, 20), close(NseFo, 32)), (dec!(55), dec!(56), dec!(4.5)));

    let changes = reference::changed_overnight(&mut db, (WEDNESDAY, WEDNESDAY)).await.unwrap();
    let stays_itself: Vec<_> = changes.iter().map(|(_, c)| c.contract == c.became).collect();
    assert_eq!(stays_itself, [true, false, false, false], "the future first, then the options");

    close_days(&mut db, WEDNESDAY).await.unwrap();
    open_from_own(&mut db, WEDNESDAY).await.unwrap();
    let own = [(20, dec!(1000)), (100, dec!(5300)), (-100, dec!(-400))];
    let mut found: Vec<_> = opening(&mut db).await.into_iter().map(|(_, quantity, cost)| (quantity, cost)).collect();
    found.sort_by_key(|(quantity, _)| own.iter().position(|(q, _)| q == quantity));
    assert_eq!(found, own);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e3_a_fault_while_contracts_are_compared_loses_no_change(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let files = before_a_split(&mut db).await;
    let fault = "CREATE FUNCTION fault() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'away'; END $$;
                 CREATE TRIGGER fault BEFORE INSERT ON reference.contract_change EXECUTE FUNCTION fault()";
    sqlx::raw_sql(fault).execute(&mut *db).await.unwrap();
    let (layout, kept) = (Layout::read(OPENING).unwrap(), files.0.join("kept"));
    let broken = load_day(&mut db, &files.places(&kept, Some(&layout)), WEDNESDAY, false).await;
    assert!(matches!(broken, Err(LoadError::Database(_))), "{broken:?}");

    sqlx::raw_sql("DROP TRIGGER fault ON reference.contract_change").execute(&mut *db).await.unwrap();
    load(&mut db, &files, WEDNESDAY).await;
    let changes = reference::changed_overnight(&mut db, (WEDNESDAY, WEDNESDAY)).await.unwrap();
    assert_eq!(changes.len(), 4, "the future and three options");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r23_a_file_with_the_old_strikes_opens_the_new_contracts(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let files = before_a_split(&mut db).await;
    let old = "C1,ACME,EQ,,,,20,1000,,\nC1,ACME,,28-01-2027,,,50,5600,,\nC1,ACME,,28-01-2027,100,CE,,,50,400\n";
    files.put(WEDNESDAY, "open_30122026.csv", old);
    let report = load(&mut db, &files, WEDNESDAY).await;
    close_days(&mut db, WEDNESDAY).await.unwrap();
    assert_eq!(compared(&mut db).await, Comparison { differences: vec![], compared: 3 }, "{report}");
    let in_old_terms = opening(&mut db).await;
    assert!(in_old_terms.contains(&("C1".into(), -100, dec!(-400))), "{in_old_terms:?}");

    let new = "C1,ACME,EQ,,,,20,1000,,\nC1,ACME,,28-01-2027,,,100,5600,,\nC1,ACME,,28-01-2027,50,CE,,,100,400\n";
    files.put(WEDNESDAY, "open_30122026.csv", new);
    load(&mut db, &files, WEDNESDAY).await;
    assert_eq!(opening(&mut db).await, in_old_terms, "a file that knows the split already says the same");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e2_an_action_that_nobody_has_or_understands_is_named(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let files = before_a_split(&mut db).await;
    let list = |line: &str| files.list("cf-ca-equities.csv", &format!("SYMBOL,PURPOSE,EX-DATE\n{line},30-Dec-2026\n"));
    list("OTHER,Dividend - Rs 2 Per Share");
    let report = load(&mut db, &files, WEDNESDAY).await;
    let said = notes(&report, "NSE F&O contracts");
    assert!(said[1].ends_with("The list of company actions does not have it, so shares stay as they were"), "{said:?}");
    assert!(!report.warnings.iter().any(|w| w.starts_with("no list")), "{report}");

    list("ACME,Demerger");
    let report = load(&mut db, &files, WEDNESDAY).await;
    let unclear = "ACME: \"Demerger\": this changes the share, and only a person can say how";
    assert!(report.warnings.iter().any(|w| w == unclear), "{report}");

    // the list comes later than the contracts
    list("ACME,Face Value Split From Rs 10 To Rs 5");
    let report = load(&mut db, &files, WEDNESDAY).await;
    let said = notes(&report, "NSE F&O contracts");
    assert_eq!(said, ["ACME: a company action changed 4 contracts, 100 are what 50 were"]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e2_a_list_that_comes_while_two_days_are_loaded_counts_for_both(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let files = before_a_split(&mut db).await;
    let list = |line: &str| files.list("cf-ca-equities.csv", &format!("SYMBOL,PURPOSE,EX-DATE\n{line},30-Dec-2026\n"));
    list("OTHER,Dividend - Rs 2 Per Share");
    load(&mut db, &files, WEDNESDAY).await;

    list("ACME,Face Value Split From Rs 10 To Rs 5");
    let (layout, kept) = (Layout::read(OPENING).unwrap(), files.0.join("kept"));
    let places = files.places(&kept, Some(&layout));
    for day in [TUESDAY, WEDNESDAY] {
        load_day_at(&mut db, &places, day, false, ist::at(TUESDAY, 19, 0)).await.unwrap();
    }
    let stands = day_cycle::standing(&mut db, WEDNESDAY).await.unwrap().unwrap().report;
    let said = notes(&stands, "NSE F&O contracts");
    assert_eq!(said.last().unwrap(), "ACME: a company action changed 4 contracts, 100 are what 50 were", "{stands}");
}
