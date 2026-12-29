//! The module against a real PostgreSQL. `scripts/check.sh` starts one and runs these too.

use std::net::IpAddr;

use access::*;
use jiff::civil::date;
use jiff::{SignedDuration, Timestamp};
use kernel::ist;
use serde_json::json;
use sqlx::PgPool;

const PASSWORD: &str = "Abcdefg1";
const NEW_PASSWORD: &str = "Hijklmn2";

fn nine() -> Timestamp {
    ist::at(date(2026, 12, 28), 9, 0)
}

fn minutes(count: i64) -> SignedDuration {
    SignedDuration::from_mins(count)
}

/// Each test user comes from an address of their own, so that the limit of tries does not mix them up.
fn from(last: u8) -> Doer {
    Doer { user: None, address: Some(IpAddr::from([192, 0, 2, last])), trace_id: Some("0af7".into()) }
}

struct Office {
    db: PgPool,
    access: Access,
}

impl Office {
    /// With one administrator, who came first.
    async fn new(db: PgPool) -> Self {
        let access = Access::new(db.clone());
        access.make_admin("Boss", PASSWORD.into(), nine()).await.unwrap();
        Self { db, access }
    }

    async fn add(&self, name: &str, role: Role) -> i32 {
        let new = NewUser { name: name.into(), display_name: name.into(), role, password: PASSWORD.into() };
        self.access.add_user(new, &from(1)).await.unwrap()
    }

    async fn sign_in(&self, name: &str, password: &str, now: Timestamp) -> Result<Token, SignInProblem> {
        self.access.sign_in(name, password.into(), from(1), now).await.map(|(token, _)| token)
    }

    async fn person(&self, name: &str) -> Person {
        let token = self.sign_in(name, PASSWORD, nine()).await.unwrap();
        Person::clone(&self.access.who(&token, nine()).await.unwrap().unwrap())
    }

    async fn user(&self, id: i32) -> User {
        self.access.users(nine()).await.unwrap().into_iter().find(|user| user.id == id).unwrap()
    }

    async fn change(&self, id: i32, change: UserChange) -> Result<i32, Problem> {
        let seen = self.user(id).await.version;
        self.access.change_user(None, id, seen, change, &from(1), nine()).await
    }

    async fn record(&self) -> Vec<Recorded> {
        let everything = Wanted { limit: 100, ..Wanted::default() };
        read_audit(&mut self.db.acquire().await.unwrap(), &everything).await.unwrap()
    }

