//! The trades of a day and what went wrong with them, for people who look at it.

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::Segment;
use rust_decimal::Decimal;
use sqlx::PgConnection;

use super::database::{side, unexpected};
use crate::domain::trade::Side;

/// A trade that is new for the reader, or that no longer counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedTrade {
    pub id: i64,
    /// Of its last change. Every change has the next number.
    pub change: i64,
    pub counts: bool,
    pub source: String,
    pub contract: i64,
    /// Who traded, as the order system says it.
    pub trade_id: String,
    /// The exchange's number, if the file has it.
    pub trade_number: Option<String>,
    pub side: Side,
    pub quantity: i64,
    pub price: Decimal,
    /// `None` when the file has no time, or one that nobody can read.
    pub at: Option<Timestamp>,
}

/// The trades of a day in one contract under one ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradedUnder {
    pub trade_id: String,
    pub contract: i64,
    pub trades: i64,
    pub last_at: Option<Timestamp>,
    /// The order systems that reported them.
    pub sources: Vec<String>,
}

/// Who traded on `day`, as the order systems say it, without the IDs in `known`.
pub async fn traded_under(db: &mut PgConnection, day: Date, known: &[String]) -> Result<Vec<TradedUnder>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        trade_id: String,
        contract_id: i64,
        trades: i64,
        last: Option<i64>,
        sources: Vec<String>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT t.trade_id, t.contract_id, count(*) AS trades,
                max(extract(epoch FROM t.traded_at) * 1000000)::bigint AS last,
                array_agg(DISTINCT f.source) AS sources
         FROM trades.trade t JOIN trades.source_file f ON f.id = t.file_id
         WHERE t.trading_day = $1::date AND t.standing = 'counts'
               AND NOT EXISTS (SELECT FROM unnest($2::text[]) k (id) WHERE k.id = t.trade_id)
         GROUP BY t.trade_id, t.contract_id ORDER BY t.trade_id, t.contract_id",
    )
    .bind(day.to_string())
    .bind(known)
    .fetch_all(db)
    .await?;
    rows.into_iter()
        .map(|r| {
            let last_at = r.last.map(time).transpose()?;
            Ok(TradedUnder {
                trade_id: r.trade_id,
                contract: r.contract_id,
                trades: r.trades,
                last_at,
                sources: r.sources,
            })
        })
        .collect()
}

/// The first `most` trades of `day` that changed since the change `after`, in the order of the changes. From the start,
/// with 0, only those that count.
pub async fn read_trades(
    db: &mut PgConnection,
    day: Date,
    after: i64,
    most: i64,
) -> Result<Vec<ListedTrade>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        id: i64,
        change_number: i64,
        counts: bool,
        source: String,
        contract_id: i64,
        trade_id: String,
        trade_number: Option<String>,
        side: String,
        quantity: i64,
        price: Decimal,
        at: Option<i64>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT t.id, t.change_number, t.standing = 'counts' AS counts, f.source, t.contract_id, t.trade_id,
                t.trade_number, t.side::text, t.quantity, t.price,
                (extract(epoch FROM t.traded_at) * 1000000)::bigint AS at
         FROM trades.trade t JOIN trades.source_file f ON f.id = t.file_id
         WHERE t.trading_day = $1::date AND t.change_number > $2 AND ($2 > 0 OR t.standing = 'counts')
         ORDER BY t.change_number LIMIT $3",
    )
    .bind(day.to_string())
    .bind(after)
    .bind(most)
    .fetch_all(db)
    .await?;
    let trade = |r: Row| {
        Ok(ListedTrade {
            id: r.id,
            change: r.change_number,
            counts: r.counts,
            source: r.source,
            contract: r.contract_id,
            trade_id: r.trade_id,
            trade_number: r.trade_number,
            side: side(&r.side)?,
            quantity: r.quantity,
            price: r.price.normalize(),
            at: r.at.map(time).transpose()?,
        })
    };
    rows.into_iter().map(trade).collect()
}

