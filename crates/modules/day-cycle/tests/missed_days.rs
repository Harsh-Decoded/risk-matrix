//! Days that were missed while nothing ran, or that a restored database does not have, from made-up files to a real
//! PostgreSQL. `scripts/check.sh` starts one and runs these too.

mod made_up;

use day_cycle::{Automatic, Job, RunResult, Wish, ask, requests, runs, standing};
use jiff::SignedDuration;
use jiff::civil::{Date, date};
use kernel::Segment::{self, NseCash, NseFo};
use kernel::{Check, State, ist};
use made_up::desk::*;
use made_up::nse;
use positions::closed_segments;
use rust_decimal::dec;
use sqlx::{PgConnection, PgPool};

async fn thursday(pool: PgPool) -> Desk {
    let mut desk = Desk::new(pool);
    desk.publish(THURSDAY, date(2026, 12, 23), dec!(100), Some(dec!(25000)));
    desk.open(THURSDAY, SHARE);
    desk.at(THURSDAY, 7, 30).await;
    desk
}

/// Everything that belongs into the folder of a day.
fn bring(desk: &Desk, day: Date) {
    let before = if day == MONDAY { THURSDAY } else { day.yesterday().unwrap() };
    desk.publish(day, before, dec!(101), Some(dec!(25010)));
    desk.open(day, SHARE);
}

fn restart(desk: &mut Desk) {
    desk.automatic = Automatic::new(Desk::folders(&desk.files));
}

/// Thursday is loaded, then nothing runs for a while, or the database comes back as it was then. The files of `days` are
/// there when it all starts again.
async fn after_a_stop(pool: PgPool, days: &[Date]) -> Desk {
    let mut desk = thursday(pool).await;
    days.iter().for_each(|day| bring(&desk, *day));
    restart(&mut desk);
    desk
}

/// Somebody copies into the folder of a day for 15 seconds, while everything else is at rest.
async fn while_copying(desk: &mut Desk, into: Date, now: Date) -> Vec<Check> {
    let mut checks = Vec::new();
    for second in [0, 5, 10, 15] {
        desk.files.put(into, "copied.tmp", &" ".repeat(second as usize + 1));
        checks = desk.step(now, 7, 30, second).await;
    }
    desk.files.remove(into, "copied.tmp");
    checks
}

async fn segments_of(db: &mut PgConnection, day: Date) -> usize {
    reference::days_with_contracts(db, (day, day)).await.unwrap().len()
}

/// Every load of Monday that wants to store the contracts of one of these segments breaks off, until `repair`.
async fn break_monday(db: &mut PgConnection, segments: &str) {
    let fault = format!(
        "CREATE FUNCTION fault() RETURNS trigger LANGUAGE plpgsql AS
         $$ BEGIN RAISE EXCEPTION 'canceled because of a lock'; END $$;
         CREATE TRIGGER fault BEFORE INSERT OR UPDATE ON reference.trading_day FOR EACH ROW
         WHEN (NEW.date = '2026-12-28' AND NEW.segment {segments}) EXECUTE FUNCTION fault()"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(fault)).execute(db).await.unwrap();
}

async fn repair(db: &mut PgConnection) {
    sqlx::raw_sql("DROP TRIGGER fault ON reference.trading_day").execute(db).await.unwrap();
}

/// The file with NSE's futures and options is cut off. Gives the right one.
fn damage(desk: &Desk, day: Date) -> String {
    let path = desk.files.0.join(day.to_string()).join(nse("FO_contract", day));
    let right = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, &right[..right.len() / 4]).unwrap();
    right
}

/// NSE's file with the contracts of its shares.
const SHARES: &str = "FinInstrmId,TckrSymb,SctySrs,FinInstrmNm,ISIN,NewBrdLotQty,BidIntrvl,DelFlg\n\
                      2885,ACME,EQ,ACME LTD,INE002A01018,1,10,N\n";