    async fn actions(&self) -> Vec<String> {
        self.record().await.into_iter().map(|entry| entry.action).collect()
    }
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn s1_s2_the_first_administrator_signs_in_and_only_a_hash_is_stored(db: PgPool) {
    let office = Office::new(db).await;
    let (token, person) = office.access.sign_in(" BOSS ", PASSWORD.into(), from(1), nine()).await.unwrap();
    assert_eq!((person.name.as_str(), person.role), ("boss", Role::Admin));
    assert_eq!(office.access.who(&token, nine()).await.unwrap().unwrap(), person);

    let stored: String =
        sqlx::query_scalar("SELECT t::text FROM access.app_user t").fetch_one(&office.db).await.unwrap();
    assert!(stored.contains("$argon2id$") && !stored.contains(PASSWORD));
    let session: String =
        sqlx::query_scalar("SELECT t::text FROM access.session t").fetch_one(&office.db).await.unwrap();
    assert!(!session.contains(&token.reveal()), "s6: the database knows only the hash");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn s3_s4_five_wrong_passwords_lock_and_only_the_right_one_learns_it(db: PgPool) {
    let office = Office::new(db).await;
    for _ in 0..5 {
        let refused = office.sign_in("boss", "Wrong-one-1", nine()).await;
        assert!(matches!(refused, Err(SignInProblem::Wrong)));
    }
    assert!(matches!(office.sign_in("boss", "Wrong-one-1", nine()).await, Err(SignInProblem::Wrong)));
    let locked = office.sign_in("boss", PASSWORD, nine() + minutes(14)).await;
    assert!(matches!(locked, Err(SignInProblem::Locked { until }) if until == nine() + minutes(15)));
    assert!(office.sign_in("boss", PASSWORD, nine() + minutes(15)).await.is_ok(), "the lock has run out");

    let nobody = office.sign_in("nobody", PASSWORD, nine()).await.unwrap_err();
    assert_eq!(nobody.to_string(), SignInProblem::Wrong.to_string());
    let entry = &office.record().await[0];
    assert_eq!((entry.user.as_deref(), entry.subject.as_str()), (None, "a name that no user has"));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn s5_one_address_tries_twenty_times_a_minute(db: PgPool) {
    let office = Office::new(db).await;
    for _ in 0..20 {
        assert!(matches!(office.sign_in("nobody", "x", nine()).await, Err(SignInProblem::Wrong)));
    }
    assert!(matches!(office.sign_in("boss", PASSWORD, nine()).await, Err(SignInProblem::TooMany)));
    assert!(office.access.sign_in("boss", PASSWORD.into(), from(2), nine()).await.is_ok(), "from another address");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn s7_a_session_lives_while_it_is_used_and_ends_at_five(db: PgPool) {
    let office = Office::new(db).await;
    let token = office.sign_in("boss", PASSWORD, nine()).await.unwrap();
    let is_in = async |now| office.access.who(&token, now).await.unwrap().is_some();
    let mut now = nine();
    while now < nine() + minutes(19 * 60) {
        assert!(is_in(now).await, "{now}");
        now += minutes(50);
    }
    assert!(!is_in(ist::at(date(2026, 12, 29), 5, 0)).await, "in use, but it is five");

    let token = office.sign_in("boss", PASSWORD, nine()).await.unwrap();
    assert!(office.access.who(&token, nine() + minutes(60)).await.unwrap().is_none(), "not used for an hour");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn s8_a_changed_user_is_out_at_once(db: PgPool) {
    let office = Office::new(db).await;
    let id = office.add("trader", Role::Trader).await;
    for change in [
        UserChange::SignOut,
        UserChange::Password(NEW_PASSWORD.into()),
        UserChange::Password(PASSWORD.into()),
        UserChange::Role(Role::Operations),
        UserChange::Disable,
    ] {
        let token = office.sign_in("trader", PASSWORD, nine()).await;
        let token = match token {
            Ok(token) => token,
            Err(_) => office.sign_in("trader", NEW_PASSWORD, nine()).await.unwrap(),
        };
        let mut changes = office.access.changes();
        assert!(office.access.who(&token, nine()).await.unwrap().is_some());
        office.change(id, change.clone()).await.unwrap();
        assert!(office.access.who(&token, nine()).await.unwrap().is_none(), "{change:?}");
        assert_eq!(changes.try_recv(), Ok(id), "open pages are told");
    }
    let disabled = office.sign_in("trader", PASSWORD, nine()).await;
    assert!(matches!(disabled, Err(SignInProblem::Disabled)));
    assert!(matches!(office.sign_in("trader", "Wrong-one-1", nine()).await, Err(SignInProblem::Wrong)));
    office.change(id, UserChange::Enable).await.unwrap();
    assert!(office.sign_in("trader", PASSWORD, nine()).await.is_ok());
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r2_a_new_list_of_clients_counts_at_once_without_a_new_sign_in(db: PgPool) {
    let office = Office::new(db).await;
    let id = office.add("trader", Role::Trader).await;
    let token = office.sign_in("trader", PASSWORD, nine()).await.unwrap();
    office.change(id, UserChange::Clients(["c002", "C-1", "C001"].map(String::from).to_vec())).await.unwrap();
    let person = office.access.who(&token, nine()).await.unwrap().unwrap();
    assert!(person.may_see("C001") && person.may_see("C002") && person.may_see("C-1") && !person.may_see("C003"));
    office.change(id, UserChange::Clients(vec!["C003".into()])).await.unwrap();
    let person = office.access.who(&token, nine()).await.unwrap().unwrap();
    assert!(!person.may_see("C001") && person.may_see("C003"));
    assert_eq!(office.user(id).await.clients, 1);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r4_an_administrator_cannot_shut_out_the_own_user(db: PgPool) {
    let office = Office::new(db).await;
    let boss = office.person("boss").await;
    let seen = office.user(boss.id).await.version;
    for change in [UserChange::Disable, UserChange::SignOut, UserChange::Role(Role::Trader)] {
        let refused = office.access.change_user(Some(&boss), boss.id, seen, change, &from(1), nine()).await;
        assert!(matches!(refused, Err(Problem::NotAllowed(_))));
    }
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e2_the_second_of_two_changes_is_told(db: PgPool) {
    let office = Office::new(db).await;
    let id = office.add("trader", Role::Trader).await;
    let seen = office.user(id).await.version;
    let change = |name: &str| UserChange::DisplayName(name.into());
    let save = async |name| office.access.change_user(None, id, seen, change(name), &from(1), nine()).await;
    let next = save("One").await.unwrap();
    assert!(matches!(save("Two").await, Err(Problem::ChangedMeanwhile)));
    assert_eq!(office.user(id).await.display_name, "One");
    let again = office.access.change_user(None, id, next, change("Two"), &from(1), nine()).await;
    assert!(again.is_ok());

    let missing = office.access.change_user(None, 999, 1, change("Two"), &from(1), nine()).await;
    assert!(matches!(missing, Err(Problem::NotThere(_))));
    let twice =
        NewUser { name: "TRADER".into(), display_name: "x".into(), role: Role::Trader, password: PASSWORD.into() };
    assert!(matches!(office.access.add_user(twice, &from(1)).await, Err(Problem::Refused(r)) if r.field == "username"));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a1_a4_every_change_is_written_down_without_passwords(db: PgPool) {
    let office = Office::new(db).await;
    let id = office.add("trader", Role::Trader).await;
    office.change(id, UserChange::Role(Role::Trader)).await.unwrap();
    office.change(id, UserChange::Role(Role::Operations)).await.unwrap();
    office.change(id, UserChange::Password(NEW_PASSWORD.into())).await.unwrap();
    let token = office.sign_in("trader", NEW_PASSWORD, nine()).await.unwrap();
    let person = office.access.who(&token, nine()).await.unwrap().unwrap();
    office.access.sign_out(&token, &person, &from(1)).await.unwrap();
    assert!(office.access.who(&token, nine()).await.unwrap().is_none());

    let codes =
        ["session.ended", "session.started", "user.password_set", "user.role_changed", "user.added", "user.added"];
    assert_eq!(office.actions().await, codes, "the same role again is no change");
    let record = office.record().await;
    let role = &record[3];
    assert_eq!(role.before, Some(json!({ "role": "Trader" })));
    assert_eq!(role.after, Some(json!({ "role": "Operations" })));
    assert_eq!((role.subject.as_str(), role.address.as_deref()), ("trader", Some("192.0.2.1")));
    assert_eq!(role.trace_id.as_deref(), Some("0af7"));
    assert_eq!(record[1].user.as_deref(), Some("trader"));
    let all = format!("{record:?}");
    assert!(!all.contains(NEW_PASSWORD) && !all.contains(&token.reveal()));

    let mut db = office.db.acquire().await.unwrap();
    let users = Wanted { action: Some("user.".into()), limit: 100, ..Wanted::default() };
    assert_eq!(read_audit(&mut db, &users).await.unwrap().len(), 4);
    let older = Wanted { before_id: Some(record[3].id), limit: 1, ..Wanted::default() };
    assert_eq!(read_audit(&mut db, &older).await.unwrap()[0].id, record[4].id);
    let (who, what) = audit_choices(&mut db).await.unwrap();
    assert_eq!((who, what.len()), (vec!["trader".to_string()], 5));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a3_the_database_refuses_to_change_the_record(db: PgPool) {
    let office = Office::new(db).await;
    for sql in [
        "UPDATE access.audit_entry SET user_name = 'x'",
        "DELETE FROM access.audit_entry",
        "TRUNCATE access.audit_entry",
    ] {
        let refused = sqlx::raw_sql(sql).execute(&office.db).await.unwrap_err().to_string();
        assert!(refused.contains("never changed"), "{refused}");
    }
    assert_eq!(office.record().await.len(), 1);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e1_a_session_goes_on_for_five_minutes_without_the_database(db: PgPool) {
    let office = Office::new(db).await;
    let token = office.sign_in("boss", PASSWORD, nine()).await.unwrap();
    office.db.close().await;
    assert!(office.access.who(&token, nine() + minutes(4)).await.unwrap().is_some());
    assert!(office.access.who(&token, nine() + minutes(5)).await.is_err());
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn an_administrator_who_forgot_the_password_gets_in_again(db: PgPool) {
    let office = Office::new(db).await;
    let id = office.add("second", Role::Trader).await;
    office.change(id, UserChange::Disable).await.unwrap();
    office.access.make_admin("second", NEW_PASSWORD.into(), nine()).await.unwrap();
    let token = office.sign_in("second", NEW_PASSWORD, nine()).await.unwrap();
    assert_eq!(office.access.who(&token, nine()).await.unwrap().unwrap().role, Role::Admin);
}

fn layout(name: &str, is_for_everyone: bool) -> NewLayout {
    let body = json!({ "columns": ["client", "mtm"] });
    NewLayout { table: "positions".into(), name: name.into(), is_shared: false, is_for_everyone, body }
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn p4_a_layout_is_private_until_it_is_shared(db: PgPool) {
    let office = Office::new(db).await;
    office.add("trader", Role::Trader).await;
    let (boss, trader) = (office.person("boss").await, office.person("trader").await);
    let access = &office.access;
    let mine = access.add_layout(&trader, layout("Mine", false), &from(1)).await.unwrap();
    assert_eq!(access.layouts(&boss, "positions").await.unwrap(), (Vec::new(), None));
    assert!(matches!(access.remove_layout(&boss, mine.id, &from(1)).await, Err(Problem::NotAllowed(_))));
    let shared = access.add_layout(&trader, layout("For all", true), &from(1)).await;
    assert!(matches!(shared, Err(Problem::NotAllowed(_))), "a trader cannot share");
    let again = access.add_layout(&trader, layout("Mine", false), &from(1)).await;
    assert!(matches!(again, Err(Problem::Refused(r)) if r.field == "name"));

    let first = access.add_layout(&boss, layout("Desk", true), &from(1)).await.unwrap();
    let second = access.add_layout(&boss, layout("Desk 2", true), &from(1)).await.unwrap();
    let (all, start) = access.layouts(&trader, "positions").await.unwrap();
    assert_eq!((all.len(), start), (3, Some(second.id)), "only one is for everybody");
    access.choose_layout(&trader, "positions", Some(first.id)).await.unwrap();
    assert_eq!(access.layouts(&trader, "positions").await.unwrap().1, Some(first.id));
    access.remove_layout(&boss, first.id, &from(1)).await.unwrap();
    assert_eq!(access.layouts(&trader, "positions").await.unwrap().1, Some(second.id));

    let changed = access.change_layout(&boss, second.id, layout("Private", false), &from(1)).await.unwrap();
    assert!(!changed.is_shared && !changed.is_for_everyone);
    assert_eq!(access.layouts(&trader, "positions").await.unwrap().0.len(), 1);
    let codes = ["layout.changed", "layout.deleted", "layout.shared", "layout.shared"];
    assert_eq!(office.actions().await[..4], codes);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn settings_of_the_screens_belong_to_their_user(db: PgPool) {
    let office = Office::new(db).await;
    office.add("trader", Role::Trader).await;
    let (boss, trader) = (office.person("boss").await, office.person("trader").await);
    let access = &office.access;
    access.save_preference(&boss, "grid.density", &json!("normal")).await.unwrap();
    access.save_preference(&boss, "grid.density", &json!("compact")).await.unwrap();
    assert_eq!(access.preferences(&boss).await.unwrap()["grid.density"], json!("compact"));
    assert!(access.preferences(&trader).await.unwrap().is_empty());
    access.remove_preference(&boss, "grid.density").await.unwrap();
    assert!(access.preferences(&boss).await.unwrap().is_empty());
}
