//! Closed days in PostgreSQL.

use jiff::civil::Date;
use kernel::Segment;
use rust_decimal::Decimal;
use sqlx::{Connection, PgConnection};

use crate::domain::closing::{ClosedClient, ClosedPosition, ClosedSegment, Gains};

/// What the stored closing of a segment was made from. `None` when the day is not closed.
pub async fn made_from(db: &mut PgConnection, day: Date, segment: Segment) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT made_from FROM positions.closing WHERE trading_day = $1::date AND segment = $2")
        .bind(day.to_string())
        .bind(segment.code())
        .fetch_optional(db)
        .await
}

/// Takes the place of what was stored for this segment and day before.
pub async fn store(
    db: &mut PgConnection,
    day: Date,
    segment: Segment,
    made_from: &str,
    closed: &ClosedSegment,
) -> Result<(), sqlx::Error> {
    let mut tx = db.begin().await?;
    let day = day.to_string();
    sqlx::query("DELETE FROM positions.closing WHERE trading_day = $1::date AND segment = $2")
        .bind(&day)
        .bind(segment.code())
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO positions.closing (trading_day, segment, made_from) VALUES ($1::date, $2, $3)")
        .bind(&day)
        .bind(segment.code())
        .bind(made_from)
        .execute(&mut *tx)
        .await?;
    let lines = &closed.positions;
    let gains = |of: fn(&Gains) -> Decimal| lines.iter().map(|l| l.gains.as_ref().map(of)).collect::<Vec<_>>();
    sqlx::query(
        "INSERT INTO positions.closing_line
             (trading_day, segment, client, contract_id, quantity, bought, sold, paid, price, day_mtm, trades_mtm,
              month_mtm)
         SELECT $1::date, $2, n.*
         FROM unnest($3::text[], $4::bigint[], $5::bigint[], $6::bigint[], $7::bigint[], $8::numeric[], $9::numeric[],
                     $10::numeric[], $11::numeric[], $12::numeric[]) n",
    )
    .bind(&day)
    .bind(segment.code())
    .bind(lines.iter().map(|l| l.client.as_str()).collect::<Vec<_>>())
    .bind(lines.iter().map(|l| l.contract).collect::<Vec<_>>())
    .bind(lines.iter().map(|l| l.quantity).collect::<Vec<_>>())
    .bind(lines.iter().map(|l| l.bought).collect::<Vec<_>>())
    .bind(lines.iter().map(|l| l.sold).collect::<Vec<_>>())
    .bind(lines.iter().map(|l| l.paid).collect::<Vec<_>>())
    .bind(lines.iter().map(|l| l.price).collect::<Vec<_>>())
    .bind(gains(|g| g.day))
    .bind(gains(|g| g.trades))
    .bind(gains(|g| g.month))
    .execute(&mut *tx)
    .await?;
    let clients = &closed.clients;
    sqlx::query(
        "INSERT INTO positions.client_day (trading_day, segment, client, day_mtm, trades_mtm, month_mtm, is_complete)
         SELECT $1::date, $2, n.* FROM unnest($3::text[], $4::numeric[], $5::numeric[], $6::numeric[], $7::bool[]) n",
    )
    .bind(&day)
    .bind(segment.code())
    .bind(clients.iter().map(|c| c.client.as_str()).collect::<Vec<_>>())
    .bind(clients.iter().map(|c| c.gains.day).collect::<Vec<_>>())
    .bind(clients.iter().map(|c| c.gains.trades).collect::<Vec<_>>())
    .bind(clients.iter().map(|c| c.gains.month).collect::<Vec<_>>())
    .bind(clients.iter().map(|c| c.is_complete).collect::<Vec<_>>())
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// Nothing of the closing has changed, although something that it was made from is newer.
pub async fn confirm(db: &mut PgConnection, day: Date, segment: Segment, made_from: &str) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE positions.closing SET made_from = $3 WHERE trading_day = $1::date AND segment = $2")
        .bind(day.to_string())
        .bind(segment.code())
        .bind(made_from)
        .execute(db)
        .await?;
    Ok(())
}

