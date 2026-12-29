//! Contracts and their versions.

use std::collections::{BTreeMap, HashMap, HashSet};

use jiff::civil::Date;
use kernel::{Exchange, Segment};
use rust_decimal::Decimal;
use sqlx::PgConnection;

use super::codes::Code;
use super::contract_changes::delete_changes;
use super::days::set_state;
use super::{StoreError, to_date, unexpected};
use crate::domain::changes::{Changes, Known, compare};
use crate::domain::contract::{ContractLine, Identity, Side, Terms, UnderlyingKind};
use crate::domain::snapshot::{DayState, in_words};
use crate::domain::underlyings::{Place, Underlying, Underlyings};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContractsStored {
    pub new: usize,
    /// Known contracts whose token, name, lot, multiplier or tick changed, or that are back in the file.
    pub changed: usize,
    /// Contracts that were in the last file and are not in this one.
    pub ended: usize,
}

/// A stored contract, with the underlying it has now.
pub(super) struct Stored {
    pub known: Vec<Known>,
    underlying: HashMap<i64, i64>,
}

#[derive(sqlx::FromRow)]
pub(super) struct ContractRow {
    pub id: i64,
    pub kind: String,
    pub underlying_id: i64,
    pub symbol: String,
    pub series: Option<String>,
    pub expiry: Option<String>,
    pub strike: Option<Decimal>,
    pub side: Option<String>,
}

impl ContractRow {
    pub fn identity(&mut self) -> Result<Identity, sqlx::Error> {
        let symbol = std::mem::take(&mut self.symbol);
        let expiry = self.expiry.as_deref().map(to_date).transpose()?;
        let side = self.side.as_deref().map(Side::from_code).transpose()?;
        match (self.kind.as_str(), expiry, self.strike, side) {
            ("cash", None, None, None) => Ok(Identity::Cash { symbol, series: self.series.take() }),
            ("future", Some(expiry), None, None) => Ok(Identity::Future { symbol, expiry }),
            ("option", Some(expiry), Some(strike), Some(side)) => Ok(Identity::Option { symbol, expiry, strike, side }),
            _ => Err(unexpected("a contract", &self.kind)),
        }
    }
}

/// The symbols of all indices that have futures or options.
pub async fn index_symbols(db: &mut PgConnection) -> Result<HashSet<String>, sqlx::Error> {
    let symbols: Vec<String> =
        sqlx::query_scalar("SELECT symbol FROM reference.underlying WHERE kind = 'index'").fetch_all(db).await?;
    Ok(symbols.into_iter().collect())
}

/// Stores the contracts of `date`. Loading the same day again replaces what it was given before.
pub async fn store_contracts(
    db: &mut PgConnection,
    segment: Segment,
    date: Date,
    lines: &[ContractLine],
) -> Result<ContractsStored, StoreError> {
    let day_before = undo_day(db, segment, date).await?;
    let stored = read_known(db, segment, date).await?;
    let changes = compare(&stored.known, lines);
    let underlying = store_underlyings(db, segment, lines, &stored, &changes).await?;

    let new_ids = next_ids(db, "reference.contract", changes.new.len()).await?;
    let new: Vec<(i64, usize)> = new_ids.into_iter().zip(changes.new.iter().copied()).collect();
    insert_contracts(db, segment, lines, &new, &underlying).await?;
    update_contracts(db, lines, &stored, &changes, &underlying).await?;
    keep_former_symbols(db, segment, lines, &stored, &changes).await?;

    let (first_versions, changed) = (new.len(), changes.kept.iter().filter(|k| k.new_terms));
    let versions: Vec<(i64, usize)> = new.into_iter().chain(changed.map(|k| (k.id, k.line))).collect();
    let unchanged: HashSet<i64> = changes.kept.iter().filter(|k| !k.new_terms).map(|k| k.id).collect();
    let closed = close_versions(db, segment, day_before, &unchanged).await?;
    insert_versions(db, segment, date, lines, &versions).await?;
    set_state(db, segment, date, DayState::ReadyWithGaps).await?;

    let in_file: HashSet<i64> = versions.iter().map(|(id, _)| *id).collect();
    Ok(ContractsStored {
        new: first_versions,
        changed: versions.len() - first_versions,
        ended: closed.iter().filter(|id| !in_file.contains(id)).count(),
    })
}

