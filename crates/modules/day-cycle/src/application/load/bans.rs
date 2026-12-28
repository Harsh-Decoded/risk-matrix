//! Stocks that may not be bought or sold anew, and the open interest that leads to it.

use jiff::civil::Date;
use limits::{Member, ban_files};
use sqlx::Connection;

use super::{LoadError, Run, end, some_of};
use crate::adapters::folder::FoundFile;
use crate::domain::input::Input;

impl Run<'_> {
    pub(super) async fn own_bans(&mut self, files: &[FoundFile]) -> Result<(), LoadError> {
        let input = Input::OwnBans;
        let Some(file) = files.iter().find(|f| f.input.is_some_and(|(i, _)| i == input)) else { return Ok(()) };
        if let Some(list) = self.prepare(input, file, false, ban_files::own_bans).await? {
            let mut tx = self.db.begin().await?;
            let symbols = list.items.concat();
            limits::store_own_bans(&mut tx, &symbols).await?;
            self.report.files.push(end(tx, self.day, list, Ok((1, vec![name(&symbols)]))).await?);
        }
        Ok(())
    }

    /// `previous` is the trading day before.
    pub(super) async fn bans(
        &mut self,
        previous: Date,
        files: &[FoundFile],
        used: &mut Vec<String>,
    ) -> Result<(), LoadError> {
        let day = self.day;
        let input = Input::BanList;
        if let Some(file) = self.choose(input, previous, files, used)
            && let Some(list) = self.prepare(input, file, false, |bytes| ban_files::ban_list(bytes, day)).await?
        {
            let mut tx = self.db.begin().await?;
            let symbols = list.items.concat();
            limits::store_ban_list(&mut tx, day, &symbols).await?;
            self.report.files.push(end(tx, day, list, Ok((1, vec![name(&symbols)]))).await?);
        }
        let input = Input::OpenInterest;
        if let Some(file) = self.choose(input, previous, files, used)
            && let Some(list) = self.prepare(input, file, false, ban_files::market_open_interest).await?
        {
            let mut tx = self.db.begin().await?;
            limits::store_open_interest(&mut tx, previous, &list.items).await?;
            let lines = list.items.len();
            self.report.files.push(end(tx, day, list, Ok((lines, vec![]))).await?);
        }
        for member in [Member::Clearing, Member::Trading] {
            self.delta_open_interest(member, previous, files, used).await?;
        }
        Ok(())
    }

    /// Only a desk with a limit on it needs this list, so the status page says when it is missing and not the report.
    async fn delta_open_interest(
        &mut self,
        member: Member,
        previous: Date,
        files: &[FoundFile],
        used: &mut Vec<String>,
    ) -> Result<(), LoadError> {
        let input = Input::DeltaOpenInterest(member);
        if !files.iter().any(|f| f.input.is_some_and(|(i, _)| i == input)) {
            return Ok(());
        }
        let Some(file) = self.choose(input, previous, files, used) else { return Ok(()) };
        let Some((_, Some(of))) = file.input else { return Ok(()) };
        if let Some(list) = self.prepare(input, file, false, ban_files::delta_open_interest).await? {
            let mut tx = self.db.begin().await?;
            limits::store_delta_open_interest(&mut tx, of, member, &list.items).await?;
            let lines = list.items.len();
            self.report.files.push(end(tx, self.day, list, Ok((lines, vec![]))).await?);
        }
        Ok(())
    }
}

/// `2 stocks: ALPHA, BETA`
fn name(symbols: &[String]) -> String {
    match symbols.len() {
        0 => "no stock".into(),
        1 => format!("1 stock: {}", symbols[0]),
        more => format!("{more} stocks: {}", some_of(symbols)),
    }
}