/// What `store` has kept.
pub async fn read(db: &mut PgConnection, day: Date, segment: Segment) -> Result<ClosedSegment, sqlx::Error> {
    let positions = closed_positions(db, day, None).await?;
    let clients = client_days(db, (day, day), None).await?;
    Ok(ClosedSegment {
        positions: positions.into_iter().filter(|(of, _)| *of == segment).map(|(_, position)| position).collect(),
        clients: clients.into_iter().filter(|of| of.segment == segment).map(|of| of.result).collect(),
    })
}

/// The newest day of which at least one segment is closed.
pub async fn newest_closed(db: &mut PgConnection) -> Result<Option<Date>, sqlx::Error> {
    let day: Option<String> =
        sqlx::query_scalar("SELECT max(trading_day)::text FROM positions.closing").fetch_one(db).await?;
    day.as_deref().map(date).transpose()
}

/// The first day that was ever closed. What was before it is not known here.
pub async fn oldest_closed(db: &mut PgConnection) -> Result<Option<Date>, sqlx::Error> {
    let day: Option<String> =
        sqlx::query_scalar("SELECT min(trading_day)::text FROM positions.closing").fetch_one(db).await?;
    day.as_deref().map(date).transpose()
}

/// The segments of a day that are closed.
pub async fn closed_segments(db: &mut PgConnection, day: Date) -> Result<Vec<Segment>, sqlx::Error> {
    let codes: Vec<String> = sqlx::query_scalar("SELECT segment FROM positions.closing WHERE trading_day = $1::date")
        .bind(day.to_string())
        .fetch_all(db)
        .await?;
    let mut out = codes.iter().map(|code| segment(code)).collect::<Result<Vec<_>, _>>()?;
    out.sort_by_key(|segment| Segment::ALL.iter().position(|s| s == segment));
    Ok(out)
}

/// What a client gained on a day in one segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientDay {
    pub day: Date,
    pub segment: Segment,
    pub result: ClosedClient,
}

/// The results from `first` to `last`, of these clients or of everybody, by day, client and segment.
pub async fn client_days(
    db: &mut PgConnection,
    (first, last): (Date, Date),
    clients: Option<&[String]>,
) -> Result<Vec<ClientDay>, sqlx::Error> {
    type Row = (String, String, String, Decimal, Decimal, Decimal, bool);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT trading_day::text, segment, client, day_mtm, trades_mtm, month_mtm, is_complete
         FROM positions.client_day
         WHERE trading_day BETWEEN $1::date AND $2::date AND ($3::text[] IS NULL OR client = ANY($3))
         ORDER BY trading_day, client COLLATE \"C\", segment",
    )
    .bind(first.to_string())
    .bind(last.to_string())
    .bind(clients)
    .fetch_all(db)
    .await?;
    rows.into_iter()
        .map(|(day, code, client, of_day, trades, month, is_complete)| {
            let gains = Gains { day: of_day, trades, month };
            let result = ClosedClient { client, gains, is_complete };
            Ok(ClientDay { day: date(&day)?, segment: segment(&code)?, result })
        })
        .collect()
}

/// How many results `client_days` would find.
pub async fn count_client_days(
    db: &mut PgConnection,
    (first, last): (Date, Date),
    clients: Option<&[String]>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM positions.client_day
         WHERE trading_day BETWEEN $1::date AND $2::date AND ($3::text[] IS NULL OR client = ANY($3))",
    )
    .bind(first.to_string())
    .bind(last.to_string())
    .bind(clients)
    .fetch_one(db)
    .await
}

/// What a client gained on a day in all segments that are closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientTotal {
    pub day: Date,
    pub client: String,
    pub mtm: Decimal,
    /// The part of it from the trades of the day.
    pub trades: Decimal,
    pub is_complete: bool,
}

