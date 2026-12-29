//! What the downloads learn from the load, with a real PostgreSQL.

use day_cycle::{Said, Verdict, load_day, verdicts};
use jiff::Timestamp;
use jiff::civil::{Date, date};
use sha2::{Digest, Sha256};
use sqlx::PgPool;

mod made_up;

use made_up::{Files, mcx, nse};

const FRIDAY: Date = date(2026, 12, 25);
const MONDAY: Date = date(2026, 12, 28);
const TUESDAY: Date = date(2026, 12, 29);
const WEDNESDAY: Date = date(2026, 12, 30);
const OF_MCX: &str = "MCXScrips.bcp";

async fn load(pool: &PgPool, files: &Files, day: Date) {
    let kept = files.0.join("kept");
    load_day(&mut pool.acquire().await.unwrap(), &files.places(&kept, None), day, false).await.unwrap();
}

async fn about(pool: &PgPool, days: &[Date], name: &str) -> Vec<Verdict> {
    let mut db = pool.acquire().await.unwrap();
    let calendar = reference::calendar(&mut db).await.unwrap();
    let all = verdicts(&mut db, &calendar, days).await.unwrap();
    all.into_iter().filter(|v| v.file_name == name).collect()
}

/// In the order in which the files came.
async fn said(pool: &PgPool, day: Date, name: &str) -> Vec<Said> {
    let mut all = about(pool, &[day], name).await;
    all.sort_by_key(|v| v.at);
    all.iter().map(|v| v.said).collect()
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r24_the_load_says_which_files_are_refused_and_which_are_those_of_an_earlier_day(pool: PgPool) {
    let files = Files::new();
    files.holidays("25-Dec-2026");
    files.put(FRIDAY, OF_MCX, &mcx("6"));
    files.put(MONDAY, OF_MCX, &mcx("7"));
    files.put(TUESDAY, OF_MCX, &mcx("7"));
    files.put(TUESDAY, &nse("FO_contract", TUESDAY), "<html>");
    for day in [FRIDAY, MONDAY, TUESDAY] {
        load(&pool, &files, day).await;
    }
    let written = std::fs::metadata(files.0.join(TUESDAY.to_string()).join(OF_MCX)).unwrap().modified().unwrap();
    let old = about(&pool, &[MONDAY, TUESDAY], OF_MCX).await;
    assert_eq!(old.iter().map(|v| (v.day, v.said)).collect::<Vec<_>>(), [(MONDAY, Said::New), (TUESDAY, Said::Old)]);
    assert!(old[1].at >= Timestamp::try_from(written).unwrap(), "the file was there before the load looked at it");
    assert_eq!(about(&pool, &[TUESDAY], &nse("FO_contract", TUESDAY)).await[0].said, Said::Refused);

    files.put(TUESDAY, OF_MCX, &mcx("8"));
    files.nse_fo(TUESDAY, 3, 65);
    load(&pool, &files, TUESDAY).await;
    // NSE's name says the day, so nothing of the day before is needed
    for (name, before) in [(OF_MCX, Said::Old), (&nse("FO_contract", TUESDAY), Said::Refused)] {
        assert_eq!(said(&pool, TUESDAY, name).await, [before, Said::New], "each content of {name}");
    }
    assert!(about(&pool, &[], OF_MCX).await.is_empty());

    // a bad one of the same name says nothing about the good one, also when it is gone again
    let (name, day) = (nse("FO_contract", TUESDAY), files.0.join(TUESDAY.to_string()));
    let good = std::fs::read(day.join(&name)).unwrap();
    files.put(TUESDAY, &name, "a,b\n");
    load(&pool, &files, TUESDAY).await;
    std::fs::write(day.join(&name), &good).unwrap();
    load(&pool, &files, TUESDAY).await;
    let hash = Sha256::digest(&good).iter().map(|b| format!("{b:02x}")).collect::<String>();
    let of_good = about(&pool, &[TUESDAY], &name).await.into_iter().find(|v| v.hash == hash);
    assert_eq!(of_good.map(|v| v.said), Some(Said::New));
}

/// MCX's file has no date, so an old one can look new when nothing is there to compare it with.
#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r24_a_file_counts_as_new_only_when_the_day_before_has_one_of_its_own(pool: PgPool) {
    let files = Files::new();
    files.holidays("24-Dec-2026");
    for (day, token, expected) in [
        (FRIDAY, "7", Said::Unsure),
        // Monday has only the file of Friday, so the one of Tuesday can be that of Monday
        (MONDAY, "7", Said::Old),
        (TUESDAY, "8", Said::Unsure),
        (WEDNESDAY, "9", Said::New),
    ] {
        files.put(day, OF_MCX, &mcx(token));
        load(&pool, &files, day).await;
        assert_eq!(said(&pool, day, OF_MCX).await, [expected], "{day}");
    }
}

/// Else nobody would ask the site for a good one as long as it lies there.
#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r24_a_file_that_cannot_be_unpacked_counts_as_refused(pool: PgPool) {
    let files = Files::new();
    let name = format!("{}.gz", nse("FO_contract", TUESDAY));
    files.put(TUESDAY, &name, "cut off");
    load(&pool, &files, TUESDAY).await;
    assert_eq!(said(&pool, TUESDAY, &name).await, [Said::Refused]);
}