/// Puts the versions back as they were before `date` was loaded, and returns the loaded day before it.
pub(super) async fn undo_day(db: &mut PgConnection, segment: Segment, date: Date) -> Result<Option<Date>, StoreError> {
    let (before, after): (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT (max(date) FILTER (WHERE date < $2::date))::text, (max(date) FILTER (WHERE date > $2::date))::text
         FROM reference.trading_day
         WHERE segment = $1::reference.segment AND state IN ('ready', 'ready_with_gaps')",
    )
    .bind(segment.code())
    .bind(date.to_string())
    .fetch_one(&mut *db)
    .await?;
    if let Some(after) = after {
        return Err(StoreError::LaterDayLoaded(in_words(to_date(&after)?)));
    }
    delete_changes(db, segment, date).await?;
    sqlx::query(
        "DELETE FROM reference.contract_version WHERE segment = $1::reference.segment AND first_day = $2::date",
    )
    .bind(segment.code())
    .bind(date.to_string())
    .execute(&mut *db)
    .await?;
    sqlx::query(
        "UPDATE reference.contract_version SET last_day = NULL, updated_at = now()
         WHERE segment = $1::reference.segment AND last_day = $2::date",
    )
    .bind(segment.code())
    .bind(&before)
    .execute(&mut *db)
    .await?;
    Ok(before.as_deref().map(to_date).transpose()?)
}

/// Every contract of the segment that can still trade on `date`.
pub(super) async fn read_known(db: &mut PgConnection, segment: Segment, date: Date) -> Result<Stored, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        contract: ContractRow,
        isin: Option<String>,
        token: Option<i64>,
        name: Option<String>,
        lot_size: Option<i64>,
        multiplier: Option<Decimal>,
        tick_size: Option<Decimal>,
        units: Option<Decimal>,
        asset_code: Option<String>,
        listed: bool,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT c.id, c.kind::text, c.underlying_id, c.symbol, c.series, c.expiry::text, c.strike, c.side::text, u.isin,
                v.token, v.name, v.lot_size, v.multiplier, v.tick_size, v.units, v.asset_code,
                v.token IS NOT NULL AND v.last_day IS NULL AS listed
         FROM reference.contract c
         JOIN reference.underlying u ON u.id = c.underlying_id
         LEFT JOIN LATERAL (
             SELECT * FROM reference.contract_version l WHERE l.contract_id = c.id ORDER BY l.first_day DESC LIMIT 1
         ) v ON true
         WHERE c.segment = $1::reference.segment AND (c.expiry IS NULL OR c.expiry >= $2::date)",
    )
    .bind(segment.code())
    .bind(date.to_string())
    .fetch_all(db)
    .await?;
    let mut out = Stored { known: Vec::with_capacity(rows.len()), underlying: HashMap::with_capacity(rows.len()) };
    for mut row in rows {
        let terms = match (row.token, row.lot_size, row.multiplier, row.units) {
            (Some(token), Some(lot_size), Some(multiplier), Some(units)) => {
                let (name, tick_size, asset_code) = (row.name, row.tick_size, row.asset_code);
                Some(Terms { token, name, lot_size, multiplier, tick_size, units, asset_code })
            }
            _ => None,
        };
        let id = row.contract.id;
        out.underlying.insert(id, row.contract.underlying_id);
        out.known.push(Known { id, identity: row.contract.identity()?, isin: row.isin, terms, listed: row.listed });
    }
    Ok(out)
}

/// Finds or creates the underlying of every line, and returns its id for each.
async fn store_underlyings(
    db: &mut PgConnection,
    segment: Segment,
    lines: &[ContractLine],
    stored: &Stored,
    changes: &Changes,
) -> Result<Vec<i64>, StoreError> {
    let shares = match segment.exchange() {
        Exchange::Nse => Some(Segment::NseCash),
        Exchange::Bse => Some(Segment::BseCash),
        Exchange::Mcx => None,
    };
    let share_tokens: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT v.token, c.underlying_id
         FROM reference.contract_version v JOIN reference.contract c ON c.id = v.contract_id
         WHERE v.segment = $1::reference.segment AND v.last_day IS NULL",
    )
    .bind(shares.map(Segment::code))
    .fetch_all(&mut *db)
    .await?;
    let names_shares = segment.exchange() == Exchange::Nse;
    let mut book = Underlyings::new(read_underlyings(db).await?, share_tokens, names_shares);

    let mut current: Vec<Option<i64>> = vec![None; lines.len()];
    for kept in &changes.kept {
        current[kept.line] = stored.underlying.get(&kept.id).copied();
    }
    let places: Vec<Place> = lines.iter().zip(current).map(|(l, now)| book.find(&l.underlying, now)).collect();

    let (ids, changed): (Vec<i64>, Vec<&Underlying>) = book.changed().unzip();
    sqlx::query(
        "UPDATE reference.underlying u SET symbol = n.symbol, isin = n.isin, updated_at = now()
         FROM unnest($1::bigint[], $2::text[], $3::text[]) n (id, symbol, isin) WHERE u.id = n.id",
    )
    .bind(ids)
    .bind(changed.iter().map(|u| u.symbol.as_str()).collect::<Vec<_>>())
    .bind(changed.iter().map(|u| u.isin.as_deref()).collect::<Vec<_>>())
    .execute(&mut *db)
    .await?;

    let ids = next_ids(db, "reference.underlying", book.count_new()).await?;
    let (ids, new): (Vec<i64>, Vec<&Underlying>) = book.number_new(ids).into_iter().unzip();
    sqlx::query(
        "INSERT INTO reference.underlying (id, kind, symbol, isin)
         SELECT * FROM unnest($1::bigint[], $2::text[]::reference.underlying_kind[], $3::text[], $4::text[])",
    )
    .bind(ids)
    .bind(new.iter().map(|u| u.kind.code()).collect::<Vec<_>>())
    .bind(new.iter().map(|u| u.symbol.as_str()).collect::<Vec<_>>())
    .bind(new.iter().map(|u| u.isin.as_deref()).collect::<Vec<_>>())
    .execute(&mut *db)
    .await?;
    Ok(places.into_iter().map(|p| book.id(p).expect("every underlying has its id by now")).collect())
}

