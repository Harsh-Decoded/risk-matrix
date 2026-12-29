//! Requests as a browser sends them, against a real PostgreSQL.

use std::path::PathBuf;
use std::sync::Arc;

use access::{Access, Right, Role};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, COOKIE, HOST, ORIGIN, SET_COOKIE};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use jiff::Timestamp;
use rpc::live;
use rpc::margins::{Delivery, LotMargin, LotSide, MarginSource};
use rpc::prices::{FindQuotesRequest, FindQuotesResponse, ListedQuote, PriceSource, Quote};
use rpc::scenarios::{ContractGains, FindGainsRequest, FindGainsResponse};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

use crate::Shared;
use crate::requests;
use crate::router::Needs;

const PASSWORD: &str = "Abcdefg1";

pub struct Office {
    pub shared: Arc<Shared>,
    pub router: Router,
}

/// A browser window that keeps its cookie.
pub struct Browser {
    router: Router,
    pub cookie: String,
}

pub struct Reply {
    pub status: StatusCode,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Reply {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&self.body)))
    }

    fn code(&self) -> String {
        self.json()["code"].as_str().unwrap_or_default().to_string()
    }
}

impl Office {
    pub async fn new(db: PgPool) -> Self {
        Self::with_screens(db, "/nowhere".into()).await
    }

    async fn with_screens(db: PgPool, screens: PathBuf) -> Self {
        Self::beside(db, screens, "/nowhere/core.sock".into()).await
    }

    /// With a core that listens there.
    async fn beside(db: PgPool, screens: PathBuf, core: PathBuf) -> Self {
        let access = Access::new(db.clone());
        access.make_admin("boss", PASSWORD.into(), Timestamp::now()).await.unwrap();
        let shared = Arc::new(Shared {
            database: db,
            access,
            core: rpc::channel(core),
            programs: Vec::new(),
            live: Arc::default(),
            is_https: false,
        });
        Self { router: crate::router(shared.clone(), screens), shared }
    }

    fn browser(&self) -> Browser {
        Browser { router: self.router.clone(), cookie: String::new() }
    }

    pub async fn signed_in(&self, name: &str) -> Browser {
        let mut browser = self.browser();
        let reply = browser.sign_in(name, PASSWORD).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.json());
        browser
    }

    /// As an administrator does it on the page of the users.
    pub async fn give_clients(&self, name: &str, codes: &[&str]) {
        let boss = self.signed_in("boss").await;
        let users = boss.get("/api/users").await.json();
        let user = users["users"].as_array().unwrap().iter().find(|u| u["username"] == name).unwrap().clone();
        let change = json!({ "version": user["version"], "change": { "clients": codes } });
        let address = format!("/api/users/{}", user["id"]);
        assert_eq!(boss.ask(Method::PUT, &address, Some(change)).await.status, 200);
    }

    pub async fn with_role(&self, role: Role) -> Browser {
        let name = format!("one.{}", role.code().replace('_', "-"));
        let new = json!({ "username": name, "display_name": "One", "role": role.code(), "password": PASSWORD });
        let reply = self.signed_in("boss").await.ask(Method::POST, "/api/users", Some(new)).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.json());
        self.signed_in(&name).await
    }
}

impl Browser {
    fn request(&self, method: Method, path: &str, body: Option<Value>) -> Request<Body> {
        let builder = Request::builder()
            .method(method)
            .uri(path)
            .header(HOST, "risk.test")
            .header(ORIGIN, "http://risk.test")
            .header(COOKIE, &self.cookie);
        match body {
            Some(json) => builder.header(CONTENT_TYPE, "application/json").body(Body::from(json.to_string())).unwrap(),
            None => builder.body(Body::empty()).unwrap(),
        }
    }

    async fn send(&self, request: Request<Body>) -> Reply {
        let (head, body) = self.router.clone().oneshot(request).await.unwrap().into_parts();
        Reply { status: head.status, headers: head.headers, body: to_bytes(body, usize::MAX).await.unwrap().to_vec() }
    }

    pub async fn ask(&self, method: Method, path: &str, body: Option<Value>) -> Reply {
        self.send(self.request(method, path, body)).await
    }

    pub async fn get(&self, path: &str) -> Reply {
        self.ask(Method::GET, path, None).await
    }

