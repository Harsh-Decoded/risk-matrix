//! How large positions in the options of an index may be, and the volatilities that they are counted with.

use jiff::civil::Date;
use kernel::Segment;
use limits::index_files;
use sqlx::Connection;

use super::{LoadError, Run, end, newest};
use crate::adapters::folder::FoundFile;
use crate::adapters::journal;
use crate::domain::input::Input;

impl Run<'_> {
    pub(super) async fn index_limits(&mut self, files: &[FoundFile]) -> Result<(), LoadError> {
        let input = Input::IndexLimits;
        let Some(file) = newest(files, input) else { return Ok(()) };
        if let Some(list) = self.prepare(input, file, false, index_files::index_limits).await? {
            let mut tx = self.db.begin().await?;
            let lines = list.items.concat();
            limits::store_index_limits(&mut tx, &lines).await?;
            let note = match lines.len() {
                0 => "none, so those of the exchanges count".into(),
                1 => "1 line".into(),
                more => format!("{more} lines"),
            };
            self.report.files.push(end(tx, self.day, list, Ok((1, vec![note]))).await?);
        }
        Ok(())
    }

    /// `previous` is the trading day before. The file has every underlying, and nothing needs those that are no index.
    pub(super) async fn volatility(
        &mut self,
        previous: Date,
        files: &[FoundFile],
        used: &mut Vec<String>,
    ) -> Result<(), LoadError> {
        let input = Input::Volatility;
        let Some(file) = self.choose(input, previous, files, used) else { return Ok(()) };
        // an index that only today's contracts have named can be in it too
        let again = journal::contracts_came_after(self.db, input, self.day, &Segment::ALL).await?;
        if let Some(mut list) = self.prepare(input, file, again, index_files::volatility).await? {
            let mut tx = self.db.begin().await?;
            let indices = reference::index_symbols(&mut tx).await?;
            list.items.retain(|(symbol, _)| indices.contains(symbol));
            limits::store_volatility(&mut tx, previous, &list.items).await?;
            let lines = list.items.len();
            self.report.files.push(end(tx, self.day, list, Ok((lines, vec![]))).await?);
        }
        Ok(())
    }
}
