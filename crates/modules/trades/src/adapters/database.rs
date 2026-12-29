//! The module's tables in PostgreSQL.

use std::collections::{HashMap, HashSet};

use jiff::civil::{Date, Time};
use kernel::{Segment, ist};
use rust_decimal::Decimal;
use sqlx::{PgConnection, PgExecutor, PgPool};

use crate::adapters::file::Place;
use crate::domain::again::{Before, difference};
use crate::domain::line::{LeftOut, Reported};
use crate::domain::once::{Report, who_counts};
use crate::domain::trade::{Gaps, OwnTrade, Side, Standing, TradeChange, WaitingLine};

/// A file as it stands in the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFile {
    pub id: i64,
    pub place: Place,
    pub settings: String,
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("the file was read by another program at the same time")]
    ReadElsewhere,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// What was read from a file in one step.
#[derive(Debug, Clone, Copy)]
pub struct Batch<'a> {
    pub source: &'a str,
    pub day: Date,
    pub file_name: &'a str,
    /// Of the source's settings.
    pub settings: &'a str,
    /// The file as it stood when the reading began.
    pub before: Option<&'a StoredFile>,
    pub place: &'a Place,
    pub how: How,
    pub trades: &'a [(i64, Reported)],
    pub left_out: &'a [(i64, String, LeftOut)],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// The lines come after those that were read before.
    More,
    /// These are all lines of the file. What was read before and is not among them stops counting.
    Again,
    /// These are the lines that waited for their contract.
    Waited,
}

/// What a source has given so far.
#[derive(Debug, Clone, Default, PartialEq, Eq, sqlx::FromRow)]
pub struct Counts {
    /// All trades in the file.
    pub trades: i64,
    /// Those that count from another file.
    pub repeats: i64,
    pub without_time: i64,
    /// In India, such as 15:29:58.
    pub last_at: Option<String>,
    pub left_out: i64,
    /// Those of them that wait for their contract.
    pub waiting: i64,
}

fn unexpected(what: &str, text: &str) -> sqlx::Error {
    sqlx::Error::Decode(format!("the database has {text:?} for {what}").into())
}

fn side_code(side: Side) -> &'static str {
    match side {
        Side::Buy => "buy",
        Side::Sell => "sell",
    }
}

fn side(code: &str) -> Result<Side, sqlx::Error> {
    match code {
        "buy" => Ok(Side::Buy),
        "sell" => Ok(Side::Sell),
        _ => Err(unexpected("a side", code)),
    }
}

fn standing(code: &str) -> Result<Standing, sqlx::Error> {
    match code {
        "counts" => Ok(Standing::Counts),
        "repeat" => Ok(Standing::Repeat),
        "replaced" => Ok(Standing::Replaced),
        _ => Err(unexpected("a standing", code)),
    }
}

pub async fn find_file(db: impl PgExecutor<'_>, day: Date, file_name: &str) -> Result<Option<StoredFile>, sqlx::Error> {
    let row: Option<(i64, i64, i64, String, String, String)> = sqlx::query_as(
        "SELECT id, read_bytes, read_lines, start_hash, end_hash, settings_hash FROM trades.source_file
         WHERE trading_day = $1::date AND file_name = $2",
    )
    .bind(day.to_string())
    .bind(file_name)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(id, bytes, lines, start, end, settings)| {
        let place = Place { bytes: bytes.unsigned_abs(), lines: lines.unsigned_abs(), start, end };
        StoredFile { id, place, settings }
    }))
}

/// The names of all files that trades of `day` were read from.
pub async fn files_of(db: &PgPool, day: Date) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT file_name FROM trades.source_file WHERE trading_day = $1::date AND read_bytes > 0")
        .bind(day.to_string())
        .fetch_all(db)
        .await
}

/// The lines of a file that wait for their contract.
pub async fn waiting_lines(db: &PgPool, file: i64) -> Result<Vec<(i64, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT line, text FROM trades.left_out WHERE file_id = $1 AND waits_as_trade_id IS NOT NULL ORDER BY line",
    )
    .bind(file)
    .fetch_all(db)
    .await
}

