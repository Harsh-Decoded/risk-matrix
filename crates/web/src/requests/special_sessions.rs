//! Trading sessions on days that would be closed, or at other hours, as the desk enters them. Intake loads the files of
//! such a day within seconds.

use access::{Action, Entry};
use axum::Json;
use axum::extract::State;
use kernel::Segment;
use reference::{SessionChange, SessionLine, in_words};
use serde_json::{Value, json};

use super::entered::{self, Change, Fields, Lines, field_of};
use super::{Answer, DONE, Done, Sent, Web};
use crate::guard::Asker;
use crate::problem::Problem;

pub fn fields(line: &SessionLine) -> Fields {
    let segments: Vec<&str> = line.segments.iter().map(|s| s.code()).collect();
    entered::fields([
        ("date", Some(line.date.to_string())),
        ("segments", Some(segments.join(" "))),
        ("open", Some(hour(line.open))),
        ("close", Some(hour(line.close))),
        ("occasion", Some(line.occasion.clone())),
    ])
}

fn hour(time: jiff::civil::Time) -> String {
    time.strftime("%H:%M").to_string()
}

pub async fn list(State(web): Web) -> Answer<Lines> {
    let sessions = reference::special_sessions(&mut *web.database.acquire().await?).await?;
    Ok(Json(Lines { lines: SessionLine::fold(&sessions).iter().map(fields).collect() }))
}

pub async fn change(State(web): Web, asker: Asker, Sent(change): Sent<Change>) -> Answer<Done> {
    let change = change.read(|fields| SessionLine::read(field_of(fields)))?;
    let (was, now) = (change.was.as_ref(), change.now.as_ref());
    let today = kernel::ist::now().date();
    if was.into_iter().chain(now).any(|line| line.date < today) {
        return Err(Problem::unusable_field("date", "This day is over. What was calculated for it stays as it is."));
    }
    let action = if now.is_some() { Action::SpecialSessionSet } else { Action::SpecialSessionRemoved };
    let entry = Entry {
        before: was.map(for_the_record),
        after: now.map(for_the_record),
        ..Entry::new(action, in_words(change.line().date))
    };
    let mut tx = web.database.begin().await?;
    match reference::change_special_sessions(&mut tx, was, now).await? {
        SessionChange::Done => {}
        SessionChange::NotAsSeen => return Err(Problem::changed_meanwhile()),
        SessionChange::IsTaken(segment) => {
            let segment = segment.label();
            let reason = format!("{segment} has a special session on this day already. Change that one.");
            return Err(Problem::unusable_field("segments", reason));
        }
    }
    access::record(&mut tx, &asker.doer, entry).await?;
    tx.commit().await?;
    Ok(DONE)
}

fn for_the_record(line: &SessionLine) -> Value {
    let segments: Vec<&str> = line.segments.iter().copied().map(Segment::label).collect();
    let hours = format!("{} to {}", hour(line.open), hour(line.close));
    json!({ "Day": in_words(line.date), "Segments": segments.join(", "), "Hours": hours, "Occasion": line.occasion })
}
