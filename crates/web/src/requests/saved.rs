//! What people save for themselves: settings of the screens, and layouts of the tables.

use std::collections::BTreeMap;

use access::{Layout, NewLayout};
use axum::Json;
use axum::extract::State;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Answer, Asked, DONE, Done, Named, Sent, Web};
use crate::guard::Asker;

#[derive(Serialize)]
pub struct Preferences {
    pub preferences: BTreeMap<String, Value>,
}

pub async fn preferences(State(web): Web, asker: Asker) -> Answer<Preferences> {
    Ok(Json(Preferences { preferences: web.access.preferences(&asker.person).await? }))
}

#[derive(Deserialize)]
pub struct NewValue {
    value: Value,
}

pub async fn save_preference(
    State(web): Web,
    asker: Asker,
    Named(key): Named<String>,
    Sent(new): Sent<NewValue>,
) -> Answer<Done> {
    web.access.save_preference(&asker.person, &key, &new.value).await?;
    Ok(DONE)
}

pub async fn remove_preference(State(web): Web, asker: Asker, Named(key): Named<String>) -> Answer<Done> {
    web.access.remove_preference(&asker.person, &key).await?;
    Ok(DONE)
}

#[derive(Deserialize)]
pub struct OfTable {
    table: String,
}

#[derive(Serialize)]
pub struct Layouts {
    pub layouts: Vec<LayoutLine>,
    /// The one the table starts with: the chosen one, or the one for everybody.
    pub first: Option<i32>,
}

#[derive(Serialize)]
pub struct LayoutLine {
    pub id: i32,
    pub table: String,
    pub name: String,
    pub owner: String,
    pub is_own: bool,
    pub is_shared: bool,
    pub is_for_everyone: bool,
    pub body: Value,
    pub updated_at: Timestamp,
    pub updated_by: String,
}

impl LayoutLine {
    pub fn new(layout: Layout, asker: i32) -> Self {
        Self {
            is_own: layout.owner_id == asker,
            id: layout.id,
            table: layout.table,
            name: layout.name,
            owner: layout.owner,
            is_shared: layout.is_shared,
            is_for_everyone: layout.is_for_everyone,
            body: layout.body,
            updated_at: layout.updated_at,
            updated_by: layout.updated_by,
        }
    }
}

pub async fn layouts(State(web): Web, asker: Asker, Asked(of): Asked<OfTable>) -> Answer<Layouts> {
    let (layouts, first) = web.access.layouts(&asker.person, &of.table).await?;
    let layouts = layouts.into_iter().map(|layout| LayoutLine::new(layout, asker.person.id)).collect();
    Ok(Json(Layouts { layouts, first }))
}

#[derive(Deserialize)]
pub struct SentLayout {
    table: String,
    name: String,
    #[serde(default)]
    is_shared: bool,
    #[serde(default)]
    is_for_everyone: bool,
    body: Value,
}

impl From<SentLayout> for NewLayout {
    fn from(sent: SentLayout) -> Self {
        let SentLayout { table, name, is_shared, is_for_everyone, body } = sent;
        Self { table, name, is_shared, is_for_everyone, body }
    }
}

pub async fn add_layout(State(web): Web, asker: Asker, Sent(new): Sent<SentLayout>) -> Answer<LayoutLine> {
    let layout = web.access.add_layout(&asker.person, new.into(), &asker.doer).await?;
    Ok(Json(LayoutLine::new(layout, asker.person.id)))
}

pub async fn change_layout(
    State(web): Web,
    asker: Asker,
    Named(id): Named<i32>,
    Sent(new): Sent<SentLayout>,
) -> Answer<LayoutLine> {
    let layout = web.access.change_layout(&asker.person, id, new.into(), &asker.doer).await?;
    Ok(Json(LayoutLine::new(layout, asker.person.id)))
}

pub async fn remove_layout(State(web): Web, asker: Asker, Named(id): Named<i32>) -> Answer<Done> {
    web.access.remove_layout(&asker.person, id, &asker.doer).await?;
    Ok(DONE)
}

#[derive(Deserialize)]
pub struct Choice {
    table: String,
    /// Without one: the layout for everybody.
    layout: Option<i32>,
}

pub async fn choose_layout(State(web): Web, asker: Asker, Sent(choice): Sent<Choice>) -> Answer<Done> {
    web.access.choose_layout(&asker.person, &choice.table, choice.layout).await?;
    Ok(DONE)
}
