//! What the downloads learn from the load, with a real PostgreSQL.

use day_cycle::{Said, Verdict, load_day, verdicts};
use jiff::Timestamp;
use jiff::civil::{Date, date};
use sha2::{Digest, Sha256};
use sqlx::PgPool;

mod made_up;

use made_up::{Files, mcx, nse};

const MONDAY: Date = date(2026, 12, 28);
const TUESDAY: Date = date(2026, 12, 29);
const OF_MCX: &str = "MCXScrips.bcp";

async fn load(pool: &PgPool, files: &Files, day: Date) {
    let kept = files.0.join("kept");
    load_day(&mut pool.acquire().await.unwrap(), &files.places(&kept, None), day, false).await.unwrap();
}

async fn about(pool: &PgPool, days: &[Date], name: &str) -> Vec<Verdict> {
    let all = verdicts(&mut pool.acquire().await.unwrap(), days).await.unwrap();
    all.into_iter().filter(|v| v.file_name == name).collect()
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r24_the_load_says_which_files_are_refused_and_which_are_those_of_an_earlier_day(pool: PgPool) {
    let files = Files::new();
    files.holidays("25-Dec-2026");
    files.put(MONDAY, OF_MCX, &mcx("7"));
    files.put(TUESDAY, OF_MCX, &mcx("7"));
    files.put(TUESDAY, &nse("FO_contract", TUESDAY), "<html>");
    load(&pool, &files, MONDAY).await;
    load(&pool, &files, TUESDAY).await;
    let written = std::fs::metadata(files.0.join(TUESDAY.to_string()).join(OF_MCX)).unwrap().modified().unwrap();
    let old = about(&pool, &[MONDAY, TUESDAY], OF_MCX).await;
    assert_eq!(old.iter().map(|v| (v.day, v.said)).collect::<Vec<_>>(), [(MONDAY, Said::New), (TUESDAY, Said::Old)]);
    assert!(old[1].at >= Timestamp::try_from(written).unwrap(), "the file was there before the load looked at it");
    assert_eq!(about(&pool, &[TUESDAY], &nse("FO_contract", TUESDAY)).await[0].said, Said::Refused);

    files.put(TUESDAY, OF_MCX, &mcx("8"));
    files.nse_fo(TUESDAY, 3, 65);
    load(&pool, &files, TUESDAY).await;
    for (name, before) in [(OF_MCX, Said::Old), (&nse("FO_contract", TUESDAY), Said::Refused)] {
        let mut all = about(&pool, &[TUESDAY], name).await;
        all.sort_by_key(|v| v.at);
        assert_eq!(all.iter().map(|v| v.said).collect::<Vec<_>>(), [before, Said::New], "each content of {name}");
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