pub async fn counts(db: &PgPool, file: i64) -> Result<Counts, sqlx::Error> {
    sqlx::query_as(
        "SELECT t.*, l.* FROM
             (SELECT count(*) AS trades, count(*) FILTER (WHERE standing = 'repeat') AS repeats,
                     count(*) FILTER (WHERE traded_at IS NULL) AS without_time,
                     to_char(max(traded_at) AT TIME ZONE 'Asia/Kolkata', 'HH24:MI:SS') AS last_at
              FROM trades.trade WHERE file_id = $1 AND standing <> 'replaced') t,
             (SELECT count(*) AS left_out, count(waits_as_trade_id) AS waiting
              FROM trades.left_out WHERE file_id = $1) l",
    )
    .bind(file)
    .fetch_one(db)
    .await
}

/// Everything in one step: the trades, the lines left out and the place that was reached.
pub async fn store(db: &PgPool, batch: Batch<'_>) -> Result<StoredFile, StoreError> {
    let mut tx = db.begin().await?;
    // one source at a time: which trades count depends on what the others stored
    let last: i64 = sqlx::query_scalar("SELECT number FROM trades.last_change FOR UPDATE").fetch_one(&mut *tx).await?;
    if find_file(&mut *tx, batch.day, batch.file_name).await?.as_ref() != batch.before {
        return Err(StoreError::ReadElsewhere);
    }
    let file = store_file(&mut tx, &batch).await?;
    let mut numbers = last + 1..;
    let all: Vec<&(i64, Reported)> = batch.trades.iter().collect();
    let (new, gone) = match batch.how {
        How::Again => replace(&mut tx, file, batch.trades, &mut numbers).await?,
        How::More | How::Waited => (all, Vec::new()),
    };
    let standings = decide(&mut tx, file, batch.day, &new, &gone, &mut numbers).await?;
    insert(&mut tx, file, batch.day, &new, &standings, &mut numbers).await?;
    store_left_out(&mut tx, file, &batch).await?;
    if batch.how != How::More || batch.left_out.iter().any(|l| l.2.waits_as.is_some()) {
        // which lines wait for their contract is news too, also when no trade is
        numbers.next();
    }
    let used = numbers.next().expect("numbers never end") - 1;
    if used > last {
        sqlx::query("UPDATE trades.last_change SET number = $1, updated_at = now()")
            .bind(used)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(StoredFile { id: file, place: batch.place.clone(), settings: batch.settings.into() })
}

async fn store_file(db: &mut PgConnection, batch: &Batch<'_>) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO trades.source_file
             (source, trading_day, file_name, settings_hash, read_bytes, read_lines, start_hash, end_hash)
         VALUES ($1, $2::date, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (trading_day, file_name) DO UPDATE SET source = excluded.source,
             settings_hash = excluded.settings_hash, read_bytes = excluded.read_bytes, read_lines = excluded.read_lines,
             start_hash = excluded.start_hash, end_hash = excluded.end_hash, updated_at = now()
         RETURNING id",
    )
    .bind(batch.source)
    .bind(batch.day.to_string())
    .bind(batch.file_name)
    .bind(batch.settings)
    .bind(batch.place.bytes.cast_signed())
    .bind(batch.place.lines.cast_signed())
    .bind(&batch.place.start)
    .bind(&batch.place.end)
    .fetch_one(db)
    .await
}

/// Compares the file with what was read from it before. Gives the trades that are new and those that are gone.
async fn replace<'t>(
    db: &mut PgConnection,
    file: i64,
    now: &'t [(i64, Reported)],
    numbers: &mut impl Iterator<Item = i64>,
) -> Result<(Vec<&'t (i64, Reported)>, Vec<Reported>), sqlx::Error> {
    let before = read_trades(db, file).await?;
    let of: HashMap<i64, Reported> = before.iter().map(|b| (b.id, b.reported.clone())).collect();
    let difference = difference(before, now);
    let (ids, lines): (Vec<i64>, Vec<i64>) = difference.moved.into_iter().unzip();
    sqlx::query(
        "UPDATE trades.trade t SET line = n.line, updated_at = now()
         FROM unnest($1::bigint[], $2::bigint[]) n (id, line) WHERE t.id = n.id",
    )
    .bind(ids)
    .bind(lines)
    .execute(&mut *db)
    .await?;
    change_standing(db, &difference.gone, "replaced", numbers).await?;
    let gone = difference.gone.iter().filter_map(|id| of.get(id).cloned()).collect();
    Ok((difference.new.iter().map(|at| &now[*at]).collect(), gone))
}

