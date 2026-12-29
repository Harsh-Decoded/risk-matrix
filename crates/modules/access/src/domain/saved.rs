//! What people save for themselves: settings of their screens, and layouts of the tables. Only the screens know what is
//! in them; here they only have a size.

use jiff::Timestamp;
use serde_json::Value;

use super::right::Right;
use super::rules::{Refused, refuse};
use super::user::Person;

const SETTING_BYTES: usize = 16 * 1024;
const LAYOUT_BYTES: usize = 256 * 1024;
const NAME_LENGTH: usize = 80;

fn is_key(key: &str, longest: usize) -> bool {
    (1..=longest).contains(&key.len())
        && key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '.' | '-'))
}

pub fn preference(key: &str, value: &Value) -> Result<(), Refused> {
    preference_key(key)?;
    if value.to_string().len() > SETTING_BYTES {
        return refuse("value", "This setting is too large to save.");
    }
    Ok(())
}

pub fn preference_key(key: &str) -> Result<(), Refused> {
    if is_key(key, 96) { Ok(()) } else { refuse("key", "There is no such setting.") }
}

pub fn table_name(name: &str) -> Result<(), Refused> {
    if is_key(name, 64) { Ok(()) } else { refuse("table", "There is no such table.") }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub id: i32,
    pub table: String,
    pub name: String,
    pub owner_id: i32,
    pub owner: String,
    pub is_shared: bool,
    pub is_for_everyone: bool,
    pub body: Value,
    pub updated_at: Timestamp,
    pub updated_by: String,
}

impl Layout {
    /// The owner, and for a shared one everybody who may share.
    pub fn may_be_changed_by(&self, person: &Person) -> bool {
        self.owner_id == person.id || (self.is_shared && person.may(Right::ShareLayouts))
    }
}

/// A layout as somebody wants to save it.
#[derive(Clone, Debug, PartialEq)]
pub struct NewLayout {
    pub table: String,
    pub name: String,
    pub is_shared: bool,
    pub is_for_everyone: bool,
    pub body: Value,
}

impl NewLayout {
    pub fn checked(mut self) -> Result<Self, Refused> {
        table_name(&self.table)?;
        self.name = self.name.trim().into();
        if self.name.is_empty() || self.name.chars().count() > NAME_LENGTH {
            return refuse("name", format!("The name of a layout has 1 to {NAME_LENGTH} characters."));
        }
        if !self.body.is_object() || self.body.to_string().len() > LAYOUT_BYTES {
            return refuse("body", "This layout cannot be saved: it is too large or damaged.");
        }
        // what everybody starts with, everybody can see
        self.is_shared |= self.is_for_everyone;
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::domain::right::Role;

    fn layout(name: &str, body: Value) -> NewLayout {
        NewLayout { table: "positions".into(), name: name.into(), is_shared: false, is_for_everyone: false, body }
    }

    #[test]
    fn a_layout_has_a_name_and_a_reasonable_size() {
        assert_eq!(layout(" Mine ", json!({})).checked().unwrap().name, "Mine");
        assert_eq!(layout(" ", json!({})).checked().unwrap_err().field, "name");
        assert_eq!(layout("Mine", json!([])).checked().unwrap_err().field, "body");
        assert_eq!(layout("Mine", json!({ "a": "x".repeat(LAYOUT_BYTES) })).checked().unwrap_err().field, "body");
    }

    #[test]
    fn a_layout_for_everyone_is_a_shared_one() {
        let everyone = NewLayout { is_for_everyone: true, ..layout("Start", json!({})) };
        assert!(everyone.checked().unwrap().is_shared);
    }

    #[test]
    fn p4_a_layout_belongs_to_its_user_unless_it_is_shared() {
        let person = |id, role| Person { id, name: "u".into(), display_name: "U".into(), role, clients: Vec::new() };
        let mut layout = Layout {
            id: 1,
            table: "positions".into(),
            name: "Mine".into(),
            owner_id: 7,
            owner: "owner".into(),
            is_shared: false,
            is_for_everyone: false,
            body: json!({}),
            updated_at: Timestamp::UNIX_EPOCH,
            updated_by: "owner".into(),
        };
        assert!(layout.may_be_changed_by(&person(7, Role::Trader)));
        assert!(!layout.may_be_changed_by(&person(8, Role::Admin)));
        layout.is_shared = true;
        assert!(layout.may_be_changed_by(&person(8, Role::RiskManager)));
        assert!(!layout.may_be_changed_by(&person(8, Role::Operations)));
    }

    #[test]
    fn a_setting_has_a_plain_key() {
        assert_eq!(preference("grid.density", &json!("compact")), Ok(()));
        assert!(preference("Grid Density", &json!(1)).is_err() && preference("", &json!(1)).is_err());
        assert!(preference("grid.draft", &json!("x".repeat(SETTING_BYTES))).is_err());
    }
}
