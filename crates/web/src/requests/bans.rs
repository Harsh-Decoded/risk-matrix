//! Stocks that the exchange or the desk has banned, who holds futures and options in them, and the desk's own list.

use access::{Action, Entry};
use axum::Json;
use axum::extract::State;
use kernel::Segment;
use reference::UnderlyingKind;
use rpc::live;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::holders::{self, Holder, Names};
use super::{Answer, DONE, Done, Sent, Web, newest_day};
use crate::guard::Asker;
use crate::problem::Problem;

#[derive(Serialize)]
pub struct Bans {
    /// Otherwise nobody has looked at the lists of the day yet.
    pub is_known: bool,
    pub stocks: Vec<BannedStock>,
    pub near: Vec<NearBan>,
    /// Those that the desk has banned, as they were entered. The ones above follow within seconds.
    pub own: Vec<String>,
}

#[derive(Serialize)]
pub struct BannedStock {
    pub symbol: String,
    /// Otherwise the exchange has banned it.
    pub is_own: bool,
    /// Everybody who has a position in its futures and options, as far as the user may see them.
    pub holders: Vec<BanHolder>,
}

/// Positions are counted in futures, below zero when sold.
#[derive(Serialize)]
pub struct BanHolder {
    #[serde(flatten)]
    pub holder: Holder,
    pub allowed: f64,
    pub now: f64,
    /// Zero is no violation.
    pub over: f64,
    /// From bought to sold or back, so all of it is too much.
    pub changed_side: bool,
    /// What is too much, in rupees. Empty while nobody knows a price.
    pub value: Option<Decimal>,
    /// What the clearing corporation is likely to charge.
    pub penalty: Option<Decimal>,
    /// Contracts that count with our own delta, because the exchange has none for them.
    pub estimated: i64,
    /// Contracts that are left out, because nobody has a delta for them.
    pub unknown: i64,
}

/// Not banned, but close to it.
#[derive(Serialize)]
pub struct NearBan {
    pub symbol: String,
    /// In % of the market-wide limit.
    pub share: f64,
}

impl BanHolder {
    pub fn new(of: live::BanHolder, holder: Holder) -> Self {
        Self {
            holder,
            allowed: of.allowed,
            now: of.now,
            over: of.over,
            changed_side: of.changed_side,
            value: of.value.map(holders::rupees),
            penalty: of.penalty.map(holders::rupees),
            estimated: of.estimated,
            unknown: of.unknown,
        }
    }
}

pub async fn list(State(web): Web, asker: Asker) -> Answer<Bans> {
    let mut now = web.live.bans();
    for stock in &mut now.stocks {
        stock.holders.retain(|h| asker.person.may_see(&h.who));
    }
    let mut db = web.database.acquire().await?;
    let names = Names::of(&mut db, now.stocks.iter().flat_map(|s| &s.holders).map(|h| &*h.who)).await?;
    let holder = |h: live::BanHolder| {
        let holder = names.holder(h.who.clone());
        BanHolder::new(h, holder)
    };
    let stocks = now.stocks.into_iter().map(|s| BannedStock {
        symbol: s.symbol,
        is_own: s.by_the_desk,
        holders: s.holders.into_iter().map(holder).collect(),
    });
    let near = now.near.into_iter().map(|n| NearBan { symbol: n.symbol, share: n.share });
    Ok(Json(Bans {
        is_known: now.known,
        stocks: stocks.collect(),
        near: near.collect(),
        own: limits::read_own_bans(&mut db).await?,
    }))
}

#[derive(Deserialize)]
pub struct OwnBan {
    symbol: String,
    /// Otherwise the desk's ban ends.
    is_banned: bool,
}

pub async fn change_own(State(web): Web, asker: Asker, Sent(change): Sent<OwnBan>) -> Answer<Done> {
    let symbol = change.symbol.trim().to_uppercase();
    let mut tx = web.database.begin().await?;
    let is_done = if change.is_banned {
        let day = newest_day(&mut tx).await?.unwrap_or_else(|| kernel::ist::now().date());
        let traded = reference::traded_underlyings(&mut tx, day).await?;
        let is_it = |u: &reference::TradedUnderlying| {
            u.symbol == symbol && u.kind == UnderlyingKind::Share && u.segments.contains(&Segment::NseFo)
        };
        if !traded.iter().any(is_it) {
            let reason = "NSE has no futures and options in this stock, so there is nothing to ban.";
            return Err(Problem::unusable_field("symbol", reason));
        }
        limits::save_own_ban(&mut tx, &symbol).await?
    } else {
        limits::remove_own_ban(&mut tx, &symbol).await?
    };
    if !is_done {
        return Err(Problem::changed_meanwhile());
    }
    let action = if change.is_banned { Action::StockBanned } else { Action::StockBanRemoved };
    access::record(&mut tx, &asker.doer, Entry::new(action, symbol)).await?;
    tx.commit().await?;
    Ok(DONE)
}