async fn change_standing(
    db: &mut PgConnection,
    ids: &[i64],
    standing: &str,
    numbers: &mut impl Iterator<Item = i64>,
) -> Result<(), sqlx::Error> {
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "UPDATE trades.trade t SET standing = $3::trades.standing, change_number = n.number, updated_at = now()
         FROM unnest($1::bigint[], $2::bigint[]) n (id, number) WHERE t.id = n.id",
    )
    .bind(ids)
    .bind(numbers.take(ids.len()).collect::<Vec<_>>())
    .bind(standing)
    .execute(db)
    .await?;
    Ok(())
}

async fn read_trades(db: &mut PgConnection, file: i64) -> Result<Vec<Before>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        id: i64,
        line: i64,
        counts: bool,
        contract_id: i64,
        trade_number: Option<String>,
        trade_id: String,
        side: String,
        quantity: i64,
        price: Decimal,
        at: Option<String>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, line, standing = 'counts' AS counts, contract_id, trade_number, trade_id, side::text, quantity, price,
                to_char(traded_at AT TIME ZONE 'Asia/Kolkata', 'HH24:MI:SS.US') AS at
         FROM trades.trade WHERE file_id = $1 AND standing <> 'replaced'",
    )
    .bind(file)
    .fetch_all(db)
    .await?;
    let before = rows.into_iter().map(|r| {
        let reported = Reported {
            contract: r.contract_id,
            trade_number: r.trade_number,
            trade_id: r.trade_id,
            side: side(&r.side)?,
            quantity: r.quantity,
            price: r.price.normalize(),
            at: r.at.map(|t| t.parse::<Time>().map_err(|_| unexpected("a time", &t))).transpose()?,
        };
        Ok(Before { id: r.id, line: r.line, counts: r.counts, reported })
    });
    before.collect()
}

type TradeKey = (i64, String, Side);

fn key(r: &Reported) -> Option<TradeKey> {
    r.trade_number.clone().map(|number| (r.contract, number, r.side))
}

/// Says of each new trade whether it counts. A trade that was a repeat until now can take the place of one that is gone.
async fn decide(
    db: &mut PgConnection,
    file: i64,
    day: Date,
    new: &[&(i64, Reported)],
    gone: &[Reported],
    numbers: &mut impl Iterator<Item = i64>,
) -> Result<Vec<bool>, sqlx::Error> {
    let keys: HashSet<TradeKey> = new.iter().map(|(_, r)| r).chain(gone).filter_map(key).collect();
    let mut of_key: HashMap<TradeKey, (Vec<Stored>, Vec<usize>)> = HashMap::new();
    for stored in read_reports(db, day, &keys).await? {
        of_key.entry(stored.key.clone()).or_default().0.push(stored);
    }
    for (at, (_, reported)) in new.iter().enumerate() {
        if let Some(key) = key(reported) {
            of_key.entry(key).or_default().1.push(at);
        }
    }
    // a trade without a number is known by its line alone
    let mut counts = vec![true; new.len()];
    let mut promoted = Vec::new();
    for (stored, added) in of_key.values() {
        let old = stored.iter().map(|s| Report { file: s.file, trade_id: &s.trade_id, counts: s.counts });
        let reports: Vec<Report> =
            old.chain(added.iter().map(|at| Report { file, trade_id: &new[*at].1.trade_id, counts: false })).collect();
        let decided = who_counts(&reports);
        let (of_stored, of_added) = decided.split_at(stored.len());
        promoted.extend(stored.iter().zip(of_stored).filter(|(s, now)| **now && !s.counts).map(|(s, _)| s.id));
        added.iter().zip(of_added).for_each(|(at, now)| counts[*at] = *now);
    }
    promoted.sort_unstable();
    change_standing(db, &promoted, "counts", numbers).await?;
    Ok(counts)
}

