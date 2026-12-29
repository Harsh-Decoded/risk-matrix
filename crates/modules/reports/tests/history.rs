//! A history read from a real PostgreSQL. `scripts/check.sh` starts one and runs these too.

use jiff::civil::{Date, date};
use kernel::Segment;
use margin::Highest;
use reports::{Short, ShortDays, history};
use rust_decimal::dec;
use sqlx::PgPool;

const MONDAY: Date = date(2026, 12, 28);
const TUESDAY: Date = date(2026, 12, 29);

/// Two days. On the second MCX is not closed and the margins at the close are missing. C1 is short on both, C2 has no margin
/// and no funds.
const DAYS: &str = "
    INSERT INTO reference.client (code, name, status, pan)
        VALUES ('C1', 'One', 'open', 'AAAAA0001A'), ('C2', 'Two', 'open', 'AAAAA0002A');
    INSERT INTO reference.client_funds (trading_day, client_id, ledger, ad_hoc)
        SELECT '2026-12-28', id, 90, 10 FROM reference.client WHERE code = 'C1';
    INSERT INTO reference.ad_hoc_funds (trading_day, client_id, amount)
        SELECT '2026-12-29', id, 30 FROM reference.client WHERE code = 'C1';
    INSERT INTO positions.closing (trading_day, segment, made_from)
        SELECT day, segment, '' FROM unnest(ARRAY['2026-12-28', '2026-12-29']::date[]) day,
               unnest(ARRAY['NSECM', 'NSEFO', 'NSECD', 'BSECM', 'BSEFO', 'MCX']) segment
        WHERE (day, segment) <> ('2026-12-29', 'MCX');
    INSERT INTO positions.client_day (trading_day, segment, client, day_mtm, trades_mtm, month_mtm, is_complete) VALUES
        ('2026-12-28', 'NSEFO', 'C1', 100, 10, 0, true), ('2026-12-28', 'MCX', 'C1', -30.5, 0, 0, true),
        ('2026-12-29', 'NSEFO', 'C1', 5, 5, 0, true), ('2026-12-29', 'NSECM', 'C2', 1, 0, 0, false);
    INSERT INTO margin.sample (trading_day, number, kind, planned_for, taken_at) VALUES
        ('2026-12-28', 1, 'random', now(), now()), ('2026-12-28', 2, 'close', now(), now()),
        ('2026-12-29', 1, 'random', now(), now()), ('2026-12-29', 2, 'close', now(), NULL);
    INSERT INTO margin.sample_margin
        (trading_day, number, client, segment, span, exposure, additional, tender, cash, delivery, is_complete, was_open)
        VALUES
        ('2026-12-28', 1, 'C1', 'NSEFO', 80, 10, 0, 0, 0, 0, true, true),
        ('2026-12-28', 1, 'C1', 'MCX', -5, 0, 3, 0, 12, 99, true, true),
        ('2026-12-28', 2, 'C1', 'NSEFO', 60, 10, 0, 0, 0, 0, true, true),
        ('2026-12-29', 1, 'C1', 'NSEFO', 150, 0, 0, 0, 0, 0, true, true);
    INSERT INTO margin.peak (trading_day, client, segment, margin, reached_at, is_complete) VALUES
        ('2026-12-28', 'C1', 'ALL', 130, now(), false), ('2026-12-28', 'C1', 'NSEFO', 125, now(), true);