/// How far the file of an order system has been read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceState {
    pub name: String,
    /// `None` when no source of the settings has the name any more.
    pub segment: Option<Segment>,
    /// Why trades of the day are missing.
    pub problem: Option<String>,
    /// `None` until the file is there.
    pub file: Option<FileState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileState {
    pub name: String,
    pub lines: i64,
    /// When something new was read last.
    pub read_at: Timestamp,
    /// Trades that count.
    pub trades: i64,
    /// Trades that count from another line already.
    pub repeats: i64,
    pub without_time: i64,
    pub last_trade_at: Option<Timestamp>,
    /// Lines whose contract is not known yet.
    pub waiting: i64,
    /// Lines that are no trade for another reason.
    pub left_out: i64,
}

/// Every source with something to say about `day`.
pub async fn read_sources(db: &mut PgConnection, day: Date) -> Result<Vec<SourceState>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        name: String,
        segment: Option<String>,
        problem: Option<String>,
        file_name: Option<String>,
        lines: i64,
        read_at: Option<i64>,
        trades: i64,
        repeats: i64,
        without_time: i64,
        last_trade_at: Option<i64>,
        waiting: i64,
        left_out: i64,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT coalesce(s.name, f.source) AS name, s.segment, s.problem, f.file_name,
                coalesce(f.read_lines, 0) AS lines, (extract(epoch FROM f.updated_at) * 1000000)::bigint AS read_at,
                t.trades, t.repeats, t.without_time, t.last_trade_at, l.waiting, l.left_out
         FROM (SELECT * FROM trades.source WHERE trading_day = $1::date) s
         FULL JOIN (SELECT * FROM trades.source_file WHERE trading_day = $1::date AND read_bytes > 0) f
              ON f.source = s.name
         CROSS JOIN LATERAL (
             SELECT count(*) FILTER (WHERE standing = 'counts') AS trades,
                    count(*) FILTER (WHERE standing = 'repeat') AS repeats,
                    count(*) FILTER (WHERE traded_at IS NULL) AS without_time,
                    (extract(epoch FROM max(traded_at)) * 1000000)::bigint AS last_trade_at
             FROM trades.trade WHERE file_id = f.id AND standing <> 'replaced') t
         CROSS JOIN LATERAL (
             SELECT count(waits_as_trade_id) AS waiting, count(*) - count(waits_as_trade_id) AS left_out
             FROM trades.left_out WHERE file_id = f.id) l
         ORDER BY 1, f.file_name",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await?;
    let source = |r: Row| {
        let segment = r.segment.map(|code| code.parse().map_err(|_| unexpected("a segment", &code))).transpose()?;
        let file = match (r.file_name, r.read_at) {
            (Some(name), Some(read_at)) => Some(FileState {
                name,
                lines: r.lines,
                read_at: time(read_at)?,
                trades: r.trades,
                repeats: r.repeats,
                without_time: r.without_time,
                last_trade_at: r.last_trade_at.map(time).transpose()?,
                waiting: r.waiting,
                left_out: r.left_out,
            }),
            _ => None,
        };
        Ok(SourceState { name: r.name, segment, problem: r.problem, file })
    };
    rows.into_iter().map(source).collect()
}

fn time(microseconds: i64) -> Result<Timestamp, sqlx::Error> {
    Timestamp::from_microsecond(microseconds).map_err(|_| unexpected("a time", &microseconds.to_string()))
}

/// A line that did not become a trade.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct LineLeftOut {
    pub source: String,
    pub file_name: String,
    pub line: i64,
    pub reason: String,
    /// It is tried again when a newer day is loaded, because its contract is not known yet.
    pub is_waiting: bool,
    pub text: String,
}

/// In the order of the files, `most` of them or all.
pub async fn left_out(db: &mut PgConnection, day: Date, most: Option<i64>) -> Result<Vec<LineLeftOut>, sqlx::Error> {
    sqlx::query_as(
        "SELECT f.source, f.file_name, l.line, l.reason, l.waits_as_trade_id IS NOT NULL AS is_waiting, l.text
         FROM trades.left_out l JOIN trades.source_file f ON f.id = l.file_id
         WHERE f.trading_day = $1::date ORDER BY f.source, f.file_name, l.line LIMIT $2",
    )
    .bind(day.to_string())
    .bind(most)
    .fetch_all(db)
    .await
}

/// A trade that two lines report in different ways.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Disagreement {
    pub contract_id: i64,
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
        "SELECT r.contract_id, r.trade_number, cf.source, c.trade_id, c.quantity, c.price, rf.source AS other_source,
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
