//! What intake reads from the order systems and the broker's opening file, and everything that did not become a trade or a
//! position.

use axum::Json;
use axum::extract::State;
use jiff::Timestamp;
use jiff::civil::Date;
use platform::logging::without_pans;
use rust_decimal::Decimal;
use serde::Serialize;
use trades::{Disagreement, LineLeftOut, SourceState};

use super::{Answer, Web, newest_day};

/// More than anybody reads. A file with wrong settings leaves out all of its lines.
const MOST_LINES: i64 = 5_000;

#[derive(Serialize)]
pub struct OrderSystems {
    /// Empty when no day is loaded.
    pub day: Option<Date>,
    pub sources: Vec<Source>,
    /// The first of them, when there are very many. The sources have the whole count.
    pub left_out: Vec<LeftOut>,
    pub different: Vec<Different>,
    /// Lines of the opening file that became no position.
    pub opening: Vec<OpeningLine>,
}

#[derive(Serialize)]
pub struct Source {
    pub name: String,
    pub segment: Option<String>,
    /// Why trades of the day are missing.
    pub problem: Option<String>,
    /// Empty until there is one.
    pub file: Option<String>,
    pub lines: i64,
    pub read_at: Option<Timestamp>,
    pub trades: i64,
    pub repeats: i64,
    pub without_time: i64,
    pub last_trade_at: Option<Timestamp>,
    pub waiting: i64,
    pub left_out: i64,
}

impl Source {
    pub fn new(state: SourceState) -> Self {
        let file = state.file.as_ref();
        let count = |of: fn(&trades::FileState) -> i64| file.map_or(0, of);
        Self {
            segment: state.segment.map(|s| s.code().into()),
            problem: state.problem,
            lines: count(|f| f.lines),
            read_at: file.map(|f| f.read_at),
            trades: count(|f| f.trades),
            repeats: count(|f| f.repeats),
            without_time: count(|f| f.without_time),
            last_trade_at: file.and_then(|f| f.last_trade_at),
            waiting: count(|f| f.waiting),
            left_out: count(|f| f.left_out),
            file: state.file.map(|f| f.name),
            name: state.name,
        }
    }
}

#[derive(Serialize)]
pub struct LeftOut {
    pub source: String,
    pub file: String,
    pub line: i64,
    pub reason: String,
    /// It is tried again with the next day, because its contract is not known yet.
    pub is_waiting: bool,
    pub text: String,
}

impl LeftOut {
    pub fn new(line: LineLeftOut) -> Self {
        Self {
            source: line.source,
            file: line.file_name,
            line: line.line,
            reason: line.reason,
            is_waiting: line.is_waiting,
            // a line of a file can have anything in it
            text: without_pans(line.text),
        }
    }
}

/// One trade that two lines report in different ways: how it counts, and how the other line has it.
#[derive(Serialize)]
pub struct Different {
    pub contract: Option<String>,
    pub number: String,
    pub source: String,
    pub trade_id: String,
    pub quantity: i64,
    pub price: String,
    pub other_source: String,
    pub other_line: i64,
    pub other_trade_id: String,
    pub other_quantity: i64,
    pub other_price: String,
}

impl Different {
    pub fn new(trade: Disagreement, contract: Option<String>) -> Self {
        let text = |price: Decimal| price.normalize().to_string();
        Self {
            contract,
            number: trade.trade_number,
            source: trade.source,
            trade_id: trade.trade_id,
            quantity: trade.quantity,
            price: text(trade.price),
            other_source: trade.other_source,
            other_line: trade.other_line,
            other_trade_id: trade.other_trade_id,
            other_quantity: trade.other_quantity,
            other_price: text(trade.other_price),
        }
    }
}

#[derive(Serialize)]
pub struct OpeningLine {
    pub line: u64,
    pub client: String,
    pub contract: String,
    pub reason: String,
}

impl OpeningLine {
    pub fn new(line: positions::LeftOut) -> Self {
        let contract = without_pans(line.contract);
        Self { line: line.line, client: line.client, contract, reason: line.reason }
    }
}

pub async fn state(State(web): Web) -> Answer<OrderSystems> {
    let mut db = web.database.acquire().await?;
    let Some(day) = newest_day(&mut db).await? else {
        let (sources, left_out, different, opening) = Default::default();
        return Ok(Json(OrderSystems { day: None, sources, left_out, different, opening }));
    };
    let sources = trades::read_sources(&mut db, day).await?.into_iter().map(Source::new).collect();
    let left_out = trades::left_out(&mut db, day, Some(MOST_LINES)).await?.into_iter().map(LeftOut::new).collect();
    let different = trades::disagreements(&mut db, day).await?;
    let ids: Vec<i64> = different.iter().map(|d| d.contract_id).collect();
    let names = reference::contract_names(&mut db, &ids).await?;
    let name = |id: i64| names.get(&id).map(|n| n.identity.to_string());
    let different = different.into_iter().map(|d| (name(d.contract_id), d)).map(|(name, d)| Different::new(d, name));
    let different = different.collect();
    let opening = positions::opening_left_out(&mut db, day).await?.into_iter().map(OpeningLine::new).collect();
    Ok(Json(OrderSystems { day: Some(day), sources, left_out, different, opening }))
}
