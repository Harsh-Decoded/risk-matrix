//! Settings and layouts that people save.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::{Access, Problem};
use crate::adapters::{audit, saved};
use crate::domain::audit::{Action, Doer, Entry};
use crate::domain::right::Right;
use crate::domain::rules::refused;
use crate::domain::saved::{self as rules, Layout, NewLayout};
use crate::domain::user::Person;

const NOT_SHARED_BY_YOU: &str = "Your role does not allow sharing layouts.";
const NOT_YOURS: &str = "This layout belongs to somebody else.";

fn name_taken() -> Problem {
    refused("name", "You already have a layout with this name.").into()
}

fn in_record(layout: &NewLayout) -> Value {
    json!({ "name": layout.name, "shared": layout.is_shared, "for everybody": layout.is_for_everyone })
}

impl Access {
    pub async fn preferences(&self, person: &Person) -> Result<BTreeMap<String, Value>, sqlx::Error> {
        saved::preferences(&mut *self.db.acquire().await?, person.id).await
    }

    pub async fn save_preference(&self, person: &Person, key: &str, value: &Value) -> Result<(), Problem> {
        rules::preference(key, value)?;
        Ok(saved::save_preference(&mut *self.db.acquire().await?, person.id, key, value).await?)
    }

    pub async fn remove_preference(&self, person: &Person, key: &str) -> Result<(), Problem> {
        rules::preference_key(key)?;
        Ok(saved::remove_preference(&mut *self.db.acquire().await?, person.id, key).await?)
    }

    /// The layouts a person can choose for a table, and the one it starts with: the chosen one, or the one for
    /// everybody.
    pub async fn layouts(&self, person: &Person, table: &str) -> Result<(Vec<Layout>, Option<i32>), Problem> {
        rules::table_name(table)?;
        let mut db = self.db.acquire().await?;
        let layouts = saved::layouts(&mut db, person.id, table).await?;
        let chosen = saved::chosen_layout(&mut db, person.id, table).await?;
        let first = chosen
            .filter(|id| layouts.iter().any(|layout| layout.id == *id))
            .or_else(|| layouts.iter().find(|layout| layout.is_for_everyone).map(|layout| layout.id));
        Ok((layouts, first))
    }

    pub async fn add_layout(&self, person: &Person, new: NewLayout, doer: &Doer) -> Result<Layout, Problem> {
        let new = new.checked()?;
        if new.is_shared && !person.may(Right::ShareLayouts) {
            return Err(Problem::NotAllowed(NOT_SHARED_BY_YOU));
        }
        let mut tx = self.db.begin().await?;
        let id = saved::add_layout(&mut tx, person.id, &person.name, &new).await?.ok_or_else(name_taken)?;
        if new.is_shared {
            let entry = Entry::new(Action::LayoutShared, &new.table).now_is(in_record(&new));
            audit::record(&mut tx, doer, entry).await?;
        }
        let layout = saved::hold_layout(&mut tx, id).await?.ok_or(Problem::NotThere("This layout"))?;
        tx.commit().await?;
        Ok(layout)
    }

    pub async fn change_layout(
        &self,
        person: &Person,
        id: i32,
        new: NewLayout,
        doer: &Doer,
    ) -> Result<Layout, Problem> {
        let new = new.checked()?;
        let mut tx = self.db.begin().await?;
        let old = saved::hold_layout(&mut tx, id).await?.ok_or(Problem::NotThere("This layout"))?;
        if !old.may_be_changed_by(person) || old.table != new.table {
            return Err(Problem::NotAllowed(NOT_YOURS));
        }
        if new.is_shared && !person.may(Right::ShareLayouts) {
            return Err(Problem::NotAllowed(NOT_SHARED_BY_YOU));
        }
        if !saved::change_layout(&mut tx, &old, &person.name, &new).await? {
            return Err(name_taken());
        }
        if old.is_shared || new.is_shared {
            let action = if old.is_shared { Action::SharedLayoutChanged } else { Action::LayoutShared };
            let before = json!({ "name": old.name, "shared": old.is_shared, "for everybody": old.is_for_everyone });
            audit::record(&mut tx, doer, Entry::new(action, &old.table).change(before, in_record(&new))).await?;
        }
        let layout = saved::hold_layout(&mut tx, id).await?.ok_or(Problem::NotThere("This layout"))?;
        tx.commit().await?;
        Ok(layout)
    }

    pub async fn remove_layout(&self, person: &Person, id: i32, doer: &Doer) -> Result<(), Problem> {
        let mut tx = self.db.begin().await?;
        let old = saved::hold_layout(&mut tx, id).await?.ok_or(Problem::NotThere("This layout"))?;
        if !old.may_be_changed_by(person) {
            return Err(Problem::NotAllowed(NOT_YOURS));
        }
        saved::remove_layout(&mut tx, id).await?;
        if old.is_shared {
            let entry = Entry::new(Action::SharedLayoutDeleted, &old.table).was(json!({ "name": old.name }));
            audit::record(&mut tx, doer, entry).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// `None` goes back to the layout for everybody.
    pub async fn choose_layout(&self, person: &Person, table: &str, layout: Option<i32>) -> Result<(), Problem> {
        let (layouts, _) = self.layouts(person, table).await?;
        if layout.is_some_and(|id| !layouts.iter().any(|layout| layout.id == id)) {
            return Err(Problem::NotThere("This layout"));
        }
        Ok(saved::choose_layout(&mut *self.db.acquire().await?, person.id, table, layout).await?)
    }
}
