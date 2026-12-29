//! What the desk wants to hear of besides the limits.

use sqlx::Connection;

use super::{LoadError, Run, end};
use crate::adapters::folder::FoundFile;
use crate::domain::input::Input;

impl Run<'_> {
    pub(super) async fn rules(&mut self, files: &[FoundFile]) -> Result<(), LoadError> {
        let input = Input::Rules;
        let Some(file) = files.iter().find(|f| f.input.is_some_and(|(i, _)| i == input)) else { return Ok(()) };
        if let Some(list) = self.prepare(input, file, false, limits::read_rule_list).await? {
            let mut tx = self.db.begin().await?;
            let lines = list.items.concat();
            limits::store_rules(&mut tx, &lines).await?;
            let note = match lines.len() {
                0 => "none".into(),
                1 => "1 rule".into(),
                more => format!("{more} rules"),
            };
            self.report.files.push(end(tx, self.day, list, Ok((1, vec![note]))).await?);
        }
        Ok(())
    }
}
