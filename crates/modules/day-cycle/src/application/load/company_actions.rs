//! What companies did with their shares, and what became of the futures and options on them.

use jiff::civil::Date;
use kernel::Segment;
use reference::{Overnight, StoreError, files, in_words};
use sqlx::Connection;

use super::{LoadError, Run, end};
use crate::adapters::folder::FoundFile;
use crate::domain::input::Input;

impl Run<'_> {
    /// Several lists can lie there, each for its own time. Where two have the same day, the newer one counts.
    pub(super) async fn company_actions(&mut self, files: &[FoundFile]) -> Result<(), LoadError> {
        let input = Input::CompanyActions;
        let mut mine: Vec<_> = files.iter().filter(|f| f.input.is_some_and(|(i, _)| i == input)).collect();
        mine.sort_by_key(|f| f.modified);
        for file in mine {
            let Some(list) = self.prepare(input, file, false, files::company_actions::company_actions).await? else {
                continue;
            };
            let mut tx = self.db.begin().await?;
            let stored = reference::store_company_actions(&mut tx, &list.items).await;
            let stored = stored
                .map(|matter| (list.items.len(), vec![format!("{matter} of them can change a price or a quantity")]));
            self.report.files.push(end(tx, self.day, list, stored).await?);
            self.actions_are_new = true;
        }
        Ok(())
    }

    /// What nobody could work out for the day, or cannot know. `previous` is the trading day before.
    pub(super) async fn look_at_actions(&mut self, previous: Date) -> Result<(), LoadError> {
        if reference::company_actions_reach(self.db).await?.is_none_or(|last| last < self.day) {
            let day = in_words(self.day);
            self.report.warnings.push(format!(
                "no list of company actions reaches {day}, so nobody knows whether a share is split or gives a bonus"
            ));
        }
        for of in reference::company_actions(self.db, previous, self.day).await? {
            if of.action.meaning().is_unclear {
                let (symbol, purpose) = (of.action.symbol, of.action.purpose);
                let what = "this changes the share, and only a person can say how";
                self.report.warnings.push(format!("{symbol}: \"{purpose}\": {what}"));
            }
        }
        Ok(())
    }

    /// Compares the contracts with those of the day before. What is found is said with the file that it comes from.
    pub(super) async fn changed_contracts(
        &mut self,
        segment: Segment,
        contracts_are_new: bool,
    ) -> Result<(), LoadError> {
        let has_shares = matches!(segment, Segment::NseFo | Segment::BseFo);
        if !has_shares || !(contracts_are_new || self.actions_are_new) {
            return Ok(());
        }
        let mut tx = self.db.begin().await?;
        let found = match reference::store_contract_changes(&mut tx, segment, self.day).await {
            Ok(found) => found,
            Err(StoreError::Database(e)) => return Err(e.into()),
            Err(other) => return Err(LoadError::NotPossible(other.to_string())),
        };
        tx.commit().await?;
        let notes: Vec<String> = found.iter().map(|share| describe(segment, share)).collect();
        for note in &notes {
            tracing::info!(event = "contracts.changed", segment = segment.code(), day = %self.day, note, "contracts changed");
        }
        let from = if contracts_are_new { Input::Contracts(segment) } else { Input::CompanyActions };
        if let Some(file) = self.report.files.iter_mut().rfind(|f| f.what == from.label()) {
            file.notes.extend(notes);
        }
        Ok(())
    }
}

fn describe(segment: Segment, share: &Overnight) -> String {
    let symbol = &share.symbol;
    let Some(changes) = &share.changes else {
        let what = "futures and options left the file before they expired, and it does not say what they are now";
        return format!("{symbol}: {segment} {what}. Look at the positions in them");
    };
    let count = if changes.len() == 1 { "1 contract".into() } else { format!("{} contracts", changes.len()) };
    let Some(change) = changes.first() else { return format!("{symbol}: nothing changed") };
    let mut out = if !change.ratio().is_one() {
        let (after, before) = (change.lot_after, change.lot_before);
        format!("{symbol}: a company action changed {count}, {after} are what {before} were")
    } else if !change.lowered.is_zero() {
        format!("{symbol}: the exchange took {} off {count} for a dividend", change.lowered.normalize())
    } else {
        return format!("{symbol}: another name, {count}");
    };
    if !change.ratio().is_one() && !share.is_on_the_list {
        out += ". The list of company actions does not have it, so shares stay as they were";
    }
    out
}

#[cfg(test)]
mod tests {
    use reference::Change;
    use rust_decimal::{Decimal, dec};

    use super::*;

    fn said(changes: Option<(i64, i64, Decimal)>, is_on_the_list: bool) -> String {
        let one = |(lot_before, lot_after, lowered)| Change { contract: 1, became: 2, lot_before, lot_after, lowered };
        let changes = changes.map(|c| vec![one(c)]);
        describe(Segment::NseFo, &Overnight { symbol: "ACME".into(), changes, is_on_the_list })
    }

    #[test]
    fn r22_every_change_is_said_in_words() {
        let split = said(Some((50, 100, dec!(0))), true);
        assert_eq!(split, "ACME: a company action changed 1 contract, 100 are what 50 were");
        assert!(said(Some((50, 100, dec!(0))), false).ends_with("so shares stay as they were"));
        assert_eq!(
            said(Some((1, 1, dec!(10.250))), false),
            "ACME: the exchange took 10.25 off 1 contract for a dividend"
        );
        assert_eq!(said(Some((1, 1, dec!(0))), false), "ACME: another name, 1 contract");
        assert!(said(None, false).contains("does not say what they are now"));
    }
}
