//! The module against a real PostgreSQL. `scripts/check.sh` starts one and runs these too.

use std::sync::Arc;

use jiff::civil::{Date, date};
use jiff::{Timestamp, ToSpan};
use kernel::{Segment, ist};
use margin::{
    AtMoments, Highest, Parts, Peak, PeakOf, Sample, SampleKind, SampleMargin, SampledMargin, day_margins, day_record,
    read_kept_margins,
};
use rust_decimal::{Decimal, dec};
use sqlx::PgPool;

const DAY: Date = date(2027, 1, 4);

fn at(minute: i64) -> Timestamp {
    ist::at(DAY, 9, 15) + minute.minutes() + 123_456.microseconds()
}

fn peak(of: PeakOf, margin: Decimal, minute: i64) -> (PeakOf, Peak) {
    let file = matches!(of, PeakOf::Segment(Segment::NseFo)).then(|| Arc::from("nsccl.20270104.i01.spn"));
    let file_hash = file.as_ref().map(|_| Arc::from("abc"));
    (of, Peak { margin, at: at(minute), is_complete: minute > 0, file, file_hash })
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e6_peaks_are_read_back_as_they_were_saved(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let fo = PeakOf::Segment(Segment::NseFo);
    let first = (Arc::from("C1"), vec![peak(PeakOf::Everything, dec!(150.25), 0), peak(fo, dec!(150.25), 0)]);
    // of the second one nothing is known but that something is missing
    let second = (Arc::from("C2"), vec![peak(PeakOf::Everything, dec!(0), 0)]);
    day_record::save_peaks(&mut db, DAY, &[first.clone(), second.clone()]).await.unwrap();
    assert_eq!(day_record::peaks(&mut db, DAY).await.unwrap(), [first, second.clone()]);
    assert!(day_record::peaks(&mut db, date(2027, 1, 5)).await.unwrap().is_empty());

    // one that started again keeps no old segment, and another client is not touched
    let lower = (Arc::from("C1"), vec![peak(PeakOf::Everything, dec!(70), 5)]);
    day_record::save_peaks(&mut db, DAY, std::slice::from_ref(&lower)).await.unwrap();
    assert_eq!(day_record::peaks(&mut db, DAY).await.unwrap(), [lower, second.clone()]);
    day_record::save_peaks(&mut db, DAY, &[(Arc::from("C1"), vec![])]).await.unwrap();
    assert_eq!(day_record::peaks(&mut db, DAY).await.unwrap(), [second]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r13_the_moments_of_a_day_are_drawn_once_and_each_is_taken_once(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let sample = |number, kind, minute| Sample { number, kind, at: at(minute), taken_at: None };
    let planned = [sample(1, SampleKind::Random, 30), sample(2, SampleKind::Close, 375)];
    let first = |known: &[Sample]| {
        assert!(known.is_empty());
        planned.to_vec()
    };
    assert_eq!(day_record::samples(&mut db, DAY, first).await.unwrap(), planned);
    let later = sample(3, SampleKind::Close, 880);
    let another_segment = |known: &[Sample]| {
        assert_eq!(known, planned);
        vec![later]
    };
    assert_eq!(day_record::samples(&mut db, DAY, another_segment).await.unwrap(), [planned[0], planned[1], later]);

    let margin = |client: &str, cash| SampleMargin {
        client: client.into(),
        of: PeakOf::Segment(Segment::NseCash),
        parts: Parts { cash, span: dec!(-5.5), ..Parts::default() },
        is_complete: true,
        was_open: true,
        file: None,
    };
    let taken = Sample { taken_at: Some(at(31)), ..planned[0] };
    day_record::save_sample(&mut db, DAY, 1, at(31), &[margin("C1", dec!(10)), margin("C2", dec!(20))]).await.unwrap();
    day_record::save_sample(&mut db, DAY, 1, at(32), &[margin("C1", dec!(999))]).await.unwrap();
    assert_eq!(day_record::samples(&mut db, DAY, |_| vec![]).await.unwrap(), [taken, planned[1], later]);
    let kept: Vec<(String, Decimal, Decimal)> =
        sqlx::query_as("SELECT client, cash, span FROM margin.sample_margin ORDER BY client")
            .fetch_all(&mut *db)
            .await
            .unwrap();
    assert_eq!(kept, [("C1".into(), dec!(10), dec!(-5.5)), ("C2".into(), dec!(20), dec!(-5.5))]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_row_that_somebody_holds_ends_a_save_after_a_few_seconds(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let peaks = [(Arc::from("C1"), vec![peak(PeakOf::Everything, dec!(70), 5)])];
    day_record::save_peaks(&mut db, DAY, &peaks).await.unwrap();
    let mut other = pool.begin().await.unwrap();
    sqlx::query("UPDATE margin.peak SET margin = 1").execute(&mut *other).await.unwrap();
    let started = std::time::Instant::now();
    assert!(day_record::save_peaks(&mut db, DAY, &peaks).await.is_err());
    assert!(started.elapsed().as_secs() < 10);
    other.rollback().await.unwrap();
    day_record::save_peaks(&mut db, DAY, &peaks).await.unwrap();
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r13_the_peak_and_the_moments_of_a_day_are_read_for_one_segment_or_all_together(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let fo = PeakOf::Segment(Segment::NseFo);
    let peaks = [(Arc::from("C1"), vec![peak(PeakOf::Everything, dec!(900), 5), peak(fo, dec!(700), 5)])];
    day_record::save_peaks(&mut db, DAY, &peaks).await.unwrap();
    let moment = Sample { number: 1, kind: SampleKind::Random, at: at(30), taken_at: None };
    day_record::samples(&mut db, DAY, |_| vec![moment]).await.unwrap();
    let margin = |client: &str, segment, (span, cash), is_complete, was_open| SampleMargin {
        client: client.into(),
        of: PeakOf::Segment(segment),
        parts: Parts { span, cash, delivery: dec!(50), ..Parts::default() },
        is_complete,
        was_open,
        file: None,
    };
    let margins = [
        margin("C1", Segment::NseFo, (dec!(-300), dec!(0)), true, true),
        margin("C1", Segment::NseCash, (dec!(0), dec!(40)), false, false),
        margin("C2", Segment::NseFo, (dec!(200), dec!(0)), true, true),
        margin("C3", Segment::NseCash, (dec!(0), dec!(70)), true, false),
    ];
    day_record::save_sample(&mut db, DAY, 1, at(31), &margins).await.unwrap();

    let sampled = |margin, is_complete| vec![SampledMargin { number: 1, margin, is_complete }];
    let all = read_kept_margins(&mut db, DAY, PeakOf::Everything).await.unwrap();
    assert_eq!(all.moments, [Sample { taken_at: Some(at(31)), ..moment }]);
    assert_eq!(all.clients["C1"].peak.as_ref().map(|p| p.margin), Some(dec!(900)));
    assert_eq!(all.clients["C1"].samples, sampled(dec!(40), false), "a credit in one segment lowers no other");
    assert_eq!((&all.clients["C2"].peak, &all.clients["C2"].samples), (&None, &sampled(dec!(200), true)));
    assert!(!all.clients.contains_key("C3"), "nobody looks at a client whose segments are closed");
    let one = read_kept_margins(&mut db, DAY, fo).await.unwrap();
    assert_eq!(one.clients["C1"].peak.as_ref().map(|p| p.margin), Some(dec!(700)));
    assert_eq!(one.clients["C1"].samples, sampled(dec!(0), true));
    let cash = read_kept_margins(&mut db, DAY, PeakOf::Segment(Segment::NseCash)).await.unwrap();
    assert!(cash.clients.is_empty(), "it was not open then");

    let of_day = day_margins(&mut db, (DAY, DAY), None).await.unwrap();
    let highest = |margin, is_complete| AtMoments::Needed(Highest { margin, is_complete });
    let found: Vec<_> = of_day.iter().map(|m| (m.client.as_str(), m.at_moments)).collect();
    assert_eq!(found.len(), 3);
    assert!(found.contains(&("C1", highest(dec!(40), false))) && found.contains(&("C2", highest(dec!(200), true))));
    assert!(found.contains(&("C3", AtMoments::NotLookedAt)));
}
