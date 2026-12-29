//! The morning after a day on which contracts ended, from made-up files in a real PostgreSQL. `scripts/check.sh` starts one
//! and runs these too.

mod made_up;

use day_cycle::{Automatic, Folders, Job, LoadError, Report, Wish, ask, close_days, load_day, open_from_own, runs};
use jiff::civil::{Date, date};
use kernel::Segment::{NseCash, NseFo};
use kernel::{Check, State, ist};
use made_up::{Files, OPENING, nse};
use positions::{Becomes, Comparison, Layout, OpenedBy, opened_by, read_opening, settlements};
use rust_decimal::{Decimal, dec};
use sqlx::{PgConnection, PgPool};

const MONDAY: Date = date(2026, 12, 28);
const TUESDAY: Date = date(2026, 12, 29);
const WEDNESDAY: Date = date(2026, 12, 30);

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
    report.files.iter().filter(|f| f.what == what).flat_map(|f| f.notes.clone()).collect()
}

/// By client, with the quantity and the cost.
async fn opening(db: &mut PgConnection) -> Vec<(String, i64, Decimal)> {
    let opening = read_opening(db, WEDNESDAY).await.unwrap().unwrap();
    opening.lines.into_iter().map(|l| (l.client, l.quantity, l.cost)).collect()
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r20_the_shares_of_contracts_that_ended_are_named(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let _files = tuesday(&mut db).await;
    let all = settlements(&mut db, TUESDAY).await.unwrap();
    let mut deliveries: Vec<_> = all
        .iter()
        .map(|s| match s.becomes {
            Becomes::Delivery { quantity, price, .. } => (s.quantity, quantity, price),
            ref other => panic!("{other:?}"),
        })
        .collect();
    deliveries.sort_unstable();
    assert_eq!(deliveries, [(-5, -5, dec!(100)), (5, 5, dec!(110))]);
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

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r17_r18_the_status_page_says_who_opened_the_day_and_what_differs(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let files = tuesday(&mut db).await;
    let settings = files.0.join("opening-file.txt");
    std::fs::write(&settings, OPENING).unwrap();
    let mut automatic = Automatic::new(Folders {
        days: files.0.clone(),
        downloads: files.0.join("downloads"),
        margin_files: files.0.join("kept"),
        opening: settings,
    });
    let nine = ist::at(WEDNESDAY, 9, 0);
    let line = |checks: Vec<Check>| checks.into_iter().find(|c| c.name == "Opening positions");
    let mut step = async |seconds: i64| {
        line(automatic.step(&mut db, nine + jiff::SignedDuration::from_secs(seconds)).await.unwrap())
    };
    assert_eq!(step(0).await, None, "nothing has opened Wednesday");

    ask(&mut pool.acquire().await.unwrap(), WEDNESDAY, Wish::OpenFromOwn).await.unwrap();
    let own = step(5).await.unwrap();
    assert_eq!(own.state, State::Warning);
    assert!(own.detail.contains("from our own closing positions"), "{}", own.detail);

    files.put(WEDNESDAY, "open_30122026.csv", "C1,ACME,EQ,,,,12,1050,,\nC2,GOLD,,31-12-2026,,,1,14900000,,\n");
    step(10).await;
    let different = step(25).await.unwrap();
    assert_eq!(different.state, State::Warning);
    let text = "1 of 2 positions in the broker's file of 30 Dec 2026 are not the same as ours: see compare-opening";
    assert_eq!(different.detail, text);

    files.put(WEDNESDAY, "open_30122026.csv", "C1,ACME,EQ,,,,10,1050,,\nC2,GOLD,,31-12-2026,,,1,14900000,,\n");
    step(30).await;
    let same = step(45).await.unwrap();
    assert_eq!((same.state, same.detail.contains("are also ours")), (State::Ok, true), "{}", same.detail);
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
    let said = notes(&report, "Company actions");
    assert!(said.iter().any(|n| n.ends_with("100 are what 50 were")), "{said:?}");
}