struct Stored {
    id: i64,
    file: i64,
    key: TradeKey,
    trade_id: String,
    counts: bool,
}

/// What stands in the database about these trades of the exchange, in the order in which it was read.
async fn read_reports(db: &mut PgConnection, day: Date, keys: &HashSet<TradeKey>) -> Result<Vec<Stored>, sqlx::Error> {
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<(i64, i64, i64, String, String, String, bool)> = sqlx::query_as(
        "SELECT t.id, t.file_id, t.contract_id, t.trade_number, t.side::text, t.trade_id, t.standing = 'counts'
         FROM unnest($2::bigint[], $3::text[], $4::text[]) k (contract_id, trade_number, side)
         JOIN trades.trade t ON t.trading_day = $1::date AND t.contract_id = k.contract_id
              AND t.trade_number = k.trade_number AND t.side = k.side::trades.side
         WHERE t.standing <> 'replaced' ORDER BY t.id",
    )
    .bind(day.to_string())
    .bind(keys.iter().map(|k| k.0).collect::<Vec<_>>())
    .bind(keys.iter().map(|k| k.1.as_str()).collect::<Vec<_>>())
    .bind(keys.iter().map(|k| side_code(k.2)).collect::<Vec<_>>())
    .fetch_all(db)
    .await?;
    rows.into_iter()
        .map(|(id, file, contract, number, s, trade_id, counts)| {
            Ok(Stored { id, file, key: (contract, number, side(&s)?), trade_id, counts })
        })
        .collect()
}

async fn insert(
    db: &mut PgConnection,
    file: i64,
    day: Date,
    new: &[&(i64, Reported)],
    counts: &[bool],
    numbers: &mut impl Iterator<Item = i64>,
) -> Result<(), sqlx::Error> {
    if new.is_empty() {
        return Ok(());
    }
    let moment = |at: Time| ist::to_utc(day.to_datetime(at)).to_string();
    let reported = || new.iter().map(|(_, r)| r);
    sqlx::query(
        "INSERT INTO trades.trade (file_id, trading_day, line, contract_id, trade_number, trade_id, side, quantity, price,
                                   traded_at, standing, change_number)
         SELECT $1, $2::date, n.line, n.contract_id, n.trade_number, n.trade_id, n.side::trades.side, n.quantity, n.price,
                n.traded_at::timestamptz, (CASE WHEN n.counts THEN 'counts' ELSE 'repeat' END)::trades.standing, n.number
         FROM unnest($3::bigint[], $4::bigint[], $5::text[], $6::text[], $7::text[], $8::bigint[], $9::numeric[],
                     $10::text[], $11::boolean[], $12::bigint[])
              n (line, contract_id, trade_number, trade_id, side, quantity, price, traded_at, counts, number)
         ORDER BY n.number",
    )
    .bind(file)
    .bind(day.to_string())
    .bind(new.iter().map(|(line, _)| *line).collect::<Vec<_>>())
    .bind(reported().map(|r| r.contract).collect::<Vec<_>>())
    .bind(reported().map(|r| r.trade_number.as_deref()).collect::<Vec<_>>())
    .bind(reported().map(|r| r.trade_id.as_str()).collect::<Vec<_>>())
    .bind(reported().map(|r| side_code(r.side)).collect::<Vec<_>>())
    .bind(reported().map(|r| r.quantity).collect::<Vec<_>>())
    .bind(reported().map(|r| r.price).collect::<Vec<_>>())
    .bind(reported().map(|r| r.at.map(moment)).collect::<Vec<_>>())
    .bind(counts)
    .bind(numbers.take(new.len()).collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(())
}

