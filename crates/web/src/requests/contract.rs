//! One sample of every answer, written into the screens. Their type check then compares the samples with the types the
//! screens use, so an answer cannot change without the screens noticing.

use std::path::Path;

use access::{Layout, Recorded, Role, User};
use jiff::Timestamp;
use kernel::{Check, NodeStatus, State};
use serde::Serialize;
use serde_json::json;

use super::{audit, clients, health, saved, session, users};
use crate::problem::ProblemBody;

const FILE: &str = "../../ui/src/lib/server/samples.gen.ts";
const HEAD: &str =
    "// Made by the tests of crates/web: UPDATE_CONTRACT=1 cargo test -p web contract. Do not change it by hand.
// One sample of every answer of the server. The type check compares them with the types that the screens use.
";

const AT: Timestamp = Timestamp::UNIX_EPOCH;

struct Samples {
    text: String,
    types: Vec<&'static str>,
}

impl Samples {
    fn add(&mut self, type_name: &'static str, sample: impl Serialize) {
        let json = serde_json::to_string_pretty(&sample).unwrap();
        let mut name = type_name.to_string();
        name[..1].make_ascii_lowercase();
        self.text += &format!("\nexport const {name} = {json} satisfies {type_name}\n");
        self.types.push(type_name);
    }

    fn file(mut self) -> String {
        self.types.sort_unstable();
        let imports: String = self.types.iter().map(|name| format!("  {name},\n")).collect();
        format!("{HEAD}import type {{\n{imports}}} from './types'\n{}", self.text)
    }
}

fn samples() -> String {
    let mut out = Samples { text: String::new(), types: Vec::new() };
    out.add(
        "ProblemBody",
        ProblemBody { code: "unusable", message: "Text".into(), field: Some("username"), trace: "0af7".into() },
    );
    let person = access::Person {
        id: 1,
        name: "first.user".into(),
        display_name: "First User".into(),
        role: Role::Admin,
        clients: Vec::new(),
    };
    out.add("SignedInUser", session::SignedInUser::from(&person));
    let user = User {
        id: 1,
        name: "first.user".into(),
        display_name: "First User".into(),
        role: Role::Trader,
        is_disabled: false,
        locked_until: Some(Timestamp::MAX),
        signed_in_at: Some(AT),
        created_at: AT,
        clients: 2,
        sessions: 1,
        version: 3,
    };
    out.add("Users", users::Users { users: vec![users::UserLine::new(user, AT)] });
    out.add("RoleLines", users::role_lines());
    out.add("Added", users::Added { id: 2 });
    out.add("Changed", users::Changed { version: 4 });
    let given = |name| users::GivenClient { code: "C001".into(), name };
    out.add("ClientsOfUser", users::ClientsOfUser { clients: vec![given(Some("A client".into())), given(None)] });
    let named = clients::ClientName { code: "C001".into(), name: "A client".into() };
    out.add("ClientNames", clients::ClientNames { clients: vec![named] });
    let entry = Recorded {
        id: 7,
        at: AT,
        user: Some("first.user".into()),
        address: Some("192.0.2.1".into()),
        action: "user.role_changed".into(),
        subject: "second.user".into(),
        before: Some(json!({ "role": "Trader" })),
        after: Some(json!({ "role": "Operations" })),
        trace_id: Some("0af7".into()),
    };
    out.add("AuditEntries", audit::Entries { entries: vec![entry.into()], has_more: false });
    let action = audit::ActionChoice { code: "user.added".into(), name: "User added".into() };
    out.add("AuditChoices", audit::AuditChoices { users: vec!["first.user".into()], actions: vec![action] });
    let preferences = [("grid.density".to_string(), json!("compact"))].into();
    out.add("Preferences", saved::Preferences { preferences });
    let layout = Layout {
        id: 3,
        table: "layout-sets".into(),
        name: "Desk".into(),
        owner_id: 1,
        owner: "First User".into(),
        is_shared: true,
        is_for_everyone: true,
        body: json!({ "version": 1 }),
        updated_at: AT,
        updated_by: "first.user".into(),
    };
    out.add("Layouts", saved::Layouts { layouts: vec![saved::LayoutLine::new(layout, 1)], first: Some(3) });
    let status = NodeStatus {
        role: "core".into(),
        version: "1".into(),
        started_at: AT,
        checks: vec![Check::new("Database", State::Ok, "connected")],
    };
    let programs = vec![
        health::ProgramLine::new("core", Ok(status)),
        health::ProgramLine::new("intake", Err("is not running".into())),
    ];
    out.add("Health", health::Health { at: AT, programs });
    out.file()
}

#[test]
fn the_contract_with_the_screens_is_up_to_date() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(FILE);
    let wanted = samples();
    if std::env::var_os("UPDATE_CONTRACT").is_some() {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, &wanted).unwrap();
    }
    let found = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(found == wanted, "the answers changed: run UPDATE_CONTRACT=1 cargo test -p web contract");
}