";

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r34_a_client_has_one_line_a_day_over_all_segments(pool: PgPool) {
    sqlx::raw_sql(DAYS).execute(&pool).await.unwrap();
    let mut db = pool.acquire().await.unwrap();
    let all = history(&mut db, (MONDAY, TUESDAY), None).await.unwrap();
    assert_eq!(all.since, Some(MONDAY));
    assert_eq!(all.days.iter().map(|d| d.missing.clone()).collect::<Vec<_>>(), [vec![], vec![Segment::Mcx]]);
    let who: Vec<_> = all.lines.iter().map(|l| (l.day, l.client.as_str())).collect();
    assert_eq!(who, [(MONDAY, "C1"), (TUESDAY, "C1"), (TUESDAY, "C2")]);

    let [monday, tuesday, other] = &all.lines[..] else { panic!("{all:?}") };
    let results = monday.results.unwrap();
    assert_eq!((results.day, results.trades, results.day_is_complete), (dec!(69.5), dec!(10), true));
    // the bought options on MCX are worth more than their risk, and lower nothing elsewhere
    assert_eq!((monday.funds, monday.short), (Some(dec!(100)), Short::By(dec!(5))));
    assert_eq!(monday.peak, Some(Highest { margin: dec!(130), is_complete: false }));

    let results = tuesday.results.unwrap();
    assert_eq!((results.day, results.month, results.year), (dec!(5), dec!(74.5), dec!(74.5)));
    assert!(!results.day_is_complete && !results.month_is_complete);
    assert_eq!((tuesday.funds, tuesday.peak), (Some(dec!(120)), None), "the ledger of the day before is the newest");
    assert_eq!((monday.funds_are_old, tuesday.funds_are_old), (false, true));
    assert_eq!(tuesday.short, Short::By(dec!(30)));
    assert_eq!(tuesday.short_days, ShortDays { in_a_row: 2, in_month: 2, unknown_in_month: days_before_monday() });
    assert_eq!((other.funds, other.short), (None, Short::Unknown), "nobody knows what the close would have shown");

    let one = history(&mut db, (TUESDAY, TUESDAY), Some(&["C1".to_string()])).await.unwrap();
    assert_eq!(one.lines, std::slice::from_ref(tuesday), "what came before the first day is in the sums");
    assert_eq!(history(&mut db, (MONDAY, TUESDAY), Some(&[])).await.unwrap().lines, []);
}

/// The segments of the shares close at 15:30, those of futures and options after them, and MCX at night. The funds stand
/// for all of them at once.
#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r36_the_margins_of_all_segments_count_together_also_when_some_are_closed_already(pool: PgPool) {
    let sql = "
        INSERT INTO reference.client (code, name, status, pan) VALUES ('C1', 'One', 'open', 'AAAAA0001A');
        INSERT INTO reference.client_funds (trading_day, client_id, ledger, ad_hoc)
            SELECT '2026-12-28', id, 100, 0 FROM reference.client;
        INSERT INTO margin.sample (trading_day, number, kind, planned_for, taken_at) VALUES
            ('2026-12-28', 1, 'close', now(), now()), ('2026-12-28', 2, 'close', now(), now());
        INSERT INTO margin.sample_margin
            (trading_day, number, client, segment, span, exposure, additional, tender, cash, delivery, is_complete,
             was_open) VALUES
            ('2026-12-28', 1, 'C1', 'NSECM', 0, 0, 0, 0, 50, 0, true, true),
            ('2026-12-28', 1, 'C1', 'NSEFO', 80, 0, 0, 0, 0, 0, true, false),
            ('2026-12-28', 2, 'C1', 'NSECM', 0, 0, 0, 0, 50, 0, true, false),
            ('2026-12-28', 2, 'C1', 'NSEFO', 80, 0, 0, 0, 0, 0, true, true);
    ";
    sqlx::raw_sql(sql).execute(&pool).await.unwrap();
    let all = history(&mut pool.acquire().await.unwrap(), (MONDAY, MONDAY), None).await.unwrap();
    assert_eq!(all.lines[0].short, Short::By(dec!(30)));
}

/// The trading days of December of which nothing was kept.
fn days_before_monday() -> u32 {
    let first = date(2026, 12, 1);
    let is_weekday =
        |day: &Date| !matches!(day.weekday(), jiff::civil::Weekday::Saturday | jiff::civil::Weekday::Sunday);
    u32::try_from(first.series(jiff::ToSpan::days(1)).take_while(|d| *d < MONDAY).filter(is_weekday).count()).unwrap()
}
