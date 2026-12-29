//! Finds the trades with both sides among ours, while the day goes on.

use jiff::civil::Date;
use sqlx::PgPool;

use crate::adapters::database;
use crate::domain::trade::OwnTrade;

pub struct OwnTrades {
    db: PgPool,
    day: Option<Date>,
    /// The last change of a trade that was looked at.
    change: i64,
    found: Vec<OwnTrade>,
    without_number: i64,
}

impl OwnTrades {
    pub fn new(db: PgPool) -> Self {
        Self { db, day: None, change: 0, found: Vec::new(), without_number: 0 }
    }

    /// Looks at the trades of `day` that are new since the last call. Says whether others are found than before.
    pub async fn step(&mut self, day: Date) -> Result<bool, sqlx::Error> {
        let mut db = self.db.acquire().await?;
        let last = database::last_change(&mut db).await?;
        let is_other_day = self.day != Some(day);
        if !is_other_day && last == self.change {
            return Ok(false);
        }
        // a trade that is no longer in its file can have been one of them
        let starts_again = is_other_day || database::has_replaced(&mut db, day, self.change).await?;
        let after = if starts_again { 0 } else { self.change };
        let (found, without_number) = database::own_trades(&mut db, day, after, last).await?;
        let is_other = is_other_day || !found.is_empty() || (starts_again && !self.found.is_empty());
        if starts_again {
            (self.found, self.without_number) = (Vec::new(), 0);
        }
        self.found.extend(found);
        self.without_number += without_number;
        (self.day, self.change) = (Some(day), last);
        Ok(is_other)
    }

    /// In the order in which they were read.
    pub fn found(&self) -> &[OwnTrade] {
        &self.found
    }

    /// How many trades have no number of the exchange, so that nobody can tell who was on the other side.
    pub fn without_number(&self) -> i64 {
        self.without_number
    }
}