async fn store_left_out(db: &mut PgConnection, file: i64, batch: &Batch<'_>) -> Result<(), sqlx::Error> {
    let done_with = match batch.how {
        How::More => None,
        How::Again => Some("DELETE FROM trades.left_out WHERE file_id = $1"),
        How::Waited => Some("DELETE FROM trades.left_out WHERE file_id = $1 AND waits_as_trade_id IS NOT NULL"),
    };
    if let Some(delete) = done_with {
        sqlx::query(delete).bind(file).execute(&mut *db).await?;
    }
    if batch.left_out.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO trades.left_out (file_id, line, text, reason, waits_as_trade_id)
         SELECT $1, n.* FROM unnest($2::bigint[], $3::text[], $4::text[], $5::text[]) n",
    )
    .bind(file)
    .bind(batch.left_out.iter().map(|l| l.0).collect::<Vec<_>>())
    .bind(batch.left_out.iter().map(|l| l.1.as_str()).collect::<Vec<_>>())
    .bind(batch.left_out.iter().map(|l| l.2.reason.as_str()).collect::<Vec<_>>())
    .bind(batch.left_out.iter().map(|l| l.2.waits_as.as_deref()).collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(())
}

/// The number of the latest change of any trade, or of what is known to be missing.
pub async fn last_change(db: &mut PgConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT number FROM trades.last_change").fetch_one(db).await
}

/// Trades of `from` and later days that are new or changed since the change `after`, in the order of the changes.
pub async fn changes(db: &mut PgConnection, from: Date, after: i64) -> Result<Vec<TradeChange>, sqlx::Error> {
    changes_between(db, (from, Date::MAX), after).await
}

/// The trades of a day as they stand now.
pub async fn trades_of(db: &mut PgConnection, day: Date) -> Result<Vec<TradeChange>, sqlx::Error> {
    changes_between(db, (day, day), 0).await
}

async fn changes_between(
    db: &mut PgConnection,
    (first, last): (Date, Date),
    after: i64,
) -> Result<Vec<TradeChange>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        change_number: i64,
        id: i64,
        day: String,
        contract_id: i64,
        trade_id: String,
        side: String,
        quantity: i64,
        price: Decimal,
        standing: String,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT change_number, id, trading_day::text AS day, contract_id, trade_id, side::text, quantity, price,
                standing::text
         FROM trades.trade
         WHERE trading_day BETWEEN $1::date AND $2::date AND change_number > $3 ORDER BY change_number",
    )
    .bind(first.to_string())
    .bind(last.to_string())
    .bind(after)
    .fetch_all(db)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(TradeChange {
                number: r.change_number,
                id: r.id,
                day: r.day.parse().map_err(|_| unexpected("a date", &r.day))?,
                contract: r.contract_id,
                trade_id: r.trade_id,
                side: side(&r.side)?,
                quantity: r.quantity,
                price: r.price,
                standing: standing(&r.standing)?,
            })
        })
        .collect()
}

/// Another text means that something about the trades of `day` is different: a trade, or what is known to be missing.
pub async fn version_of(db: &mut PgConnection, day: Date) -> Result<String, sqlx::Error> {
    let last: Option<i64> =
        sqlx::query_scalar("SELECT max(change_number) FROM trades.trade WHERE trading_day = $1::date")
            .bind(day.to_string())
            .fetch_one(&mut *db)
            .await?;
    let gaps = gaps_of(db, day).await?;
    Ok(format!("{} {} {}", last.unwrap_or(0), gaps.waiting.len(), gaps.sources.join(",")))
}

/// Whether a trade of `day` stopped counting since the change `after`.
pub async fn has_replaced(db: &mut PgConnection, day: Date, after: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM trades.trade
                        WHERE trading_day = $1::date AND change_number > $2 AND standing = 'replaced')",
    )
    .bind(day.to_string())
    .bind(after)
    .fetch_one(db)
    .await
}