pub(super) async fn read_underlyings(db: &mut PgConnection) -> Result<Vec<(i64, Underlying)>, sqlx::Error> {
    let rows: Vec<(i64, String, String, Option<String>)> =
        sqlx::query_as("SELECT id, kind::text, symbol, isin FROM reference.underlying").fetch_all(db).await?;
    rows.into_iter()
        .map(|(id, kind, symbol, isin)| Ok((id, Underlying { kind: UnderlyingKind::from_code(&kind)?, symbol, isin })))
        .collect()
}

/// Numbers from the sequence of the table's id, which gives none twice, not even after a load that failed.
async fn next_ids(db: &mut PgConnection, table: &str, count: usize) -> Result<Vec<i64>, sqlx::Error> {
    sqlx::query_scalar("SELECT nextval(pg_get_serial_sequence($1, 'id')) FROM generate_series(1, $2::bigint)")
        .bind(table)
        .bind(i64::try_from(count).unwrap_or(i64::MAX))
        .fetch_all(db)
        .await
}

async fn insert_contracts(
    db: &mut PgConnection,
    segment: Segment,
    lines: &[ContractLine],
    new: &[(i64, usize)],
    underlying: &[i64],
) -> Result<(), sqlx::Error> {
    let identities = || new.iter().map(|(_, line)| &lines[*line].identity);
    let option = |i: &Identity| match i {
        Identity::Option { strike, side, .. } => Some((*strike, side.code())),
        _ => None,
    };
    let kind = |i: &Identity| match i {
        Identity::Cash { .. } => "cash",
        Identity::Future { .. } => "future",
        Identity::Option { .. } => "option",
    };
    sqlx::query(
        "INSERT INTO reference.contract (segment, id, kind, underlying_id, symbol, series, expiry, strike, side)
         SELECT $1::reference.segment, n.* FROM unnest($2::bigint[], $3::text[]::reference.contract_kind[],
             $4::bigint[], $5::text[], $6::text[], $7::text[]::date[], $8::numeric[],
             $9::text[]::reference.option_side[]) n",
    )
    .bind(segment.code())
    .bind(new.iter().map(|(id, _)| *id).collect::<Vec<_>>())
    .bind(identities().map(kind).collect::<Vec<_>>())
    .bind(new.iter().map(|(_, line)| underlying[*line]).collect::<Vec<_>>())
    .bind(identities().map(Identity::symbol).collect::<Vec<_>>())
    .bind(identities().map(Identity::series).collect::<Vec<_>>())
    .bind(identities().map(|i| i.expiry().map(|e| e.to_string())).collect::<Vec<_>>())
    .bind(identities().map(|i| option(i).map(|o| o.0)).collect::<Vec<_>>())
    .bind(identities().map(|i| option(i).map(|o| o.1)).collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(())
}

/// A share can get a new name, and a future can turn out to belong to a share that was not known before.
async fn update_contracts(
    db: &mut PgConnection,
    lines: &[ContractLine],
    stored: &Stored,
    changes: &Changes,
    underlying: &[i64],
) -> Result<(), sqlx::Error> {
    let identity_now: HashMap<i64, &Identity> = stored.known.iter().map(|k| (k.id, &k.identity)).collect();
    let changed: Vec<(i64, usize)> = changes
        .kept
        .iter()
        .map(|k| (k.id, k.line))
        .filter(|(id, line)| {
            identity_now.get(id) != Some(&&lines[*line].identity)
                || stored.underlying.get(id) != Some(&underlying[*line])
        })
        .collect();
    sqlx::query(
        "UPDATE reference.contract c
         SET symbol = n.symbol, series = n.series, underlying_id = n.underlying_id, updated_at = now()
         FROM unnest($1::bigint[], $2::text[], $3::text[], $4::bigint[]) n (id, symbol, series, underlying_id)
         WHERE c.id = n.id",
    )
    .bind(changed.iter().map(|(id, _)| *id).collect::<Vec<_>>())
    .bind(changed.iter().map(|(_, line)| lines[*line].identity.symbol()).collect::<Vec<_>>())
    .bind(changed.iter().map(|(_, line)| lines[*line].identity.series()).collect::<Vec<_>>())
    .bind(changed.iter().map(|(_, line)| underlying[*line]).collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(())
}

/// The futures and options of the exchange carry the symbol of the share, so its old one is kept for both segments.
async fn keep_former_symbols(
    db: &mut PgConnection,
    segment: Segment,
    lines: &[ContractLine],
    stored: &Stored,
    changes: &Changes,
) -> Result<(), sqlx::Error> {
    let segments = match segment {
        Segment::NseCash => [segment, Segment::NseFo],
        Segment::BseCash => [segment, Segment::BseFo],
        _ => return Ok(()),
    };
    let symbols: HashMap<i64, &str> = stored.known.iter().map(|k| (k.id, k.identity.symbol())).collect();
    let renamed: BTreeMap<&str, i64> = changes
        .kept
        .iter()
        .filter_map(|k| Some((*symbols.get(&k.id)?, k)))
        .filter(|(before, k)| *before != lines[k.line].identity.symbol())
        .map(|(before, k)| (before, k.id))
        .collect();
    sqlx::query(
        "INSERT INTO reference.former_symbol (segment, symbol, contract_id)
         SELECT s.segment, n.* FROM unnest($1::text[]::reference.segment[]) s (segment),
                                    unnest($2::text[], $3::bigint[]) n
         ON CONFLICT (segment, symbol) DO UPDATE SET contract_id = excluded.contract_id, updated_at = now()",
    )
    .bind(segments.map(Segment::code))
    .bind(renamed.keys().copied().collect::<Vec<_>>())
    .bind(renamed.values().copied().collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(())
}

/// Ends every open version but the unchanged ones with the last loaded day, and returns their contracts.
async fn close_versions(
    db: &mut PgConnection,
    segment: Segment,
    day_before: Option<Date>,
    unchanged: &HashSet<i64>,
) -> Result<Vec<i64>, sqlx::Error> {
    let open: Vec<i64> = sqlx::query_scalar(
        "SELECT contract_id FROM reference.contract_version
         WHERE segment = $1::reference.segment AND last_day IS NULL",
    )
    .bind(segment.code())
    .fetch_all(&mut *db)
    .await?;
    let ended: Vec<i64> = open.into_iter().filter(|id| !unchanged.contains(id)).collect();
    sqlx::query(
        "UPDATE reference.contract_version v SET last_day = $1::date, updated_at = now()
         FROM unnest($2::bigint[]) n (id) WHERE v.contract_id = n.id AND v.last_day IS NULL",
    )
    .bind(day_before.map(|d| d.to_string()))
    .bind(&ended)
    .execute(db)
    .await?;
    Ok(ended)
}

async fn insert_versions(
    db: &mut PgConnection,
    segment: Segment,
    date: Date,
    lines: &[ContractLine],
    versions: &[(i64, usize)],
) -> Result<(), sqlx::Error> {
    let terms = || versions.iter().map(|(_, line)| &lines[*line].terms);
    sqlx::query(
        "INSERT INTO reference.contract_version
             (segment, first_day, contract_id, token, name, lot_size, multiplier, tick_size, units, asset_code)
         SELECT $1::reference.segment, $2::date, n.*
         FROM unnest($3::bigint[], $4::bigint[], $5::text[], $6::bigint[], $7::numeric[], $8::numeric[],
                     $9::numeric[], $10::text[]) n",
    )
    .bind(segment.code())
    .bind(date.to_string())
    .bind(versions.iter().map(|(id, _)| *id).collect::<Vec<_>>())
    .bind(terms().map(|t| t.token).collect::<Vec<_>>())
    .bind(terms().map(|t| t.name.as_deref()).collect::<Vec<_>>())
    .bind(terms().map(|t| t.lot_size).collect::<Vec<_>>())
    .bind(terms().map(|t| t.multiplier).collect::<Vec<_>>())
    .bind(terms().map(|t| t.tick_size).collect::<Vec<_>>())
    .bind(terms().map(|t| t.units).collect::<Vec<_>>())
    .bind(terms().map(|t| t.asset_code.as_deref()).collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(())
}