/// A file that is listed and cannot be found, which ends the load of its day.
fn break_folder(desk: &Desk, day: Date) {
    std::os::unix::fs::symlink("/nowhere", desk.files.0.join(day.to_string()).join("x.csv")).unwrap();
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_the_days_that_were_missed_are_loaded_before_today_when_their_files_are_there(pool: PgPool) {
    let mut desk = after_a_stop(pool, &[MONDAY, TUESDAY]).await;
    let mut db = desk.db().await;
    desk.open(THURSDAY, "C1,ACME,EQ,,,,20,1960,,\n");
    let checks = desk.at(TUESDAY, 7, 30).await;
    assert!(is_complete(&checks), "{checks:?}");
    assert_eq!(loads(&mut db).await, [THURSDAY, THURSDAY, MONDAY, TUESDAY], "a day cannot be loaded after a later one");
    let opened = positions::read_opening(&mut db, THURSDAY).await.unwrap().unwrap();
    assert_eq!(opened.lines[0].quantity, 20);
    assert_eq!(gains(&mut db, MONDAY, "C1", NseCash).await, (dec!(0), dec!(10)), "Monday is closed too");
    let entries = runs(&mut db, 1000).await.unwrap().len();
    desk.at(TUESDAY, 7, 40).await;
    assert_eq!(runs(&mut db, 1000).await.unwrap().len(), entries);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_today_waits_for_no_missed_day_without_files(pool: PgPool) {
    let mut desk = after_a_stop(pool, &[TUESDAY]).await;
    let mut db = desk.db().await;
    let checks = desk.at(TUESDAY, 7, 30).await;
    assert!(is_complete(&checks), "{checks:?}");
    assert!(closed_segments(&mut db, THURSDAY).await.unwrap().is_empty(), "its prices are in the folder of Monday");
    // too late for its contracts, which are kept from day to day, and not for the prices of the day before
    bring(&desk, MONDAY);
    let checks = desk.at(TUESDAY, 8, 0).await;
    assert!(is_complete(&checks), "{checks:?}");
    assert_eq!(segments_of(&mut db, MONDAY).await, 0);
    let monday = standing(&mut db, MONDAY).await.unwrap().unwrap().report.to_string();
    assert!(monday.contains("29 Dec 2026 is loaded already"), "{monday}");
    assert!(closed_segments(&mut db, THURSDAY).await.unwrap().contains(&NseFo));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_a_damaged_contract_file_of_a_missed_day_can_be_replaced_before_today_is_loaded(pool: PgPool) {
    let mut desk = after_a_stop(pool, &[MONDAY, TUESDAY]).await;
    let mut db = desk.db().await;
    let right = damage(&desk, MONDAY);
    desk.step(TUESDAY, 7, 30, 0).await;
    let checks = desk.step(TUESDAY, 7, 30, 10).await;
    assert_eq!((segments_of(&mut db, MONDAY).await, segments_of(&mut db, TUESDAY).await), (5, 0));
    let fault = &check(&checks, "Load of a day").detail;
    assert!(fault.starts_with("28 Dec 2026: NSE F&O contracts refused: "), "{fault}");
    assert!(check(&checks, "Missed day").detail.starts_with("28 Dec 2026 was missed"), "{checks:?}");
    desk.files.put(MONDAY, &nse("FO_contract", MONDAY), &right);
    desk.step(TUESDAY, 7, 30, 20).await;
    let checks = desk.step(TUESDAY, 7, 30, 30).await;
    assert!(is_complete(&checks), "{checks:?}");
    assert_eq!((segments_of(&mut db, MONDAY).await, segments_of(&mut db, TUESDAY).await), (6, 6));
    assert!(checks.iter().all(|c| c.name != "Load of a day" && c.name != "Missed day"), "{checks:?}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_a_damaged_contract_file_holds_up_today_for_two_tries_and_stays_on_the_status_page(pool: PgPool) {
    let mut desk = after_a_stop(pool, &[MONDAY, TUESDAY]).await;
    let mut db = desk.db().await;
    damage(&desk, MONDAY);
    for (minute, second, of_today) in [(30, 0, 0), (30, 10, 0), (31, 5, 0), (31, 10, 6)] {
        desk.step(TUESDAY, 7, minute, second).await;
        assert_eq!(segments_of(&mut db, TUESDAY).await, of_today, "7:{minute}:{second}");
    }
    let entries = runs(&mut db, 1000).await.unwrap().len();
    let checks = desk.at(TUESDAY, 8, 0).await;
    assert!(is_complete(&checks), "{checks:?}");
    assert!(check(&checks, "Load of a day").detail.contains("NSE F&O contracts refused"), "{checks:?}");
    assert_eq!(runs(&mut db, 1000).await.unwrap().len(), entries, "the same files are not read again and again");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_a_day_that_was_seen_empty_the_evening_before_was_missed_too(pool: PgPool) {
    let mut desk = thursday(pool).await;
    let mut db = desk.db().await;
    desk.at(THURSDAY, 19, 0).await;
    assert!(standing(&mut db, MONDAY).await.unwrap().is_some(), "from the first close on the next day is looked at");
    restart(&mut desk);
    bring(&desk, TUESDAY);
    let checks = while_copying(&mut desk, MONDAY, TUESDAY).await;
    assert!(check(&checks, "Missed day").detail.starts_with("28 Dec 2026 was missed"), "{checks:?}");
    bring(&desk, MONDAY);
    desk.at(TUESDAY, 7, 31).await;
    assert!(loads(&mut db).await.ends_with(&[MONDAY, TUESDAY]), "{:?}", loads(&mut db).await);
    assert_eq!(segments_of(&mut db, MONDAY).await, Segment::ALL.len());
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_a_day_that_one_exchange_has_loaded_the_evening_before_was_missed_too(pool: PgPool) {
    let mut desk = thursday(pool).await;
    let mut db = desk.db().await;
    desk.files.put(MONDAY, &nse("CM_security", MONDAY), SHARES);
    desk.at(THURSDAY, 19, 0).await;
    assert_eq!(segments_of(&mut db, MONDAY).await, 1);
    restart(&mut desk);
    bring(&desk, TUESDAY);
    while_copying(&mut desk, MONDAY, TUESDAY).await;
    bring(&desk, MONDAY);
    desk.at(TUESDAY, 7, 31).await;
    assert!(loads(&mut db).await.ends_with(&[MONDAY, TUESDAY]), "{:?}", loads(&mut db).await);
    assert_eq!(segments_of(&mut db, MONDAY).await, Segment::ALL.len());
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_a_load_that_breaks_off_in_the_middle_is_finished_before_the_later_days(pool: PgPool) {
    let mut desk = after_a_stop(pool, &[MONDAY, TUESDAY]).await;
    let mut db = desk.db().await;
    break_monday(&mut db, "<> 'NSECM'").await;
    desk.step(TUESDAY, 7, 30, 0).await;
    desk.step(TUESDAY, 7, 30, 10).await;
    assert_eq!((segments_of(&mut db, MONDAY).await, segments_of(&mut db, TUESDAY).await), (1, 0));
    repair(&mut db).await;
    restart(&mut desk);
    let checks = desk.at(TUESDAY, 7, 31).await;
    assert!(is_complete(&checks), "{checks:?}");
    assert_eq!(loads(&mut db).await, [THURSDAY, THURSDAY, MONDAY, TUESDAY]);
    assert_eq!(segments_of(&mut db, MONDAY).await, Segment::ALL.len());
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_a_folder_that_cannot_be_looked_at_for_a_moment_costs_no_day(pool: PgPool) {
    let mut desk = after_a_stop(pool, &[MONDAY, TUESDAY]).await;
    let mut db = desk.db().await;
    desk.step(TUESDAY, 7, 30, 0).await;
    let link = desk.files.0.join(MONDAY.to_string()).join("a-link-to-itself");
    std::os::unix::fs::symlink(&link, &link).unwrap();
    let checks = desk.step(TUESDAY, 7, 30, 10).await;
    assert_eq!((state(&checks, "Files of the days"), state(&checks, "Missed day")), (State::Failed, State::Waiting));
    std::fs::remove_file(&link).unwrap();
    desk.step(TUESDAY, 7, 30, 15).await;
    desk.step(TUESDAY, 7, 30, 25).await;
    assert!(loads(&mut db).await.ends_with(&[MONDAY, TUESDAY]), "{:?}", loads(&mut db).await);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_files_that_change_in_another_folder_hold_up_no_missed_day(pool: PgPool) {
    let mut desk = after_a_stop(pool, &[MONDAY, TUESDAY]).await;
    let mut db = desk.db().await;
    while_copying(&mut desk, THURSDAY, TUESDAY).await;
    assert_eq!(loads(&mut db).await, [THURSDAY, MONDAY, TUESDAY]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r3_the_line_of_a_fault_goes_when_its_day_is_loaded_or_given_up(pool: PgPool) {
    let mut desk = thursday(pool).await;
    // in the evening before, together with those of Thursday
    desk.files.put(MONDAY, "funds.csv", "code,ledger,ad_hoc\n");
    break_folder(&desk, MONDAY);
    let checks = desk.at(THURSDAY, 19, 0).await;
    assert!(check(&checks, "Load of a day").detail.starts_with("28 Dec 2026: the folder "), "{checks:?}");
    std::fs::remove_file(desk.files.0.join(MONDAY.to_string()).join("x.csv")).unwrap();
    bring(&desk, MONDAY);
    let has_line = |checks: &[Check]| checks.iter().any(|c| c.name == "Load of a day");
    assert!(!has_line(&desk.at(MONDAY, 7, 30).await));

    // nothing runs on Tuesday, and somebody moves its folder away because it cannot be loaded
    bring(&desk, TUESDAY);
    break_folder(&desk, TUESDAY);
    restart(&mut desk);
    assert!(has_line(&desk.at(WEDNESDAY, 7, 30).await));
    std::fs::rename(desk.files.0.join(TUESDAY.to_string()), desk.files.0.join("away")).unwrap();
    assert!(!has_line(&desk.at(WEDNESDAY, 7, 35).await));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_a_folder_that_cannot_be_looked_at_leaves_out_its_own_day_only(pool: PgPool) {
    let mut desk = after_a_stop(pool, &[MONDAY, TUESDAY]).await;
    let mut db = desk.db().await;
    // where nothing can be looked for
    std::fs::write(desk.files.0.join(FRIDAY.to_string()), "").unwrap();
    let checks = desk.at(TUESDAY, 7, 30).await;
    let folder = check(&checks, "Files of the days");
    assert!(folder.detail.starts_with("cannot be looked at: those of 25 Dec 2026: "), "{folder:?}");
    assert_eq!(folder.state, State::Failed);
    assert_eq!(loads(&mut db).await, [THURSDAY, THURSDAY, MONDAY, TUESDAY]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_a_missed_day_that_fails_once_is_tried_again_before_the_later_ones(pool: PgPool) {
    let mut desk = after_a_stop(pool, &[MONDAY, TUESDAY, WEDNESDAY]).await;
    let mut db = desk.db().await;
    break_monday(&mut db, "IS NOT NULL").await;
    let checks = desk.at(WEDNESDAY, 7, 30).await;
    assert_eq!(loads(&mut db).await, [THURSDAY]);
    let fault = check(&checks, "Load of a day");
    assert_eq!(fault.state, State::Failed);
    assert!(fault.detail.starts_with("28 Dec 2026: the database: "), "{fault:?}");
    assert!(check(&checks, "Missed day").detail.starts_with("28 Dec 2026 was missed"), "{checks:?}");
    repair(&mut db).await;
    let checks = desk.at(WEDNESDAY, 7, 35).await;
    assert_eq!(loads(&mut db).await, [THURSDAY, MONDAY, TUESDAY, WEDNESDAY]);
    assert!(checks.iter().all(|c| !["Load of a day", "Missed day"].contains(&&c.name[..])), "{checks:?}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_a_missed_day_that_cannot_be_loaded_holds_up_no_later_one(pool: PgPool) {
    let mut desk = after_a_stop(pool, &[MONDAY, TUESDAY, WEDNESDAY]).await;
    let mut db = desk.db().await;
    break_folder(&desk, MONDAY);
    desk.at(WEDNESDAY, 7, 30).await;
    let checks = desk.at(WEDNESDAY, 7, 35).await;
    assert_eq!(loads(&mut db).await, [THURSDAY, TUESDAY, WEDNESDAY]);
    let left = check(&checks, "Days to close");
    assert!(left.detail.contains("of 28 Dec 2026 were never loaded"), "{left:?}");
    let failed = runs(&mut db, 1000).await.unwrap().into_iter().filter(|r| r.result == RunResult::Failed);
    let failed: Vec<_> = failed.map(|r| (r.job, r.day)).collect();
    assert_eq!(failed, [(Job::Load, Some(MONDAY))], "the same fault has one entry");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r3_two_days_that_fail_have_one_entry_each(pool: PgPool) {
    let mut desk = after_a_stop(pool, &[TUESDAY]).await;
    let mut db = desk.db().await;
    break_folder(&desk, TUESDAY);
    break_folder(&desk, THURSDAY);
    for minute in 0..5 {
        desk.at(TUESDAY, 9, 2 * minute).await;
    }
    let failed = runs(&mut db, 1000).await.unwrap().into_iter().filter(|r| r.result == RunResult::Failed);
    assert_eq!(failed.map(|r| r.day).collect::<Vec<_>>(), [Some(TUESDAY), Some(THURSDAY)]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_today_waits_while_files_of_a_missed_day_are_copied(pool: PgPool) {
    // the program runs, and nothing was there yet when it started
    let mut desk = after_a_stop(pool, &[]).await;
    let mut db = desk.db().await;
    desk.at(TUESDAY, 7, 30).await;
    desk.publish(MONDAY, THURSDAY, dec!(101), Some(dec!(25010)));
    desk.step(TUESDAY, 8, 0, 0).await;
    desk.publish(TUESDAY, MONDAY, dec!(102), Some(dec!(25020)));
    desk.step(TUESDAY, 8, 0, 3).await;
    desk.open(MONDAY, SHARE);
    desk.step(TUESDAY, 8, 0, 8).await;
    let checks = desk.step(TUESDAY, 8, 0, 14).await;
    let waits = check(&checks, "Missed day");
    let text = "28 Dec 2026 was missed and is loaded before today. That has waited since 08:00 on 29 Dec, until no file in its \
                folder changes any more or its load is tried again";
    assert_eq!((waits.state, &waits.detail[..]), (State::Waiting, text));
    assert!(standing(&mut db, MONDAY).await.unwrap().is_none());
    desk.step(TUESDAY, 8, 0, 18).await;
    assert!(loads(&mut db).await.ends_with(&[MONDAY, TUESDAY]));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_today_does_not_wait_for_a_day_that_was_loaded(pool: PgPool) {
    let mut desk = after_a_stop(pool, &[MONDAY, TUESDAY]).await;
    let mut db = desk.db().await;
    desk.at(TUESDAY, 7, 30).await;
    restart(&mut desk);
    desk.files.put(TUESDAY, "funds.csv", "code,ledger,ad_hoc\nC1,1005,0\n");
    for second in [0, 5, 10, 15] {
        // somebody writes there all the time
        desk.files.put(MONDAY, "notes.txt", &format!("{:1$}", "", second as usize));
        desk.step(TUESDAY, 9, 0, second).await;
    }
    let funds = reference::read_funds(&mut db, TUESDAY).await.unwrap();
    assert_eq!(funds.by_client.get("C1").map(|f| f.total()), Some(dec!(1005)));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_a_load_that_a_person_asks_for_waits_for_the_missed_days_too(pool: PgPool) {
    let mut desk = after_a_stop(pool, &[MONDAY, TUESDAY]).await;
    let mut db = desk.db().await;
    ask(&mut db, TUESDAY, Wish::Load).await.unwrap();
    desk.at(TUESDAY, 7, 30).await;
    assert_eq!(loads(&mut db).await, [THURSDAY, MONDAY, TUESDAY]);
    assert!(requests(&mut db, 1).await.unwrap()[0].ended.is_some());
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_a_missed_session_on_a_weekend_is_made_up_for(pool: PgPool) {
    let sunday = date(2026, 12, 27);
    let mut desk = after_a_stop(pool, &[MONDAY]).await;
    let mut db = desk.db().await;
    let text = "segment,date,open,close,occasion\nNSECM,27-12-2026,18:00,19:00,Diwali\n";
    desk.files.list("special-sessions.csv", text);
    desk.files.put(sunday, &nse("CM_security", sunday), SHARES);
    let start = ist::at(MONDAY, 7, 30);
    for seconds in [0, 10, 20, 30] {
        desk.automatic.step(&mut db, start + SignedDuration::from_secs(seconds)).await.unwrap();
    }
    assert!(loads(&mut db).await.ends_with(&[sunday, MONDAY]), "{:?}", loads(&mut db).await);
}