    async fn sign_in(&mut self, name: &str, password: &str) -> Reply {
        let typed = json!({ "username": name, "password": password });
        let reply = self.ask(Method::POST, "/api/session", Some(typed)).await;
        if let Some(cookie) = reply.headers.get(SET_COOKIE) {
            self.cookie = cookie.to_str().unwrap().split(';').next().unwrap().to_string();
        }
        reply
    }
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn s6_a_browser_signs_in_and_out(db: PgPool) {
    let office = Office::new(db).await;
    let mut browser = office.browser();
    let wrong = browser.sign_in("boss", "Wrong-one-1").await;
    assert_eq!((wrong.status, wrong.code().as_str()), (StatusCode::UNAUTHORIZED, "wrong_password"));
    assert_eq!(wrong.json()["trace"].as_str().unwrap().len(), 32);
    assert_eq!(browser.get("/api/session").await.code(), "not_signed_in");

    let reply = browser.sign_in("Boss", PASSWORD).await;
    assert_eq!(reply.json()["role_name"], "Administrator");
    assert!(reply.headers[SET_COOKIE].to_str().unwrap().contains("HttpOnly"));
    assert!(!String::from_utf8_lossy(&reply.body).contains(browser.cookie.split_once('=').unwrap().1));
    assert_eq!(browser.get("/api/session").await.json()["username"], "boss");

    let other_window = Browser { router: office.router.clone(), cookie: browser.cookie.clone() };
    let out = browser.ask(Method::DELETE, "/api/session", None).await;
    assert!(out.headers[SET_COOKIE].to_str().unwrap().contains("Max-Age=0"));
    assert_eq!(other_window.get("/api/session").await.status, StatusCode::UNAUTHORIZED, "the number is worthless");
}

/// A path that fits the pattern of a request.
fn some_address(pattern: &str) -> String {
    pattern.replace("{id}", "1").replace("{key}", "grid.density").replace("{code}", "C1")
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn r1_x5_every_request_checks_the_session_and_the_right(db: PgPool) {
    let office = Office::new(db).await;
    let list = requests::all(office.shared.clone()).list;
    assert!(list.len() > 15);
    let nobody = office.browser();
    let mut people = Vec::new();
    for role in Role::ALL {
        people.push((role, office.with_role(role).await));
    }
    for (method, pattern, needs) in list {
        let path = some_address(pattern);
        let reply = nobody.ask(method.clone(), &path, Some(json!({}))).await;
        if needs == Needs::Nothing {
            assert_eq!((method.clone(), pattern), (Method::POST, "/api/session"), "only signing in is open");
            continue;
        }
        assert_eq!(reply.code(), "not_signed_in", "{method} {path}");
        let Needs::One(rights) = needs else { continue };
        for (role, browser) in &people {
            if !rights.iter().any(|right: &Right| role.may(*right)) {
                let reply = browser.ask(method.clone(), &path, Some(json!({}))).await;
                assert_eq!(reply.code(), "not_allowed", "{role} {method} {path}");
            }
        }
    }
    let unknown = people[0].1.get("/api/nothing").await;
    assert_eq!(unknown.code(), "not_there");
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn r3_a_page_of_another_site_cannot_change_anything(db: PgPool) {
    let office = Office::new(db).await;
    let browser = office.signed_in("boss").await;
    for origin in [Some("http://other.test"), None] {
        let new = json!({ "value": "compact" });
        let mut request = browser.request(Method::PUT, "/api/preferences/grid.density", Some(new));
        match origin {
            Some(origin) => request.headers_mut().insert(ORIGIN, origin.parse().unwrap()),
            None => request.headers_mut().remove(ORIGIN),
        };
        assert_eq!(browser.send(request).await.code(), "other_site");
    }
    assert_eq!(browser.get("/api/preferences").await.json(), json!({ "preferences": {} }));
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn an_administrator_adds_and_changes_a_user(db: PgPool) {
    let office = Office::new(db).await;
    let boss = office.signed_in("boss").await;
    let new = |name: &str, password: &str| json!({ "username": name, "display_name": "A Trader", "role": "trader", "password": password });
    let weak = boss.ask(Method::POST, "/api/users", Some(new("trader", "weak"))).await;
    assert_eq!((weak.status, weak.json()["field"].as_str()), (StatusCode::BAD_REQUEST, Some("password")));
    let id = boss.ask(Method::POST, "/api/users", Some(new("trader", PASSWORD))).await.json()["id"].clone();
    let path = format!("/api/users/{id}");
    let trader = office.signed_in("trader").await;

    let clients = json!({ "version": 1, "change": { "clients": ["c001"] } });
    let reply = boss.ask(Method::PUT, &path, Some(clients.clone())).await;
    assert_eq!(reply.json(), json!({ "version": 2 }));
    let again = boss.ask(Method::PUT, &path, Some(clients)).await;
    assert_eq!((again.status, again.code().as_str()), (StatusCode::CONFLICT, "changed_meanwhile"));
    let given = boss.get(&format!("{path}/clients")).await.json();
    assert_eq!(given, json!({ "clients": [{ "code": "C001", "name": null }] }));

    let disable = json!({ "version": 2, "change": "disable" });
    assert_eq!(boss.ask(Method::PUT, &path, Some(disable)).await.status, StatusCode::OK);
    assert_eq!(trader.get("/api/session").await.status, StatusCode::UNAUTHORIZED, "s8: out at once");
    let users = boss.get("/api/users").await.json();
    assert_eq!(users["users"][1]["is_disabled"], true);

    let own = json!({ "version": 1, "change": "disable" });
    let own = boss.ask(Method::PUT, "/api/users/1", Some(own)).await;
    assert_eq!((own.status, own.code().as_str()), (StatusCode::FORBIDDEN, "not_allowed"));
    let wrong = boss.ask(Method::PUT, &path, Some(json!({ "version": 3, "change": { "role": "root" } }))).await;
    assert_eq!(wrong.code(), "unusable");
    let damaged = boss.ask(Method::PUT, &path, Some(json!({}))).await;
    assert_eq!(damaged.code(), "unusable");
    assert!(!damaged.json()["message"].as_str().unwrap().contains("change"), "no code names reach a user");
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn x3_a_trader_finds_only_the_own_clients_by_name(db: PgPool) {
    sqlx::query("INSERT INTO reference.client (code, name, status) VALUES ('C1', 'First', 'pending'), ('C2', 'Second', 'pending')")
        .execute(&db)
        .await
        .unwrap();
    let office = Office::new(db).await;
    let trader = office.with_role(Role::Trader).await;
    assert_eq!(trader.get("/api/client-names").await.json(), json!({ "clients": [] }));
    office.give_clients("one.trader", &["C2", "GONE"]).await;
    let own = json!({ "clients": [{ "code": "C2", "name": "Second" }] });
    assert_eq!(trader.get("/api/client-names").await.json(), own);
    let all = office.with_role(Role::RiskManager).await.get("/api/client-names").await.json();
    assert_eq!(all["clients"].as_array().unwrap().len(), 2);
}

const CLIENTS: &str = "
    INSERT INTO reference.client (code, name, status) VALUES ('C1', 'First', 'pending'), ('C2', 'Second', 'pending');
    INSERT INTO reference.trading_day (segment, date, state) VALUES ('NSEFO', '2026-12-29', 'ready')";

/// Two clients on a loaded day.
async fn with_clients(db: PgPool) -> Office {
    sqlx::raw_sql(CLIENTS).execute(&db).await.unwrap();
    Office::new(db).await
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn e2_a_limit_changes_only_as_long_as_it_is_what_the_person_saw(db: PgPool) {
    let office = with_clients(db).await;
    let desk = office.with_role(Role::RiskManager).await;
    let change = async |was: Value, now: Value| {
        desk.ask(Method::PUT, "/api/limits", Some(json!({ "was": was, "now": now }))).await
    };
    let first = json!({ "client": "C1", "loss_percent": "5", "warn_percent": "80" });
    let second = json!({ "client": "C1", "loss_percent": "7.5", "position": "100", "warn_percent": "90" });
    let none = Value::Null;

    assert_eq!(change(none.clone(), json!({ "client": "c1", "loss_percent": "5.0" })).await.status, StatusCode::OK);
    assert_eq!(desk.get("/api/limits").await.json(), json!({ "lines": [first] }));
    let twice = change(none.clone(), second.clone()).await;
    assert!(twice.json()["message"].as_str().unwrap().contains("line for C1 already"), "{}", twice.json());

    assert_eq!(change(first.clone(), second.clone()).await.status, StatusCode::OK);
    for now in [&first, &none] {
        let late = change(first.clone(), now.clone()).await;
        assert_eq!((late.status, late.code().as_str()), (StatusCode::CONFLICT, "changed_meanwhile"));
    }
    assert_eq!(desk.get("/api/limits").await.json(), json!({ "lines": [second] }));
    assert_eq!(change(second, none.clone()).await.status, StatusCode::OK);
    assert_eq!(desk.get("/api/limits").await.json(), json!({ "lines": [] }));

    let wrong = change(none, json!({ "client": "C1", "loss_percent": "much" })).await.json();
    assert_eq!((&wrong["field"], &wrong["message"]), (&json!("loss_percent"), &json!("It is not a number.")));
    let audit = office.signed_in("boss").await.get("/api/audit?action=limits.").await.json();
    let actions: Vec<_> =
        audit["entries"].as_array().unwrap().iter().map(|e| e["action_name"].as_str().unwrap()).collect();
    assert_eq!(actions, ["Limits removed", "Limits set", "Limits set"], "a1, a2: only what was changed");
    assert_eq!(audit["entries"][1]["before"]["Loss of the day"], "5 % of the funds");
    assert_eq!(audit["entries"][1]["after"]["Position in one contract"], "100");
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn e2_the_limits_on_index_options_change_as_the_other_limits_do(db: PgPool) {
    let office = with_clients(db).await;
    let desk = office.with_role(Role::RiskManager).await;
    let change = async |was: &Value, now: &Value| {
        desk.ask(Method::PUT, "/api/index-limits", Some(json!({ "was": was, "now": now }))).await
    };
    let first = json!({ "client": "C1", "index": "NIFTY", "net_crore": "100" });
    let second = json!({ "client": "C1", "index": "NIFTY", "net_crore": "100", "end_of_day_gross_crore": "50.5" });
    assert_eq!(change(&Value::Null, &first).await.status, StatusCode::OK);
    let twice = change(&Value::Null, &second).await.json();
    assert_eq!(twice["message"], "There is a line for C1, NIFTY already. Change that one.");
    assert_eq!(change(&first, &second).await.status, StatusCode::OK);
    assert_eq!(change(&first, &Value::Null).await.code(), "changed_meanwhile");
    assert_eq!(desk.get("/api/index-limits").await.json(), json!({ "lines": [second] }));
    let too_much = change(&second, &json!({ "client": "C1", "net_crore": "5001" })).await.json();
    assert_eq!(too_much["field"], "net_crore", "{too_much}");
    assert_eq!(change(&second, &Value::Null).await.status, StatusCode::OK);
    let audit = office.signed_in("boss").await.get("/api/audit?action=index_limits.").await.json();
    let entry = &audit["entries"][1];
    assert_eq!((&entry["before"]["Net"], &entry["after"]["For"]), (&json!("₹100 crore"), &json!("C1, NIFTY")));
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn e2_a_rule_changes_with_its_name_and_names_only_what_there_is(db: PgPool) {
    let office = with_clients(db.clone()).await;
    sqlx::raw_sql(TRADES).execute(&db).await.unwrap();
    let desk = office.with_role(Role::RiskManager).await;
    let change = async |was: &Value, now: &Value| {
        desk.ask(Method::PUT, "/api/rules", Some(json!({ "was": was, "now": now }))).await
    };
    let number = async || sqlx::query_scalar::<_, i64>("SELECT id FROM limits.rule").fetch_one(&db).await.unwrap();
    let first = json!({ "name": "Big loss", "figure": "mtm", "condition": "< -100000", "severity": "warning" });
    let second = json!({ "name": "Loss", "figure": "mtm", "condition": "< -50000", "severity": "breach",
        "clients": "C1 C2", "message": "Call the client" });
    assert_eq!(change(&Value::Null, &first).await.status, StatusCode::OK);
    let before = number().await;
    let twice = change(&Value::Null, &json!({ "name": "BIG LOSS", "figure": "mtm", "condition": "< 0" })).await.json();
    assert!(twice["message"].as_str().unwrap().contains("a rule BIG LOSS already"), "{twice}");
    assert_eq!(change(&first, &second).await.status, StatusCode::OK);
    assert_eq!(number().await, before, "its alerts stay with it");
    assert_eq!(desk.get("/api/rules").await.json(), json!({ "lines": [second] }));
    assert_eq!(change(&first, &Value::Null).await.code(), "changed_meanwhile");

    for (field, wrong) in [("clients", "C1 C9"), ("broker_accounts", "Z1"), ("condition", "much"), ("figure", "x")] {
        let mut now = second.clone();
        now[field] = wrong.into();
        assert_eq!(change(&second, &now).await.json()["field"], field);
    }
    let of_one =
        |symbol| json!({ "name": "A", "figure": "underlying_delta", "condition": "> 1", "underlyings": symbol });
    assert_eq!(change(&Value::Null, &of_one("XYZ")).await.json()["message"], "Nothing trades in XYZ.");
    assert_eq!(change(&Value::Null, &of_one("index")).await.status, StatusCode::OK);
    assert_eq!(change(&second, &Value::Null).await.status, StatusCode::OK);
    let audit = office.signed_in("boss").await.get("/api/audit?action=rules.").await.json();
    assert_eq!(audit["entries"].as_array().unwrap().len(), 4);
    assert_eq!(audit["entries"][2]["before"]["Clients"], "everyone");
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn e2_a_scenario_changes_with_its_name_and_moves_only_what_there_is(db: PgPool) {
    let office = with_clients(db.clone()).await;
    sqlx::raw_sql(TRADES).execute(&db).await.unwrap();
    let desk = office.with_role(Role::RiskManager).await;
    let names = async || {
        let all = desk.get("/api/scenarios").await.json()["lines"].clone();
        all.as_array().unwrap().iter().map(|l| l["name"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(names().await, ["Large fall", "Fall", "Rise", "Large rise"], "something to begin with");
    let change = async |browser: &Browser, was: &Value, now: &Value| {
        browser.ask(Method::PUT, "/api/scenarios", Some(json!({ "was": was, "now": now }))).await
    };
    let first = json!({ "name": "Large fall", "price": "-10", "volatility": "0", "counts": "yes" });
    let second = json!({ "name": "Crash", "price": "-15", "volatility": "50", "own": "INDEX -12 40", "counts": "no" });
    assert_eq!(change(&desk, &first, &second).await.status, StatusCode::OK);
    assert_eq!(names().await, ["Crash", "Fall", "Rise", "Large rise"], "it keeps its place");
    assert_eq!(desk.get("/api/scenarios").await.json()["lines"][0], second);
    assert_eq!(change(&desk, &first, &Value::Null).await.code(), "changed_meanwhile");
    let twice = change(&desk, &Value::Null, &json!({ "name": "CRASH" })).await.json();
    assert!(twice["message"].as_str().unwrap().contains("a scenario CRASH already"), "{twice}");
    let unknown = change(&desk, &second, &json!({ "name": "Crash", "own": "XYZ -5 0" })).await.json();
    assert_eq!((&unknown["field"], &unknown["message"]), (&json!("own"), &json!("Nothing trades in XYZ.")));

    for number in 5..=16 {
        let more = json!({ "name": format!("Number {number}"), "price": "1" });
        assert_eq!(change(&desk, &Value::Null, &more).await.status, StatusCode::OK);
    }
    let too_many = change(&desk, &Value::Null, &json!({ "name": "Number 17" })).await.json();
    assert_eq!(too_many["message"], "There are as many as there can be. Remove one first.");
    assert_eq!(change(&desk, &second, &Value::Null).await.status, StatusCode::OK);

    let audit = office.signed_in("boss").await.get("/api/audit?action=scenarios.").await.json();
    let entries = audit["entries"].as_array().unwrap();
    assert_eq!((entries.len(), &entries[0]["before"]["Own moves"]), (14, &json!("INDEX -12 40")));
    let trader = office.with_role(Role::Trader).await;
    assert_eq!(trader.get("/api/scenarios").await.status, StatusCode::OK);
    assert_eq!(change(&trader, &Value::Null, &first).await.status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn x3_a_trader_sees_only_the_own_clients_in_bans_and_index_options(db: PgPool) {
    let office = with_clients(db.clone()).await;
    let account = "INSERT INTO reference.broker_account (code, name, pan) VALUES ('A1', 'Account', 'AAAPA1234A')";
    sqlx::raw_sql(account).execute(&db).await.unwrap();
    let trader = office.with_role(Role::Trader).await;
    office.give_clients("one.trader", &["C2"]).await;
    let desk = office.with_role(Role::Operations).await;
    let nothing = json!({ "is_known": false, "stocks": [], "near": [], "own": [] });
    assert_eq!(desk.get("/api/bans").await.json(), nothing);

    let holder = |who: &str| live::BanHolder { who: who.into(), now: 5.0, ..live::BanHolder::default() };
    let holders = ["A1", "C1", "C2"].map(holder).into();
    let stocks = vec![live::BannedStock { symbol: "ONE".into(), by_the_desk: false, holders }];
    let position = |who: &str| live::IndexPosition { who: who.into(), symbol: "INDEX".into(), ..Default::default() };
    office.shared.live.take(live::Update {
        whole: true,
        day: "2026-12-29".into(),
        bans: Some(live::Bans { known: true, stocks, near: vec![] }),
        index_options: Some(live::IndexOptions { known: true, all: ["A1", "C1", "C2"].map(position).into() }),
        ..live::Update::default()
    });
    let who = |list: &Value| -> Vec<String> {
        list.as_array().unwrap().iter().map(|h| h["who"].as_str().unwrap().to_string()).collect()
    };
    let (all, own) = (desk.get("/api/bans").await.json(), trader.get("/api/bans").await.json());
    assert_eq!(
        (who(&all["stocks"][0]["holders"]), who(&own["stocks"][0]["holders"])),
        (vec!["A1".into(), "C1".into(), "C2".into()], vec!["C2".into()])
    );
    assert_eq!(own["stocks"][0]["holders"][0]["name"], "Second");
    assert_eq!(all["stocks"][0]["holders"][0]["is_account"], true);
    let (all, own) = (desk.get("/api/index-options").await.json(), trader.get("/api/index-options").await.json());
    assert_eq!((who(&all["positions"]).len(), who(&own["positions"])), (3, vec!["C2".into()]));
    assert_eq!(own["positions"][0]["net_use"], Value::Null, "l5: nothing is known without a price");
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn e2_the_desk_bans_a_stock_once_and_only_one_with_futures_and_options(db: PgPool) {
    let office = with_clients(db.clone()).await;
    sqlx::raw_sql(TRADES).execute(&db).await.unwrap();
    let stock = "INSERT INTO reference.underlying (id, kind, symbol) VALUES (3, 'share', 'ONE');
                 INSERT INTO reference.contract (id, segment, kind, underlying_id, symbol, expiry) VALUES
                    (3, 'NSEFO', 'future', 3, 'ONE', '2026-12-29')";
    sqlx::raw_sql(stock).execute(&db).await.unwrap();
    let desk = office.with_role(Role::RiskManager).await;
    let change = async |symbol: &str, is_banned: bool| {
        desk.ask(Method::PUT, "/api/bans", Some(json!({ "symbol": symbol, "is_banned": is_banned }))).await
    };
    assert_eq!(change(" one ", true).await.status, StatusCode::OK);
    assert_eq!(desk.get("/api/bans").await.json()["own"], json!(["ONE"]));
    assert_eq!(change("ONE", true).await.code(), "changed_meanwhile");
    for unknown in ["INDEX", "TWO"] {
        assert_eq!(change(unknown, true).await.json()["field"], "symbol", "{unknown}");
    }
    assert_eq!(change("ONE", false).await.status, StatusCode::OK);
    assert_eq!(change("ONE", false).await.code(), "changed_meanwhile");
    let list = desk.get("/api/underlyings").await.json()["underlyings"].clone();
    let symbols: Vec<_> = list.as_array().unwrap().iter().map(|u| u["symbol"].as_str().unwrap()).collect();
    assert_eq!(symbols, ["EURUSD", "INDEX", "ONE"]);
    let audit = office.signed_in("boss").await.get("/api/audit?action=bans.").await.json();
    let entries = audit["entries"].as_array().unwrap();
    assert_eq!(
        (entries.len(), &entries[0]["action"], &entries[1]["subject"]),
        (2, &json!("bans.removed"), &json!("ONE"))
    );
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn ad_hoc_funds_are_set_for_a_day_and_given_back_to_the_list(db: PgPool) {
    let office = with_clients(db).await;
    let desk = office.with_role(Role::RiskManager).await;
    let change = async |was: Value, now: Value| {
        let body = json!({ "client": "C1", "day": "2026-12-29", "was": was, "now": now });
        desk.ask(Method::PUT, "/api/funds", Some(body)).await
    };
    let first = async || desk.get("/api/funds").await.json()["clients"][0].clone();
    assert_eq!(first().await["ledger"], Value::Null, "nobody has entered funds");
    assert_eq!(change(Value::Null, json!("5000.50")).await.status, StatusCode::OK);
    let funds = first().await;
    assert_eq!((&funds["ad_hoc"], &funds["by_hand"]), (&json!("5000.5"), &json!("5000.5")));
    assert_eq!(change(Value::Null, json!("1")).await.code(), "changed_meanwhile");
    assert_eq!(change(json!("5000.5"), Value::Null).await.status, StatusCode::OK);
    assert_eq!(first().await["by_hand"], Value::Null);
    for wrong in ["ten", "1.234", "1e20"] {
        assert_eq!(change(Value::Null, json!(wrong)).await.json()["field"], "ad_hoc", "{wrong}");
    }
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn x3_a_trader_reads_the_alerts_of_the_own_clients_and_the_desk_acknowledges_them(db: PgPool) {
    let office = with_clients(db.clone()).await;
    sqlx::raw_sql(
        "INSERT INTO limits.alert (number, trading_day, reason, who, about, severity, message, raised_at, ended_at) VALUES
           (1, '2026-12-29', 'loss', 'C1', '', 'breach', 'Loss is too high', '2026-12-29 05:00Z', NULL),
           (2, '2026-12-29', 'net_exposure', 'C2', 'segment NSEFO', 'warning', 'Text', '2026-12-29 05:00Z', '2026-12-29 06:00Z'),
           (3, '2026-12-28', 'loss', 'C2', '', 'breach', 'Text', '2026-12-28 05:00Z', '2026-12-28 06:00Z'),
           (4, '2026-12-28', 'cross_trade', 'C2', '', 'warning', 'Sold to C1', '2026-12-28 05:00Z', '2026-12-28 06:00Z'),
           (5, '2026-12-28', 'rule 77', 'C1', '', 'warning', 'Text', '2026-12-28 05:00Z', '2026-12-28 06:00Z')",
    )
    .execute(&db)
    .await
    .unwrap();
    let numbers = |reply: Value| -> Vec<i64> {
        reply["alerts"].as_array().unwrap().iter().map(|a| a["number"].as_i64().unwrap()).collect()
    };
    let trader = office.with_role(Role::Trader).await;
    office.give_clients("one.trader", &["C2"]).await;
    let own = trader.get("/api/alerts").await.json();
    assert_eq!((&own["day"], &own["alerts"][0]["segment"]), (&json!("2026-12-29"), &json!("NSE F&O")));
    assert_eq!(numbers(own), [2]);
    assert_eq!(numbers(trader.get("/api/alerts?day=2026-12-28").await.json()), [3], "r2: 4 names another client");

    let waiting = trader.get("/api/alerts/waiting").await.json();
    assert_eq!(waiting, json!({ "breaches": 0, "warnings": 1 }), "one that has ended still waits");

    let desk = office.with_role(Role::RiskManager).await;
    assert_eq!(desk.get("/api/alerts/waiting").await.json(), json!({ "breaches": 1, "warnings": 1 }));
    let before = desk.get("/api/alerts?day=2026-12-28").await.json();
    let kinds: Vec<_> = (1..3).map(|at| before["alerts"][at]["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["Trade between two clients", "Rule of the desk"], "the rule has been removed");
    let seen = json!({ "day": "2026-12-29", "numbers": [1, 2], "comment": " Called " });
    assert_eq!(trader.ask(Method::POST, "/api/alerts/acknowledge", Some(seen.clone())).await.code(), "not_allowed");
    let reply = desk.ask(Method::POST, "/api/alerts/acknowledge", Some(seen.clone())).await;
    assert_eq!(reply.json(), json!({ "acknowledged": 2, "already": 0 }));
    let again = desk.ask(Method::POST, "/api/alerts/acknowledge", Some(seen)).await;
    assert_eq!(again.json(), json!({ "acknowledged": 0, "already": 2 }));
    assert_eq!(desk.get("/api/alerts/waiting").await.json(), json!({ "breaches": 0, "warnings": 0 }));
    let alert = &desk.get("/api/alerts").await.json()["alerts"][0];
    assert_eq!((&alert["comment"], &alert["is_unseen"]), (&json!("Called"), &json!(false)));
    assert_eq!((&alert["kind"], &alert["name"]), (&json!("Loss of the day"), &json!("First")));
    let missing = json!({ "day": "2026-12-28", "numbers": [1, 3] });
    assert_eq!(desk.ask(Method::POST, "/api/alerts/acknowledge", Some(missing)).await.code(), "not_there");
    let audit = office.signed_in("boss").await.get("/api/audit?action=alerts.").await.json();
    assert_eq!(audit["entries"].as_array().unwrap().len(), 1);
}

/// Trades of both clients and of an ID that nobody has, in a future and in a pair that is quoted in dollars.
const TRADES: &str = "
    INSERT INTO reference.client_trade_id (client_id, trade_id, segment)
        SELECT id, 'T' || code, NULL FROM reference.client;
    INSERT INTO reference.underlying (id, kind, symbol) VALUES (1, 'index', 'INDEX'), (2, 'currency', 'EURUSD');
    INSERT INTO reference.contract (id, segment, kind, underlying_id, symbol, expiry) VALUES
        (1, 'NSEFO', 'future', 1, 'INDEX', '2026-12-29'), (2, 'NSECD', 'future', 2, 'EURUSD', '2026-12-29');
    INSERT INTO reference.contract_version (contract_id, segment, first_day, token, lot_size, multiplier, units) VALUES
        (1, 'NSEFO', '2026-12-24', 1, 65, 1, 1), (2, 'NSECD', '2026-12-24', 2, 1, 1000, 1000);
    INSERT INTO trades.source (name, segment, trading_day, problem) VALUES
        ('One', 'NSEFO', '2026-12-29', NULL), ('Two', 'NSECD', '2026-12-29', 'two.txt is not there');
    INSERT INTO trades.source_file (id, source, trading_day, file_name, settings_hash, read_bytes, read_lines, start_hash, end_hash)
        VALUES (1, 'One', '2026-12-29', 'one.txt', '', 9, 6, '', '');
    INSERT INTO trades.trade (id, file_id, line, trading_day, contract_id, trade_number, trade_id, side, quantity, price,
                              traded_at, standing, change_number) VALUES
        (1, 1, 1, '2026-12-29', 1, '71', 'TC1', 'buy', 65, 100.50, '2026-12-29 04:00Z', 'counts', 1),
        (2, 1, 2, '2026-12-29', 1, '72', 'C2', 'sell', 65, 101, NULL, 'counts', 2),
        (3, 1, 3, '2026-12-29', 2, '73', 'XX', 'buy', 1, 1.05, '2026-12-29 04:00Z', 'counts', 3),
        (4, 1, 4, '2026-12-29', 1, '71', 'TC1', 'buy', 60, 100.50, '2026-12-29 04:00Z', 'repeat', 4);
    INSERT INTO trades.left_out (file_id, line, text, reason, waits_as_trade_id) VALUES
        (1, 5, '5,ABCDE1234F,x', 'no price', NULL), (1, 6, '6,NEW', 'nobody knows the contract NEW', 'TC1');
    INSERT INTO positions.opening (trading_day) VALUES ('2026-12-29');
    INSERT INTO positions.opening_left_out (trading_day, line, client, contract, reason) VALUES
        ('2026-12-29', 3, 'C1', 'OLD', 'not known');
    UPDATE trades.last_change SET number = 4";

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn x3_the_trades_of_the_day_come_whole_and_then_as_changes_and_a_trader_gets_the_own(db: PgPool) {
    let office = with_clients(db.clone()).await;
    sqlx::raw_sql(TRADES).execute(&db).await.unwrap();
    let desk = office.with_role(Role::Operations).await;
    let ids = |of: &Value| -> Vec<i64> { of.as_array().unwrap().iter().map(|t| t["id"].as_i64().unwrap()).collect() };
    let whole = desk.get("/api/trades").await.json();
    assert_eq!((ids(&whole["trades"]), &whole["is_start"], &whole["last"]), (vec![1, 2, 3], &json!(true), &json!(4)));
    let first = json!({ "id": 1, "at": "2026-12-29T04:00:00Z", "source": "One", "client": "C1", "trade_id": "TC1",
        "contract": 1, "side": "Buy", "quantity": 65, "price": "100.5", "number": "71" });
    assert_eq!(whole["trades"][0], first);
    assert_eq!((&whole["trades"][1]["client"], &whole["trades"][2]["client"]), (&json!("C2"), &Value::Null));
    let worth: Vec<_> = (0..2).map(|at| whole["contracts"][at]["rupees_per_point"].clone()).collect();
    assert_eq!(worth, [json!("1"), Value::Null], "l5: a price in dollars has no value in rupees");

    let trader = office.with_role(Role::Trader).await;
    office.give_clients("one.trader", &["C2"]).await;
    let own = trader.get("/api/trades").await.json();
    assert_eq!((ids(&own["trades"]), ids(&own["contracts"])), (vec![2], vec![1]));

    let next = |of: &Value, after: i64| format!("/api/trades?list={}&after={after}", of["list"].as_str().unwrap());
    let nothing = desk.get(&next(&whole, 4)).await.json();
    assert_eq!((&nothing["is_start"], &nothing["trades"], &nothing["last"]), (&json!(false), &json!([]), &json!(4)));
    let change = "UPDATE trades.trade SET standing = 'replaced', change_number = 5 WHERE id = 1;
                  UPDATE trades.trade SET standing = 'counts', change_number = 6 WHERE id = 4;
                  UPDATE trades.last_change SET number = 6";
    sqlx::raw_sql(change).execute(&db).await.unwrap();
    let news = desk.get(&next(&whole, 4)).await.json();
    assert_eq!((ids(&news["trades"]), &news["gone"], &news["last"]), (vec![4], &json!([1]), &json!(6)));
    let others = trader.get(&next(&own, 4)).await.json();
    assert_eq!((&others["trades"], &others["gone"], &others["last"]), (&json!([]), &json!([]), &json!(6)));

    office.give_clients("one.trader", &["C1", "C2"]).await;
    let more = trader.get(&next(&own, 6)).await.json();
    assert_eq!((ids(&more["trades"]), &more["is_start"]), (vec![2, 4], &json!(true)), "another client, another list");
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn the_desk_sees_how_far_every_order_system_is_read_and_what_was_left_out(db: PgPool) {
    let office = with_clients(db.clone()).await;
    let desk = office.with_role(Role::Operations).await;
    assert_eq!(desk.get("/api/order-systems").await.json()["sources"], json!([]));
    sqlx::raw_sql(TRADES).execute(&db).await.unwrap();
    let state = desk.get("/api/order-systems").await.json();
    let (one, two) = (&state["sources"][0], &state["sources"][1]);
    let counts =
        ["lines", "trades", "repeats", "without_time", "waiting", "left_out"].map(|k| one[k].as_i64().unwrap());
    assert_eq!((counts, &one["last_trade_at"]), ([6, 3, 1, 1, 1, 1], &json!("2026-12-29T04:00:00Z")));
    assert_eq!((&two["problem"], &two["file"]), (&json!("two.txt is not there"), &Value::Null));
    let lines = state["left_out"].as_array().unwrap();
    let texts: Vec<_> =
        lines.iter().map(|l| (l["text"].as_str().unwrap(), l["is_waiting"].as_bool().unwrap())).collect();
    assert_eq!(texts, [("5,******234F,x", false), ("6,NEW", true)], "a4: a PAN shows its last four characters");
    let different = &state["different"][0];
    assert_eq!((&different["quantity"], &different["other_quantity"]), (&json!(65), &json!(60)));
    assert_eq!(different["contract"], "INDEX 29 Dec 2026 future");
    assert_eq!(state["opening"], json!([{ "line": 3, "client": "C1", "contract": "OLD", "reason": "not known" }]));
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn a1_the_audit_log_can_be_read_by_action_and_time(db: PgPool) {
    let office = Office::new(db).await;
    let boss = office.signed_in("boss").await;
    let all = boss.get("/api/audit").await.json();
    assert_eq!(all["entries"].as_array().unwrap().len(), 2);
    assert_eq!((&all["entries"][0]["action_name"], &all["has_more"]), (&json!("Signed in"), &json!(false)));
    assert_eq!(all["entries"][0]["trace"].as_str().unwrap().len(), 32);
    let users = boss.get("/api/audit?action=user.").await.json();
    assert_eq!(users["entries"][0]["action"], "user.added");
    let later = boss.get("/api/audit?from=2999-01-01T00:00:00Z").await.json();
    assert_eq!(later["entries"], json!([]));
    assert_eq!(boss.get("/api/audit?from=yesterday").await.status, StatusCode::BAD_REQUEST);
    let choices = boss.get("/api/audit/choices").await.json();
    assert_eq!(choices["users"], json!(["boss"]));
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn an_export_is_a_file_and_is_written_down(db: PgPool) {
    let office = Office::new(db).await;
    let boss = office.signed_in("boss").await;
    let table = json!({
        "format": "csv", "filename": "positions", "rows": [["C001", "1.5"]],
        "columns": [{ "caption": "Client", "type": "text" }, { "caption": "MTM", "type": "number", "decimals": 2 }],
    });
    let file = boss.ask(Method::POST, "/api/export", Some(table)).await;
    assert_eq!(String::from_utf8(file.body).unwrap(), "\u{feff}Client,MTM\r\nC001,1.50\r\n");
    assert_eq!(file.headers["content-disposition"], "attachment; filename=\"positions.csv\"");
    let entry = &boss.get("/api/audit?action=table.exported").await.json()["entries"][0];
    assert_eq!((&entry["subject"], &entry["after"]["rows"]), (&json!("positions.csv"), &json!(1)));
    let uneven = json!({ "format": "csv", "filename": "x", "columns": [], "rows": [[1]] });
    assert_eq!(boss.ask(Method::POST, "/api/export", Some(uneven)).await.code(), "unusable");
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn the_screens_come_for_every_address_and_only_their_parts_are_kept(db: PgPool) {
    let folder = std::env::temp_dir().join(format!("screens-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("assets")).unwrap();
    std::fs::write(folder.join("index.html"), "<html>page</html>").unwrap();
    std::fs::write(folder.join("assets/app-1.js"), "run()").unwrap();
    let office = Office::with_screens(db.clone(), folder.clone()).await;
    let browser = office.browser();
    for path in ["/", "/users", "/assets/app-0.js"] {
        let page = browser.get(path).await;
        assert_eq!((page.status, page.body.as_slice()), (StatusCode::OK, &b"<html>page</html>"[..]), "{path}");
        assert_eq!(page.headers[CACHE_CONTROL], "no-cache");
        assert!(page.headers[CONTENT_SECURITY_POLICY].to_str().unwrap().contains("script-src 'self'"));
    }
    let part = browser.get("/assets/app-1.js").await;
    assert_eq!(part.body, b"run()");
    assert!(part.headers[CACHE_CONTROL].to_str().unwrap().contains("immutable"));
    assert_eq!(browser.get("/api/session").await.headers[CACHE_CONTROL], "no-store");
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(Office::with_screens(db, folder).await.browser().get("/").await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn e1_without_the_database_the_reason_is_plain(db: PgPool) {
    let office = Office::new(db).await;
    let boss = office.signed_in("boss").await;
    office.shared.database.close().await;
    let reply = boss.get("/api/audit").await;
    assert_eq!((reply.status, reply.code().as_str()), (StatusCode::SERVICE_UNAVAILABLE, "no_database"));
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn e2_a4_a_client_is_changed_as_it_was_seen_and_its_pan_stays_hidden(db: PgPool) {
    let office = Office::new(db.clone()).await;
    let desk = office.with_role(Role::Operations).await;
    let save = async |path: &str, was: Value, now: Value| {
        desk.ask(Method::PUT, path, Some(json!({ "was": was, "now": now }))).await
    };
    let (path, none) = ("/api/clients", Value::Null);
    let new = json!({ "code": "c1", "name": "First", "status": "open", "pan": "abcde1234f", "broker_account": null,
        "trade_ids": "t1, mcx:T2" });
    assert_eq!(save(path, none.clone(), new.clone()).await.status, StatusCode::OK);
    let first = async || desk.get(path).await.json()["clients"][0].clone();
    let seen = first().await;
    let expected = json!({ "code": "C1", "name": "First", "status": "open", "pan": "…234F", "broker_account": null,
        "trade_ids": "T1 MCX:T2" });
    assert_eq!(seen, expected);
    assert_eq!(save(path, none.clone(), new).await.json()["field"], "code", "the code is taken");

    let mut named = seen.clone();
    named["name"] = json!("Another name");
    assert_eq!(save(path, seen.clone(), named.clone()).await.status, StatusCode::OK);
    let pan: String = sqlx::query_scalar("SELECT pan FROM reference.client").fetch_one(&db).await.unwrap();
    assert_eq!(pan, "ABCDE1234F", "nobody typed another one");
    assert_eq!(save(path, seen, named.clone()).await.code(), "changed_meanwhile");
    for (field, text) in [("code", "C2"), ("name", " "), ("status", "new"), ("pan", "234F"), ("trade_ids", "XYZ:T1")] {
        let mut wrong = named.clone();
        wrong[field] = json!(text);
        assert_eq!(save(path, named.clone(), wrong).await.json()["field"], field);
    }
    let mut under = named.clone();
    (under["pan"], under["broker_account"]) = (none.clone(), json!("B1"));
    let refused = save(path, named.clone(), under.clone()).await.json();
    assert_eq!(refused["message"], "Client C1: there is no broker account B1.");
    let account = json!({ "code": "B1", "name": "House", "pan": "FGHIJ5678K", "cross_margin": true });
    assert_eq!(save("/api/broker-accounts", none, account).await.status, StatusCode::OK);
    assert_eq!(save(path, named, under).await.status, StatusCode::OK);
    assert_eq!(first().await["broker_account"], "B1");

    let audit = office.signed_in("boss").await.get("/api/audit?action=clients.").await;
    let text = String::from_utf8(audit.body.clone()).unwrap();
    assert!(!text.contains("ABCDE1234F") && !text.contains("FGHIJ5678K"), "a4: {text}");
    let entries = &audit.json()["entries"];
    assert_eq!((&entries[0]["before"]["PAN"], &entries[0]["after"]["PAN"]), (&json!("…234F"), &Value::Null));
    assert_eq!(entries[1]["action_name"], "Broker account saved");
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn a_list_of_clients_says_what_it_would_change_before_it_does(db: PgPool) {
    let office = Office::new(db).await;
    let desk = office.with_role(Role::Operations).await;
    let load = async |lines: &str, is_trial: bool| {
        let text = format!("code,name,status,pan,broker_account,trade_ids\n{lines}");
        desk.ask(Method::POST, "/api/clients/list", Some(json!({ "text": text, "is_trial": is_trial }))).await
    };
    let count = async || desk.get("/api/clients").await.json()["clients"].as_array().unwrap().len();
    let first = "C1,First,open,ABCDE1234F,,T1\nC2,Second,open,ABCDE1235F,,T2\nC3,Third,open,x,,T3\n";
    let trial = load(first, true).await.json();
    assert_eq!((&trial["new"], count().await), (&json!(["C1", "C2"]), 0), "a trial stores nothing");
    let refused = json!([{ "reason": "The PAN is not valid.", "lines": 1, "first_line": 4 }]);
    assert_eq!(trial["refused"], refused);
    assert_eq!((load(first, false).await.json()["new"].clone(), count().await), (json!(["C1", "C2"]), 2));

    let next = load("C1,First,closed,,,\nC4,Fourth,open,ABCDE1236F,,T4\n", false).await.json();
    let counts = (&next["new"], &next["changed"], &next["unchanged"], &next["not_listed"]);
    assert_eq!(counts, (&json!(["C4"]), &json!(["C1"]), &json!(0), &json!(1)));
    let taken = "C5,Fifth,open,ABCDE1236F,,T5\n";
    let problem = "Client C4 and client C5 both have the PAN ending in …236F.";
    assert_eq!(load(taken, true).await.json()["problems"], json!([problem]));
    assert_eq!(load(taken, false).await.json()["message"], problem);
    let wrong = json!({ "text": "code,name\n", "is_trial": true });
    let reply = desk.ask(Method::POST, "/api/clients/list", Some(wrong)).await;
    assert_eq!(reply.json()["message"], "The file has no column status.");

    let audit = office.signed_in("boss").await.get("/api/audit?action=clients.").await.json();
    let entries = audit["entries"].as_array().unwrap();
    assert_eq!((entries.len(), &entries[0]["subject"]), (2, &json!("1 new, 1 changed")));
    let status = |side: &str| entries[0][side]["C1"]["Status"].clone();
    assert_eq!((status("before"), status("after")), (json!("open"), json!("closed")));
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn who_trades_without_being_in_the_client_list_is_named(db: PgPool) {
    let office = with_clients(db.clone()).await;
    let desk = office.with_role(Role::Operations).await;
    assert_eq!(desk.get("/api/clients/unknown").await.json(), json!({ "unknown": [] }));
    sqlx::raw_sql(TRADES).execute(&db).await.unwrap();
    let more = "INSERT INTO positions.opening_line (trading_day, client, contract_id, quantity, cost) VALUES
                    ('2026-12-29', 'C1', 1, 65, 0), ('2026-12-29', 'XX', 1, 65, 0), ('2026-12-29', 'YY', 1, 65, 0);
                UPDATE reference.client_trade_id SET segment = 'MCX' WHERE trade_id = 'TC1'";
    sqlx::raw_sql(more).execute(&db).await.unwrap();
    let unknown = desk.get("/api/clients/unknown").await.json()["unknown"].clone();
    let at = "2026-12-29T04:00:00Z";
    let expected = json!([
        { "id": "TC1", "segments": ["NSEFO"], "trades": 1, "last_trade_at": at, "sources": ["One"], "positions": 0 },
        { "id": "XX", "segments": ["NSECD"], "trades": 1, "last_trade_at": at, "sources": ["One"], "positions": 1 },
        { "id": "YY", "segments": [], "trades": 0, "last_trade_at": null, "sources": [], "positions": 1 }
    ]);
    assert_eq!(unknown, expected);
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn everybody_can_look_up_contracts_and_holidays(db: PgPool) {
    let office = with_clients(db.clone()).await;
    let trader = office.with_role(Role::Trader).await;
    sqlx::raw_sql(TRADES).execute(&db).await.unwrap();
    let more = "INSERT INTO reference.market_calendar (segment, date, closure, occasion) VALUES
                    ('MCX', '2026-12-25', 'morning', 'Christmas'), ('NSEFO', '2026-12-25', 'full', 'Christmas')";
    sqlx::raw_sql(more).execute(&db).await.unwrap();

    let day = |contracts| json!({ "days": ["2026-12-29"], "day": "2026-12-29", "segments": contracts });
    let one = json!([{ "segment": "NSEFO", "contracts": 1 }]);
    assert_eq!(trader.get("/api/contracts/day").await.json(), day(one), "the other segment has no loaded day");
    assert_eq!(trader.get("/api/contracts/day?day=2026-12-29").await.json()["segments"][0]["contracts"], 1);
    let found = trader.get("/api/contracts?day=2026-12-29&segment=NSEFO&words=index%20fut").await.json();
    assert_eq!(found["found"], found["contracts"].as_array().unwrap().len(), "{found}");
    assert_eq!(found["contracts"][0]["kind"], "Future");
    let reply = trader.get("/api/contracts?day=2026-12-29&segment=XYZ").await;
    assert_eq!((reply.status, reply.code()), (StatusCode::BAD_REQUEST, "unusable".into()));

    let holiday = |segment, closure| json!({ "date": "2026-12-25", "segment": segment, "occasion": "Christmas", "closure": closure });
    let holidays = json!([holiday("NSEFO", "full"), holiday("MCX", "morning")]);
    assert_eq!(trader.get("/api/calendar").await.json()["holidays"], holidays);
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn the_desk_sees_how_a_day_stands_and_asks_for_it_to_be_loaded(db: PgPool) {
    let office = Office::new(db.clone()).await;
    let desk = office.with_role(Role::Operations).await;
    let nothing = desk.get("/api/day-load").await.json();
    let day = nothing["day"].clone();
    assert_eq!(
        (&nothing["can_load"], &nothing["standing"], &nothing["request"]),
        (&true.into(), &Value::Null, &Value::Null)
    );
    assert!(nothing["days"].as_array().unwrap().contains(&day), "it can be picked before anything is there: {nothing}");

    let report = json!({ "day": "2026-12-01", "unused": [], "warnings": [],
        "segments": [{ "segment": "MCX", "state": "NotReady", "notes": ["its contracts are missing"] }],
        "files": [{ "what": "Funds", "file_name": "funds.csv", "outcome": "Refused", "notes": ["too short"] }] });
    sqlx::query("INSERT INTO day_cycle.day_report (trading_day, report) VALUES ('2026-12-01', $1::text::jsonb)")
        .bind(report.to_string())
        .execute(&db)
        .await
        .unwrap();
    let old = desk.get("/api/day-load?day=2026-12-01").await.json();
    assert_eq!(
        old["standing"]["missing"],
        json!(["Funds refused: too short (funds.csv)", "MCX: its contracts are missing"])
    );
    assert_eq!((&old["standing"]["files"][0]["outcome"], &old["can_load"]), (&"refused".into(), &false.into()));

    let ask = async |day: &Value, is_doubtful: bool| {
        desk.ask(Method::POST, "/api/day-load", Some(json!({ "day": day, "is_doubtful": is_doubtful }))).await
    };
    assert_eq!(ask(&"2026-12-01".into(), false).await.code(), "unusable", "an earlier day stays as it is");
    assert_eq!(ask(&day, false).await.status, StatusCode::OK);
    assert_eq!(ask(&day, true).await.status, StatusCode::OK);
    let asked = desk.get("/api/day-load").await.json()["request"].clone();
    assert_eq!(
        (&asked["wish"], &asked["started_at"], &asked["answer"]),
        (&"load_doubtful".into(), &Value::Null, &Value::Null)
    );
    let audit = office.signed_in("boss").await.get("/api/audit?action=days.").await.json();
    assert_eq!(audit["entries"].as_array().unwrap().len(), 2);
    assert_eq!(desk.get("/api/runs").await.json(), json!({ "runs": [] }));
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn the_desk_sees_how_the_broker_s_file_differs_and_opens_a_day_without_it(db: PgPool) {
    let office = with_clients(db.clone()).await;
    let desk = office.with_role(Role::Operations).await;
    let nothing = desk.get("/api/opening").await.json();
    assert_eq!((&nothing["opened_by"], &nothing["can_open_from_own"]), (&Value::Null, &false.into()));
    assert_eq!(
        desk.get("/api/endings").await.json(),
        json!({ "days": [], "day": null, "not_closed": [], "lines": [] })
    );

    let day: jiff::civil::Date = nothing["day"].as_str().unwrap().parse().unwrap();
    let calendar = reference::calendar(&mut db.acquire().await.unwrap()).await.unwrap();
    let before = calendar.previous_trading_day(kernel::Segment::NseFo, day);
    let held = format!(
        "INSERT INTO reference.underlying (id, kind, symbol) VALUES (9, 'index', 'INDEX');
         INSERT INTO reference.contract (id, segment, kind, underlying_id, symbol, expiry) VALUES
             (5, 'NSEFO', 'future', 9, 'INDEX', '{before}'), (6, 'NSEFO', 'future', 9, 'INDEX', '2999-12-31');
         INSERT INTO reference.contract_version (contract_id, segment, first_day, token, lot_size, multiplier, units) VALUES
             (5, 'NSEFO', '{before}', 1, 25, 1, 1), (6, 'NSEFO', '{before}', 2, 25, 1, 1);
         INSERT INTO reference.trading_day (segment, date, state) VALUES ('NSEFO', '{before}', 'ready')
             ON CONFLICT DO NOTHING;
         INSERT INTO positions.closing (trading_day, segment, made_from) VALUES ('{before}', 'NSEFO', '');
         INSERT INTO positions.closing_line (trading_day, segment, client, contract_id, quantity, bought, sold, paid) VALUES
             ('{before}', 'NSEFO', 'C1', 5, 50, 0, 0, 1000), ('{before}', 'NSEFO', 'C1', 6, -75, 0, 0, -1500)"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(held)).execute(&db).await.unwrap();
    let open = async || desk.ask(Method::POST, "/api/opening", Some(json!({ "day": day }))).await;
    let seen = desk.get("/api/opening").await.json();
    let closed = json!([{ "segment": "NSEFO", "day": before }]);
    assert_eq!((&seen["can_open_from_own"], &seen["closed"], &seen["not_closed"]), (&true.into(), &closed, &json!([])));
    assert_eq!(open().await.status, StatusCode::OK);
    let asked = desk.get("/api/day-load").await.json()["request"].clone();
    assert_eq!((&asked["wish"], &asked["ended_at"]), (&"open_from_own".into(), &Value::Null));

    let ended = desk.get("/api/endings").await.json();
    let line = &ended["lines"][0];
    assert_eq!((&ended["day"], &line["contract_id"], &line["becomes"]), (&json!(before), &5.into(), &"unknown".into()));
    assert_eq!(ended["not_closed"], json!([]));

    let file = format!(
        "INSERT INTO positions.opening (trading_day) VALUES ('{day}');
         INSERT INTO positions.opening_line (trading_day, client, contract_id, quantity, cost) VALUES ('{day}', 'C1', 6, -50, -1000)"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(file)).execute(&db).await.unwrap();
    let seen = desk.get("/api/opening").await.json();
    let difference = json!({ "client": "C1", "contract_id": 6, "contract": "INDEX 31 Dec 2999 future", "segment": "NSEFO",
        "kind": "quantity", "ours": -75, "brokers": -50, "our_cost": "-1500", "brokers_cost": "-1000" });
    assert_eq!((&seen["compared"], &seen["differences"]), (&1.into(), &json!([difference])));
    assert_eq!((&seen["opened_by"], &seen["can_open_from_own"]), (&"broker".into(), &false.into()));
    assert_eq!(open().await.code(), "unusable", "the broker's file is never replaced");
    let audit = office.signed_in("boss").await.get("/api/audit?action=days.own_opening_asked").await.json();
    assert_eq!(audit["entries"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn e2_a_special_session_is_one_line_for_its_segments_and_changes_as_it_was_seen(db: PgPool) {
    let office = Office::new(db.clone()).await;
    let desk = office.with_role(Role::Operations).await;
    let change = async |was: &Value, now: &Value| {
        desk.ask(Method::PUT, "/api/special-sessions", Some(json!({ "was": was, "now": now }))).await
    };
    let line = |segments: &str, close: &str| json!({ "date": "2999-11-08", "segments": segments, "open": "18:00", "close": close, "occasion": "Diwali" });
    let (first, later) = (line("NSECM NSEFO", "19:00"), line("NSECM NSEFO MCX", "19:30"));
    let version = async || reference::data_version(&mut db.acquire().await.unwrap()).await.unwrap();
    let before = version().await;
    assert_eq!(change(&Value::Null, &first).await.status, StatusCode::OK);
    let entered = version().await;
    assert!(entered > before, "the other programs have to read the hours again");
    let taken = change(&Value::Null, &line("NSEFO", "20:00")).await.json();
    assert_eq!(version().await, entered, "nothing was changed");
    assert_eq!(taken["message"], "NSE F&O has a special session on this day already. Change that one.");
    assert_eq!(change(&first, &later).await.status, StatusCode::OK);
    assert_eq!(change(&first, &Value::Null).await.code(), "changed_meanwhile");
    let trader = office.with_role(Role::Trader).await;
    assert_eq!(trader.get("/api/special-sessions").await.json(), json!({ "lines": [later] }));
    assert_eq!(change(&later, &line("MCX", "17:00")).await.json()["field"], "close");
    let mut over = later.clone();
    over["date"] = "2026-11-08".into();
    assert_eq!(change(&later, &over).await.json()["field"], "date", "a day that is over stays as it is");
    assert_eq!(change(&later, &Value::Null).await.status, StatusCode::OK);
    assert_eq!(trader.get("/api/special-sessions").await.json(), json!({ "lines": [] }));
    let audit = office.signed_in("boss").await.get("/api/audit?action=days.").await.json();
    assert_eq!(audit["entries"].as_array().unwrap().len(), 3);
    assert_eq!(audit["entries"][1]["after"]["Segments"], "NSE cash, NSE F&O, MCX");
}

/// Core with a few margins.
struct SomeMargins;

impl MarginSource for SomeMargins {
    fn explain(&self, code: &str) -> Result<String, String> {
        if code == "C1" {
            Ok("the steps of C1".into())
        } else {
            Err(format!("nobody with positions has the code {code}"))
        }
    }

    fn deliveries(&self) -> Result<Vec<Delivery>, String> {
        let of = |client: &str, price: Option<&str>| Delivery {
            client: client.into(),
            segment: "NSEFO".into(),
            underlying: "SHARE".into(),
            expiry: "2026-12-29".into(),
            step: "20".into(),
            price: price.map(String::from),
            ..Delivery::default()
        };
        Ok(vec![of("C1", Some("100.5")), of("C2", None)])
    }

    fn lot_margins(&self, contracts: &[i64]) -> Result<Vec<LotMargin>, String> {
        let bought = LotSide { total: "150".into(), span: "100".into(), exposure: "50".into(), ..LotSide::default() };
        let sold = LotSide { missing: "the contract has no price".into(), ..LotSide::default() };
        let lot = |contract| LotMargin {
            contract,
            value: Some("1000".into()),
            bought: Some(bought.clone()),
            sold: Some(sold.clone()),
        };
        Ok(contracts.iter().copied().filter(|id| *id == 1).map(lot).collect())
    }
}

/// Core with a price of the contract 1 and of no other.
struct SomePrices;

impl PriceSource for SomePrices {
    fn find(&self, _: &FindQuotesRequest) -> Result<FindQuotesResponse, String> {
        Err("nobody asks for this here".into())
    }

    fn list(&self, contracts: &[i64]) -> Result<Vec<ListedQuote>, String> {
        let quote = Quote { last: Some("100.5".into()), traded_today: true, ..Quote::default() };
        let line = |contract| ListedQuote { contract, quote: Some(quote.clone()), ..ListedQuote::default() };
        Ok(contracts.iter().copied().filter(|id| *id == 1).map(line).collect())
    }
}

/// One contract for each client who is asked for, and in it what the scenarios do to the price.
fn some_gains(asked: &FindGainsRequest) -> Result<FindGainsResponse, String> {
    let gains: Vec<f64> = asked.scenarios.iter().map(|s| s.usual.unwrap().price / 3.0).collect();
    let known = |contract| ContractGains { contract, is_known: true, gains: gains.clone() };
    let unknown = ContractGains { contract: 7, ..ContractGains::default() };
    let all =
        if asked.of_everybody { vec![known(1), unknown] } else { asked.clients.iter().map(|_| known(1)).collect() };
    Ok(FindGainsResponse { day: "2026-12-29".into(), all })
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn r2_x3_everybody_sees_the_steps_and_deliveries_of_the_own_clients(db: PgPool) {
    sqlx::raw_sql(CLIENTS).execute(&db).await.unwrap();
    sqlx::raw_sql(TRADES).execute(&db).await.unwrap();
    let folder = std::env::temp_dir().join(format!("web-margins-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let socket = folder.join("core.sock");
    let incoming = rpc::listen(&socket).unwrap();
    let core = tonic::transport::Server::builder()
        .add_service(rpc::margins::server(SomeMargins))
        .add_service(rpc::prices::server(SomePrices))
        .add_service(rpc::scenarios::server(Arc::new(some_gains)));
    tokio::spawn(core.serve_with_incoming(incoming));
    let office = Office::beside(db, "/nowhere".into(), socket).await;
    let desk = office.with_role(Role::RiskManager).await;
    let trader = office.with_role(Role::Trader).await;
    office.give_clients("one.trader", &["C1"]).await;

    let steps = json!({ "text": "the steps of C1" });
    assert_eq!(desk.get("/api/margin-steps/C1").await.json(), steps);
    assert_eq!(trader.get("/api/margin-steps/c1").await.json(), steps);
    assert_eq!(trader.get("/api/margin-steps/C2").await.code(), "not_there");
    let nobody = desk.get("/api/margin-steps/C2").await;
    assert_eq!((nobody.status, nobody.code().as_str()), (StatusCode::CONFLICT, "refused"));
    assert_eq!(nobody.json()["message"], "Nobody with positions has the code C2.");

    let names = async |browser: &Browser| {
        let deliveries = browser.get("/api/deliveries").await.json()["deliveries"].clone();
        deliveries.as_array().unwrap().iter().map(|d| d["name"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(names(&desk).await, ["First", "Second"]);
    assert_eq!(names(&trader).await, ["First"]);

    let lots = trader.get("/api/lot-margins?segment=NSEFO&words=index").await.json();
    assert_eq!((&lots["day"], &lots["found"]), (&json!("2026-12-29"), &json!(1)));
    let line = &lots["contracts"][0];
    assert_eq!((&line["lot_size"], &line["bought"]["total"]), (&json!(65), &json!("150")));
    assert_eq!(line["sold"]["missing"], "the contract has no price");
    assert_eq!(line["sold"]["total"], Value::Null, "e4: never zero");

    let quotes = trader.get("/api/quotes?contracts=7,1").await.json()["quotes"].clone();
    assert_eq!(quotes.as_array().unwrap().len(), 1, "the day does not have the other one");
    assert_eq!((&quotes[0]["contract"], &quotes[0]["last"]), (&json!(1), &json!("100.5")));
    assert_eq!(quotes[0]["official_close"], Value::Null);
    let many = (0..201).map(|id| id.to_string()).collect::<Vec<_>>().join(",");
    for (path, code) in
        [(format!("/api/quotes?contracts={many}"), "unusable"), ("/api/quotes?contracts=x".into(), "not_there")]
    {
        assert_eq!(trader.get(&path).await.code(), code);
    }

    let gains = async |browser: &Browser| browser.get("/api/scenarios/gains").await.json();
    let of_all = gains(&desk).await;
    assert_eq!(
        of_all["scenarios"][0],
        json!({ "name": "Large fall", "price": "-10", "volatility": "0", "counts": "yes" })
    );
    assert_eq!(
        of_all["contracts"][0],
        json!({ "contract": 1, "gains": [-0.033_333, -0.016_667, 0.016_667, 0.033_333] })
    );
    assert_eq!(of_all["contracts"][1], json!({ "contract": 7, "gains": null }), "l5: never zero");
    assert_eq!(gains(&trader).await["contracts"].as_array().unwrap().len(), 1, "of the only client");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn e1_without_core_the_margins_are_not_possible_now(db: PgPool) {
    let office = with_clients(db).await;
    let desk = office.with_role(Role::RiskManager).await;
    for path in [
        "/api/margin-steps/C1",
        "/api/deliveries",
        "/api/lot-margins",
        "/api/quotes?contracts=1",
        "/api/scenarios/gains",
    ] {
        let reply = desk.get(path).await;
        assert_eq!((reply.status, reply.code().as_str()), (StatusCode::SERVICE_UNAVAILABLE, "no_core"), "{path}");
        assert!(reply.json()["message"].as_str().unwrap().contains("the calculation does not answer"));
    }
}

const KEPT_MARGINS: &str = "
    INSERT INTO reference.trading_day (segment, date, state) VALUES ('NSEFO', '2026-12-28', 'ready');
    INSERT INTO margin.peak (trading_day, client, segment, margin, reached_at, is_complete, file_name) VALUES
        ('2026-12-28', 'C1', 'ALL', 1000.50, '2026-12-28 05:00Z', true, NULL),
        ('2026-12-28', 'C1', 'NSEFO', 900, '2026-12-28 06:00Z', false, 'one.spn'),
        ('2026-12-28', 'C2', 'ALL', 500, '2026-12-28 05:00Z', true, NULL),
        ('2026-12-28', 'C2', 'NSEFO', 0, '2026-12-28 05:00Z', false, NULL);
    INSERT INTO margin.sample (trading_day, number, kind, planned_for, taken_at) VALUES
        ('2026-12-28', 1, 'random', '2026-12-28 05:00Z', '2026-12-28 05:00Z'),
        ('2026-12-28', 2, 'random', '2026-12-28 07:00Z', NULL),
        ('2026-12-28', 3, 'close', '2026-12-28 10:00Z', '2026-12-28 10:00Z');
    INSERT INTO margin.sample_margin (trading_day, number, client, segment, span, exposure, additional, tender, cash,
                                      delivery, is_complete, was_open) VALUES
        ('2026-12-28', 1, 'C1', 'NSEFO', 600, 200, 0, 0, 0, 0, true, true),
        ('2026-12-28', 1, 'C1', 'NSECM', 0, 0, 0, 0, 100, 0, false, true);
    INSERT INTO reference.client_funds (trading_day, client_id, ledger, ad_hoc)
        SELECT '2026-12-28', id, 500, 200.25 FROM reference.client";

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn r12_r13_the_kept_margins_of_a_day_stand_beside_the_funds(db: PgPool) {
    let office = with_clients(db.clone()).await;
    sqlx::raw_sql(KEPT_MARGINS).execute(&db).await.unwrap();
    let desk = office.with_role(Role::RiskManager).await;
    let kept = desk.get("/api/kept-margins?day=2026-12-28").await.json();
    assert_eq!(kept["days"], json!(["2026-12-29", "2026-12-28"]));
    let missed: Vec<_> = kept["moments"].as_array().unwrap().iter().map(|m| m["is_missed"].clone()).collect();
    assert_eq!(missed, [json!(false), json!(true), json!(false)]);
    assert_eq!(kept["moments"][2]["is_close"], true);
    let first = json!({
        "who": "C1", "is_account": false, "name": "First",
        "peak": { "margin": "1000.5", "at": "2026-12-28T05:00:00Z", "is_complete": true, "file": null },
        "funds": "700.25", "shortfall": "300.25",
        "samples": [{ "margin": "900", "is_complete": false }, null, null]
    });
    assert_eq!(kept["clients"][0], first);
    assert_eq!(kept["clients"][1]["shortfall"], Value::Null, "the funds cover all of it");

    let one = desk.get("/api/kept-margins?day=2026-12-28&segment=NSEFO").await.json();
    assert_eq!(one["clients"][1]["peak"]["margin"], Value::Null, "e4: nothing could be calculated");
    assert_eq!(one["clients"][0]["peak"]["file"], "one.spn");
    assert_eq!(one["clients"][0]["samples"][0], json!({ "margin": "800", "is_complete": true }));
    assert_eq!(one["clients"][0]["shortfall"], Value::Null, "the funds stand for all segments");
    assert_eq!(desk.get("/api/kept-margins").await.json()["day"], "2026-12-29");

    let trader = office.with_role(Role::Trader).await;
    office.give_clients("one.trader", &["C2"]).await;
    let own = trader.get("/api/kept-margins?day=2026-12-28").await.json();
    assert_eq!((own["clients"].as_array().unwrap().len(), &own["clients"][0]["who"]), (1, &json!("C2")));
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn x3_the_results_of_the_month_name_every_trading_day_and_count_only_the_clients_of_the_person(db: PgPool) {
    let office = with_clients(db.clone()).await;
    sqlx::raw_sql(
        "INSERT INTO positions.closing (trading_day, segment, made_from)
             SELECT '2026-12-24'::date, unnest(ARRAY['NSECM', 'NSEFO', 'NSECD', 'BSECM', 'BSEFO', 'MCX']), '';
         INSERT INTO positions.closing (trading_day, segment, made_from) VALUES ('2026-12-28', 'NSEFO', '');
         INSERT INTO positions.client_day (trading_day, segment, client, day_mtm, trades_mtm, month_mtm, is_complete) VALUES
             ('2026-12-24', 'NSEFO', 'C1', 100.50, 0, 0, true), ('2026-12-24', 'MCX', 'C2', -40, 0, 0, true),
             ('2026-12-28', 'NSEFO', 'C1', 7, 0, 0, false)",
    )
    .execute(&db)
    .await
    .unwrap();
    let last_three =
        |reply: Value| -> Vec<Value> { reply["days"].as_array().unwrap().iter().rev().take(3).cloned().collect() };
    let desk = office.with_role(Role::RiskManager).await;
    let days = last_three(desk.get("/api/results/month").await.json());
    let others = ["NSECM", "NSECD", "BSECM", "BSEFO", "MCX"];
    assert_eq!(days[0], json!({ "day": "2026-12-28", "mtm": "7", "missing": others, "is_complete": false }));
    assert_eq!(
        (&days[1]["day"], &days[1]["mtm"]),
        (&json!("2026-12-25"), &Value::Null),
        "nobody has loaded the holidays"
    );
    assert_eq!(days[2], json!({ "day": "2026-12-24", "mtm": "60.5", "missing": [], "is_complete": true }));

    let trader = office.with_role(Role::Trader).await;
    office.give_clients("one.trader", &["C2"]).await;
    let days = last_three(trader.get("/api/results/month").await.json());
    assert_eq!((&days[2]["mtm"], &days[0]["mtm"], &days[0]["is_complete"]), (&json!("-40"), &json!("0"), &json!(true)));
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn r2_l5_the_history_of_clients_shows_the_own_ones_and_leaves_empty_what_nobody_knows(db: PgPool) {
    let office = with_clients(db.clone()).await;
    let desk = office.with_role(Role::RiskManager).await;
    let nothing = json!({ "first": null, "last": null, "since": null, "days": [], "lines": [] });
    assert_eq!(desk.get("/api/results/clients").await.json(), nothing);
    sqlx::raw_sql(
        "INSERT INTO reference.client_funds (trading_day, client_id, ledger, ad_hoc)
             SELECT '2026-12-28', id, 90, 10 FROM reference.client WHERE code = 'C1';
         INSERT INTO positions.closing (trading_day, segment, made_from)
             SELECT day, unnest(ARRAY['NSECM', 'NSEFO', 'NSECD', 'BSECM', 'BSEFO', 'MCX']), ''
             FROM unnest(ARRAY['2025-06-02', '2026-11-02', '2026-12-28']::date[]) day;
         INSERT INTO positions.client_day (trading_day, segment, client, day_mtm, trades_mtm, month_mtm, is_complete) VALUES
             ('2026-11-02', 'MCX', 'C1', 30, 0, 30, true),
             ('2026-12-28', 'NSEFO', 'C1', 100.50, 10, 0, true), ('2026-12-28', 'MCX', 'C1', -31, 0, 0, true);
         INSERT INTO margin.sample (trading_day, number, kind, planned_for, taken_at) VALUES
             ('2026-12-28', 1, 'close', now(), now());
         INSERT INTO margin.sample_margin
             (trading_day, number, client, segment, span, exposure, additional, tender, cash, delivery, is_complete, was_open)
             VALUES ('2026-12-28', 1, 'C1', 'NSEFO', 120, 0, 0, 0, 0, 0, true, true),
             ('2026-12-28', 1, 'C2', 'NSEFO', 120, 0, 0, 0, 0, 0, true, true);
         INSERT INTO margin.peak (trading_day, client, segment, margin, reached_at, is_complete) VALUES
             ('2026-12-28', 'C1', 'ALL', 130, now(), false)",
    )
    .execute(&db)
    .await
    .unwrap();

    let month = desk.get("/api/results/clients").await.json();
    assert_eq!((&month["first"], &month["last"]), (&json!("2026-12-01"), &json!("2026-12-28")));
    assert_eq!(
        (&month["since"], month["days"].as_array().unwrap().len()),
        (&Value::Null, 20),
        "a year reaches back less"
    );
    let of_the_first_year = desk.get("/api/results/clients?first=2025-06-02&last=2025-06-30").await.json();
    assert_eq!(of_the_first_year["since"], "2025-06-02");
    let mut line = month["lines"][0].clone();
    line.as_object_mut().unwrap().remove("unknown_in_month");
    let known = json!({
        "day": "2026-12-28", "client": "C1",
        "results": { "mtm": "69.5", "trades_mtm": "10", "month_mtm": "69.5", "year_mtm": "99.5",
                     "is_complete": true, "month_is_complete": false, "year_is_complete": false },
        "peak": { "margin": "130", "is_complete": false }, "funds": "100", "funds_are_old": false,
        "not_covered": "20", "nobody_looked": false, "short_in_a_row": 1, "short_in_month": 1
    });
    assert_eq!(line, known);
    let other = &month["lines"][1];
    assert_eq!((&other["funds"], &other["not_covered"], &other["peak"]), (&Value::Null, &Value::Null, &Value::Null));

    let long = desk.get("/api/results/clients?first=2026-11-02").await;
    assert_eq!((long.status, long.code().as_str()), (StatusCode::BAD_REQUEST, "unusable"), "57 days of everybody");
    let of_one = desk.get("/api/results/clients?first=2026-11-02&client=C1").await.json();
    assert_eq!(of_one["lines"].as_array().unwrap().len(), 2);
    assert_eq!(desk.get("/api/results/clients?first=2025-01-01&client=C1").await.status, StatusCode::BAD_REQUEST);
    let ahead = desk.get("/api/results/clients?first=2026-12-29&last=2027-12-31").await.json();
    assert_eq!((&ahead["days"], &ahead["lines"]), (&json!([]), &json!([])));

    let trader = office.with_role(Role::Trader).await;
    office.give_clients("one.trader", &["C2"]).await;
    let own = trader.get("/api/results/clients?first=2026-11-02").await.json();
    assert_eq!((own["lines"].as_array().unwrap().len(), &own["lines"][0]["client"]), (1, &json!("C2")));
    assert_eq!(trader.get("/api/results/clients?client=C1").await.json()["lines"], json!([]));
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn r2_the_results_of_days_show_a_person_only_the_own_clients(db: PgPool) {
    let office = with_clients(db.clone()).await;
    let desk = office.with_role(Role::RiskManager).await;
    let nothing = json!({ "first": null, "last": null, "days": [], "results": [] });
    assert_eq!(desk.get("/api/results").await.json(), nothing);
    assert_eq!(
        desk.get("/api/results/positions").await.json(),
        json!({ "day": null, "result": null, "positions": [] })
    );
    sqlx::raw_sql(
        "INSERT INTO reference.underlying (id, kind, symbol) VALUES (9, 'index', 'INDEX');
         INSERT INTO reference.contract (id, segment, kind, underlying_id, symbol, expiry) VALUES
             (5, 'NSEFO', 'future', 9, 'INDEX', '2999-12-31');
         INSERT INTO positions.closing (trading_day, segment, made_from) VALUES
             ('2026-12-01', 'NSEFO', ''), ('2026-12-02', 'NSEFO', ''), ('2026-12-02', 'MCX', '');
         INSERT INTO positions.client_day (trading_day, segment, client, day_mtm, trades_mtm, month_mtm, is_complete) VALUES
             ('2026-12-01', 'NSEFO', 'C1', 100.50, 0, 100.50, true), ('2026-12-02', 'NSEFO', 'C1', -40, 5, 60.50, false),
             ('2026-12-02', 'MCX', 'C2', 7, 7, 7, true);
         INSERT INTO positions.closing_line (trading_day, segment, client, contract_id, quantity, bought, sold, paid,
                                             price, day_mtm, trades_mtm, month_mtm) VALUES
             ('2026-12-02', 'NSEFO', 'C1', 5, 50, 75, 100, 1000, NULL, NULL, NULL, NULL),
             ('2026-12-02', 'NSEFO', 'C2', 5, -25, 0, 0, 0, 101.50, 7, 0, 7)",
    )
    .execute(&db)
    .await
    .unwrap();

    let month = desk.get("/api/results").await.json();
    assert_eq!((&month["first"], &month["last"]), (&json!("2026-12-01"), &json!("2026-12-28")));
    let left_open = month["days"].as_array().unwrap().last().unwrap();
    assert_eq!((&left_open["day"], &left_open["mtm"]), (&json!("2026-12-28"), &Value::Null), "over, yet not closed");
    let mtm = |of: &Value| of["results"].as_array().unwrap().iter().map(|r| r["mtm"].clone()).collect::<Vec<_>>();
    assert_eq!(mtm(&month), ["100.5", "-40", "7"], "by day, client and segment");
    assert_eq!((&month["days"][1]["mtm"], &month["days"][1]["is_complete"]), (&json!("-33"), &json!(false)));
    assert_eq!(month["days"][1]["missing"], json!(["NSECM", "NSECD", "BSECM", "BSEFO"]));
    let wide = desk.get("/api/results?first=2026-01-01&last=2026-12-02&client=C2").await.json();
    assert_eq!((mtm(&wide), wide["days"].as_array().unwrap().len()), (vec![json!("7")], 2), "nobody counted before");
    let ahead = desk.get("/api/results?last=2027-12-31&first=2026-12-29").await.json();
    assert_eq!(ahead["days"], json!([]), "the present day is not over");
    assert_eq!(desk.get("/api/results?first=2026-12-02&last=2026-12-01").await.code(), "unusable");

    let held = desk.get("/api/results/positions").await.json();
    let line = json!({ "client": "C1", "segment": "NSEFO", "contract_id": 5, "contract": "INDEX 31 Dec 2999 future",
        "underlying": "INDEX", "carried": 75, "bought": 75, "sold": 100, "quantity": 50, "price": null, "mtm": null,
        "trades_mtm": null, "month_mtm": null });
    assert_eq!((&held["day"], &held["positions"][0]), (&json!("2026-12-02"), &line), "l5: never a zero");

    let trader = office.with_role(Role::Trader).await;
    office.give_clients("one.trader", &["C2"]).await;
    let own = trader.get("/api/results").await.json();
    assert_eq!((mtm(&own), &own["days"][1]["mtm"]), (vec![json!("7")], &json!("7")));
    assert_eq!(mtm(&trader.get("/api/results?client=C1").await.json()), Vec::<Value>::new());
    let own = trader.get("/api/results/positions").await.json();
    assert_eq!((own["positions"].as_array().unwrap().len(), &own["positions"][0]["client"]), (1, &json!("C2")));
    assert_eq!(trader.get("/api/results/positions?client=C1").await.json()["positions"], json!([]));
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn company_actions_are_listed_in_words_with_the_contracts_that_changed(db: PgPool) {
    let office = Office::new(db.clone()).await;
    let trader = office.with_role(Role::Trader).await;
    let none = trader.get("/api/company-actions").await.json();
    assert_eq!((&none["reach"], &none["actions"], &none["changes"]), (&Value::Null, &json!([]), &json!([])));
    let day = none["last"].as_str().unwrap();
    let today = kernel::ist::now().date();
    let known = format!(
        "INSERT INTO reference.underlying (id, kind, symbol) VALUES (9, 'share', 'ACME');
         INSERT INTO reference.contract (id, segment, kind, underlying_id, symbol, series) VALUES
             (4, 'NSECM', 'cash', 9, 'ACME', 'EQ');
         INSERT INTO reference.contract (id, segment, kind, underlying_id, symbol, expiry) VALUES
             (5, 'NSEFO', 'future', 9, 'ACME', '2999-12-31');
         INSERT INTO reference.contract_version (contract_id, segment, first_day, token, lot_size, multiplier, units) VALUES
             (4, 'NSECM', '{today}', 1, 1, 1, 1);
         INSERT INTO reference.company_action (ex_date, symbol, purpose) VALUES
             ('{day}', 'ACME', 'Demerger'), ('{today}', 'ACME', 'Bonus 1:1');
         INSERT INTO reference.contract_change (date, contract_id, became_id, lot_before, lot_after, lowered) VALUES
             ('{today}', 5, 5, 50, 100, 0)"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(known)).execute(&db).await.unwrap();
    let all = trader.get("/api/company-actions").await.json();
    let taken: Vec<_> = all["actions"].as_array().unwrap().iter().map(|a| (&a["taken_as"], &a["is_unclear"])).collect();
    let person = json!("something that only a person can say");
    assert_eq!(taken, [(&json!("2 shares for 1"), &json!(false)), (&person, &json!(true))]);
    let name = "ACME 31 Dec 2999 future";
    let change = json!({ "day": today, "segment": "NSEFO", "contract_id": 5, "contract": name, "became_id": 5,
        "became": name, "lot_before": 50, "lot_after": 100, "lowered": null });
    assert_eq!((&all["reach"], &all["changes"]), (&json!(day), &json!([change])));
}