/// Trades with both sides among ours of which a side is new since the change `after`, up to the change `until`. With the
/// number of new trades that cannot be compared, because they have no number of the exchange.
pub async fn own_trades(
    db: &mut PgConnection,
    day: Date,
    after: i64,
    until: i64,
) -> Result<(Vec<OwnTrade>, i64), sqlx::Error> {
    // Each pair comes up once, with the later one of its sides. OFFSET 0 keeps the database at looking up one trade after
    // the other: early in a day it does not know yet how many trades the day has, and would compare each with each.
    let found: Vec<(i64, String, String, String)> = sqlx::query_as(
        "WITH new AS MATERIALIZED (
             SELECT DISTINCT contract_id, trade_number FROM trades.trade
             WHERE trading_day = $1::date AND change_number > $2 AND change_number <= $3 AND standing = 'counts'
                   AND trade_number IS NOT NULL
         )
         SELECT n.contract_id, n.trade_number, pair.buyer, pair.seller
         FROM new n CROSS JOIN LATERAL (
             SELECT b.trade_id AS buyer, s.trade_id AS seller,
                    greatest(b.change_number, s.change_number) AS later,
                    least(b.change_number, s.change_number) AS earlier
             FROM trades.trade b, trades.trade s
             WHERE b.trading_day = $1::date AND b.contract_id = n.contract_id AND b.trade_number = n.trade_number
                   AND b.side = 'buy' AND b.standing = 'counts'
                   AND s.trading_day = $1::date AND s.contract_id = n.contract_id AND s.trade_number = n.trade_number
                   AND s.side = 'sell' AND s.standing = 'counts'
             OFFSET 0
         ) pair
         WHERE pair.later > $2 AND pair.later <= $3 ORDER BY pair.later, pair.earlier",
    )
    .bind(day.to_string())
    .bind(after)
    .bind(until)
    .fetch_all(&mut *db)
    .await?;
    let without_number = sqlx::query_scalar(
        "SELECT count(*) FROM trades.trade
         WHERE trading_day = $1::date AND change_number > $2 AND change_number <= $3 AND standing = 'counts'
               AND trade_number IS NULL",
    )
    .bind(day.to_string())
    .bind(after)
    .bind(until)
    .fetch_one(db)
    .await?;
    let trade = |(contract, number, buyer, seller)| OwnTrade { contract, number, buyer, seller };
    Ok((found.into_iter().map(trade).collect(), without_number))
}

/// What is known to be missing among the trades from `from` on.
pub async fn gaps(db: &mut PgConnection, from: Date) -> Result<Gaps, sqlx::Error> {
    gaps_between(db, from, Date::MAX).await
}

/// The same of one day.
pub async fn gaps_of(db: &mut PgConnection, day: Date) -> Result<Gaps, sqlx::Error> {
    gaps_between(db, day, day).await
}

async fn gaps_between(db: &mut PgConnection, first: Date, last: Date) -> Result<Gaps, sqlx::Error> {
    let waiting: Vec<(Option<String>, String)> = sqlx::query_as(
        "SELECT s.segment, l.waits_as_trade_id
         FROM trades.left_out l JOIN trades.source_file f ON f.id = l.file_id LEFT JOIN trades.source s ON s.name = f.source
         WHERE f.trading_day BETWEEN $1::date AND $2::date AND l.waits_as_trade_id IS NOT NULL ORDER BY 2, 1",
    )
    .bind(first.to_string())
    .bind(last.to_string())
    .fetch_all(&mut *db)
    .await?;
    let line = |(segment, trade_id): (Option<String>, String)| {
        let segment = segment.map(|code| code.parse().map_err(|_| unexpected("a segment", &code))).transpose()?;
        Ok(WaitingLine { segment, trade_id })
    };
    let sources = sqlx::query_scalar(
        "SELECT name FROM trades.source
         WHERE trading_day BETWEEN $1::date AND $2::date AND problem IS NOT NULL ORDER BY name",
    )
    .bind(first.to_string())
    .bind(last.to_string())
    .fetch_all(db)
    .await?;
    Ok(Gaps { waiting: waiting.into_iter().map(line).collect::<Result<_, sqlx::Error>>()?, sources })
}