/// By client and day, of these clients or of everybody.
pub async fn client_totals(
    db: &mut PgConnection,
    (first, last): (Date, Date),
    clients: Option<&[String]>,
) -> Result<Vec<ClientTotal>, sqlx::Error> {
    let rows: Vec<(String, String, Decimal, Decimal, bool)> = sqlx::query_as(
        "SELECT trading_day::text, client, sum(day_mtm), sum(trades_mtm), bool_and(is_complete)
         FROM positions.client_day
         WHERE trading_day BETWEEN $1::date AND $2::date AND ($3::text[] IS NULL OR client = ANY($3))
         GROUP BY client, trading_day ORDER BY client, trading_day",
    )
    .bind(first.to_string())
    .bind(last.to_string())
    .bind(clients)
    .fetch_all(db)
    .await?;
    let total = |(day, client, mtm, trades, is_complete): (String, _, _, _, _)| {
        Ok(ClientTotal { day: date(&day)?, client, mtm, trades, is_complete })
    };
    rows.into_iter().map(total).collect()
}

/// What everybody gained on a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayTotal {
    pub day: Date,
    /// Those that are closed.
    pub segments: Vec<Segment>,
    pub mtm: Decimal,
    pub is_complete: bool,
}

/// The closed days from `first` to `last` in order, of these clients or of everybody.
pub async fn day_totals(
    db: &mut PgConnection,
    (first, last): (Date, Date),
    clients: Option<&[String]>,
) -> Result<Vec<DayTotal>, sqlx::Error> {
    let rows: Vec<(String, Vec<String>, Decimal, bool)> = sqlx::query_as(
        "SELECT c.trading_day::text, array_agg(DISTINCT c.segment), coalesce(sum(d.day_mtm), 0),
                coalesce(bool_and(d.is_complete), true)
         FROM positions.closing c
         LEFT JOIN positions.client_day d
             ON d.trading_day = c.trading_day AND d.segment = c.segment AND ($3::text[] IS NULL OR d.client = ANY($3))
         WHERE c.trading_day BETWEEN $1::date AND $2::date
         GROUP BY c.trading_day
         ORDER BY c.trading_day",
    )
    .bind(first.to_string())
    .bind(last.to_string())
    .bind(clients)
    .fetch_all(db)
    .await?;
    rows.into_iter()
        .map(|(day, codes, mtm, is_complete)| {
            let segments = codes.iter().map(|code| segment(code)).collect::<Result<_, _>>()?;
            Ok(DayTotal { day: date(&day)?, segments, mtm, is_complete })
        })
        .collect()
}

/// What was held at the end of a day, by these clients or by everybody, by client and contract.
pub async fn closed_positions(
    db: &mut PgConnection,
    day: Date,
    clients: Option<&[String]>,
) -> Result<Vec<(Segment, ClosedPosition)>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        segment: String,
        client: String,
        contract_id: i64,
        quantity: i64,
        bought: i64,
        sold: i64,
        paid: Decimal,
        price: Option<Decimal>,
        day_mtm: Option<Decimal>,
        trades_mtm: Option<Decimal>,
        month_mtm: Option<Decimal>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT segment, client, contract_id, quantity, bought, sold, paid, price, day_mtm, trades_mtm, month_mtm
         FROM positions.closing_line
         WHERE trading_day = $1::date AND ($2::text[] IS NULL OR client = ANY($2))
         ORDER BY client COLLATE \"C\", contract_id",
    )
    .bind(day.to_string())
    .bind(clients)
    .fetch_all(db)
    .await?;
    rows.into_iter()
        .map(|r| {
            let gains = match (r.day_mtm, r.trades_mtm, r.month_mtm) {
                (Some(day), Some(trades), Some(month)) => Some(Gains { day, trades, month }),
                _ => None,
            };
            let position = ClosedPosition {
                client: r.client,
                contract: r.contract_id,
                quantity: r.quantity,
                bought: r.bought,
                sold: r.sold,
                paid: r.paid,
                price: r.price,
                gains,
            };
            Ok((segment(&r.segment)?, position))
        })
        .collect()
}

fn segment(code: &str) -> Result<Segment, sqlx::Error> {
    code.parse().map_err(|e| sqlx::Error::Decode(Box::new(e)))
}

fn date(text: &str) -> Result<Date, sqlx::Error> {
    text.parse().map_err(|_| sqlx::Error::Decode("a date of the database cannot be read".into()))
}