/// Keeps whether the trades of a source can be read. Core hears of it like of a changed trade.
pub async fn note_source(
    db: &PgPool,
    name: &str,
    segment: Segment,
    day: Date,
    problem: Option<&str>,
) -> Result<(), sqlx::Error> {
    let mut tx = db.begin().await?;
    let changed = sqlx::query(
        "INSERT INTO trades.source AS s (name, segment, trading_day, problem) VALUES ($1, $2, $3::date, $4)
         ON CONFLICT (name) DO UPDATE SET segment = excluded.segment, trading_day = excluded.trading_day,
             problem = excluded.problem, updated_at = now()
         WHERE (s.segment, s.trading_day, s.problem) IS DISTINCT FROM
               (excluded.segment, excluded.trading_day, excluded.problem)",
    )
    .bind(name)
    .bind(segment.code())
    .bind(day.to_string())
    .bind(problem)
    .execute(&mut *tx)
    .await?;
    if changed.rows_affected() > 0 {
        tell_core(&mut tx).await?;
    }
    tx.commit().await
}

/// Forgets every source but these.
pub async fn keep_sources(db: &PgPool, names: &[&str]) -> Result<(), sqlx::Error> {
    let mut tx = db.begin().await?;
    let gone = sqlx::query("DELETE FROM trades.source WHERE NOT name = ANY ($1)").bind(names).execute(&mut *tx).await?;
    if gone.rows_affected() > 0 {
        tell_core(&mut tx).await?;
    }
    tx.commit().await
}

async fn tell_core(db: &mut PgConnection) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE trades.last_change SET number = number + 1, updated_at = now()").execute(db).await?;
    Ok(())
}

/// A line that did not become a trade.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct LineLeftOut {
    pub source: String,
    pub file_name: String,
    pub line: i64,
    pub reason: String,
    pub text: String,
}

pub async fn left_out(db: &mut PgConnection, day: Date) -> Result<Vec<LineLeftOut>, sqlx::Error> {
    sqlx::query_as(
        "SELECT f.source, f.file_name, l.line, l.reason, l.text
         FROM trades.left_out l JOIN trades.source_file f ON f.id = l.file_id
         WHERE f.trading_day = $1::date ORDER BY f.source, f.file_name, l.line",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await
}

/// A trade that two lines report in different ways.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Disagreement {
    pub trade_number: String,
    /// The one that counts.
    pub source: String,
    pub trade_id: String,
    pub quantity: i64,
    pub price: Decimal,
    pub other_source: String,
    pub other_line: i64,
    pub other_trade_id: String,
    pub other_quantity: i64,
    pub other_price: Decimal,
}

/// Repeats that say something else than every line that counts for the same trade.
pub async fn disagreements(db: &mut PgConnection, day: Date) -> Result<Vec<Disagreement>, sqlx::Error> {
    sqlx::query_as(
        "SELECT r.trade_number, cf.source, c.trade_id, c.quantity, c.price, rf.source AS other_source,
                r.line AS other_line, r.trade_id AS other_trade_id, r.quantity AS other_quantity, r.price AS other_price
         FROM trades.trade r
         JOIN LATERAL (
             SELECT t.* FROM trades.trade t
             WHERE t.trading_day = r.trading_day AND t.contract_id = r.contract_id AND t.trade_number = r.trade_number
                   AND t.side = r.side AND t.standing = 'counts'
             ORDER BY t.trade_id = r.trade_id DESC, t.id LIMIT 1
         ) c ON (c.trade_id, c.quantity, c.price) <> (r.trade_id, r.quantity, r.price)
         JOIN trades.source_file rf ON rf.id = r.file_id
         JOIN trades.source_file cf ON cf.id = c.file_id
         WHERE r.trading_day = $1::date AND r.standing = 'repeat' ORDER BY rf.source, r.line",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await
}
