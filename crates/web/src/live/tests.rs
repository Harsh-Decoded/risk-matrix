use std::io::Read;

use access::{Person, Role};
use flate2::read::DeflateDecoder;
use rpc::live::{Account, Accounts, Alert, Client, Contract, Mark, Position, State, Underlying};
use serde_json::{Value, json};

use super::page::{Page, Told, Wants};
use super::*;

fn person(role: Role, clients: &[&str]) -> Arc<Person> {
    Arc::new(Person {
        id: 1,
        name: "someone".into(),
        display_name: "Someone".into(),
        role,
        clients: clients.iter().map(|c| (*c).into()).collect(),
    })
}

fn position(contract: i64, carried: i64) -> Position {
    Position { contract, carried, ..Position::default() }
}

fn client(code: &str, positions: Vec<Position>) -> Client {
    let state = State { name: format!("Name of {code}"), complete: true, ..State::default() };
    Client { code: code.into(), positions, gone: vec![], state: Some(state) }
}

/// C1 holds contract 1, C2 contracts 1 and 2. The contracts depend on underlyings of their own.
fn first() -> Update {
    let contract = |id: i64| Contract { id, underlying: id * 10, ..Contract::default() };
    let mark = |contract, price| Mark { contract, price: Some(price), ..Mark::default() };
    let underlying = |id: i64| Underlying { id, symbol: format!("U{id}"), price: None };
    let alert = |who: &str| Alert { who: who.into(), ..Alert::default() };
    Update {
        whole: true,
        day: "2026-12-29".into(),
        at: 1,
        contracts: vec![contract(1), contract(2)],
        underlyings: vec![underlying(10), underlying(20)],
        marks: vec![mark(1, 100), mark(2, 200)],
        clients: vec![client("C1", vec![position(1, 5)]), client("C2", vec![position(1, 6), position(2, 7)])],
        accounts: Some(Accounts { all: vec![Account { code: "A1".into(), ..Account::default() }] }),
        alerts: Some(Alerts { open: vec![alert("C1"), alert("C2")] }),
        ..Update::default()
    }
}

fn wanting_all(role: Role, clients: &[&str]) -> Page {
    let mut page = Page::new(person(role, clients));
    assert!(page.want(Wants { book: true }));
    page
}

/// What a page is told by everything that `change` tells.
fn heard(live: &Live, page: &mut Page, change: impl FnOnce()) -> Vec<Value> {
    let mut news = live.news.subscribe();
    change();
    let mut out = Vec::new();
    while let Ok(news) = news.try_recv() {
        out.extend(match page.read(&news, live) {
            Told::Nothing => None,
            Told::Everything => Some(serde_json::to_value(&*news.message).unwrap()),
            Told::Part(message) => Some(serde_json::to_value(message).unwrap()),
        });
    }
    out
}

fn told_at_first(live: &Live, page: &mut Page) -> Vec<Value> {
    page.whole(&live.known()).iter().map(|m| serde_json::to_value(m).unwrap()).collect()
}

fn ids(of: &Value) -> Vec<i64> {
    of.as_array().unwrap().iter().map(|c| c["id"].as_i64().unwrap()).collect()
}

fn codes(book: &Value) -> Vec<&str> {
    book["clients"].as_array().unwrap().iter().map(|c| c["code"].as_str().unwrap()).collect()
}

#[test]
fn whoever_comes_later_gets_the_same_as_whoever_was_there() {
    let live = Live::default();
    live.take(first());
    let change = Update {
        at: 2,
        marks: vec![Mark { contract: 1, price: Some(101), ..Mark::default() }],
        clients: vec![Client { code: "C2".into(), positions: vec![position(1, 8)], gone: vec![2], state: None }],
        ..first()
    };
    live.take(Update { whole: false, contracts: vec![], underlyings: vec![], accounts: None, alerts: None, ..change });
    let told = told_at_first(&live, &mut wanting_all(Role::Admin, &[]));
    assert_eq!(told[0], json!({ "type": "problem", "message": null }));
    assert_eq!((&told[1]["type"], told[1]["open"].as_array().unwrap().len()), (&json!("alerts"), 2));
    let book = &told[2];
    assert_eq!((&book["type"], &book["whole"], &book["at"]), (&json!("book"), &json!(true), &json!(2)));
    let of_c2 = &book["clients"][1];
    assert_eq!(of_c2["positions"], json!([[1, 8, 0, 0, null, false, null, null]]), "contract 2 is gone");
    assert_eq!(of_c2["state"]["name"], "Name of C2", "what was not said again stays");
    assert_eq!((&book["marks"][0]["price"], &book["marks"][1]["price"]), (&json!(101), &json!(200)));
    assert_eq!(book["accounts"]["all"][0]["code"], "A1");
}

#[test]
fn x3_a_trader_gets_the_own_clients_and_nothing_that_only_others_hold() {
    let live = Live::default();
    live.take(first());
    let mut page = wanting_all(Role::Trader, &["C1"]);
    let told = told_at_first(&live, &mut page);
    assert_eq!(told[1]["open"].as_array().unwrap().iter().map(|a| &a["who"]).collect::<Vec<_>>(), ["C1"]);
    let book = &told[2];
    assert_eq!((codes(book), ids(&book["contracts"]), ids(&book["underlyings"])), (vec!["C1"], vec![1], vec![10]));
    assert_eq!((book["marks"].as_array().unwrap().len(), &book["accounts"]), (1, &Value::Null));

    let marks = vec![
        Mark { contract: 1, price: Some(101), ..Mark::default() },
        Mark { contract: 2, price: Some(201), ..Mark::default() },
    ];
    let change = Update { marks, clients: vec![client("C2", vec![position(2, 9)])], ..Update::default() };
    let told = heard(&live, &mut page, || live.take(change));
    assert_eq!((told.len(), codes(&told[0]).len(), told[0]["marks"].as_array().unwrap().len()), (1, 0, 1));

    // contract 2 is new for the trader, although others have held it for long
    let change = Update { clients: vec![client("C1", vec![position(2, 1)])], ..Update::default() };
    let told = heard(&live, &mut page, || live.take(change));
    assert_eq!((ids(&told[0]["contracts"]), ids(&told[0]["underlyings"])), (vec![2], vec![20]));
    assert_eq!(told[0]["marks"][0]["price"], 201);

    let alerts = Some(Alerts { open: vec![Alert { who: "C2".into(), ..Alert::default() }] });
    let told = heard(&live, &mut page, || live.take(Update { alerts, ..Update::default() }));
    assert_eq!(told[1], json!({ "type": "alerts", "open": [] }));
}

#[test]
fn a_page_that_wants_no_positions_still_gets_the_alerts() {
    let live = Live::default();
    live.take(first());
    let mut page = Page::new(person(Role::Admin, &[]));
    assert_eq!(told_at_first(&live, &mut page).len(), 2);
    let told = heard(&live, &mut page, || live.take(first()));
    assert_eq!(told.iter().map(|m| &m["type"]).collect::<Vec<_>>(), ["alerts"]);
}

#[test]
fn e2_a_core_that_is_gone_is_told_once_and_the_last_figures_stay() {
    let live = Live::default();
    let mut page = wanting_all(Role::Admin, &[]);
    assert_eq!(told_at_first(&live, &mut page).len(), 1, "nothing is known yet");
    live.take(first());
    let why = json!({ "type": "problem", "message": "The calculation program is not running" });
    let told = heard(&live, &mut page, || {
        live.fail("The calculation program is not running".into());
        live.fail("The calculation program is not running".into());
    });
    assert_eq!(told, std::slice::from_ref(&why));
    let told = told_at_first(&live, &mut wanting_all(Role::Admin, &[]));
    assert_eq!((&told[0], &told[2]["day"]), (&why, &json!("2026-12-29")));
    let told = heard(&live, &mut page, || live.take(first()));
    assert_eq!(told[0], json!({ "type": "problem", "message": null }));
}

#[test]
fn x4_a_long_message_goes_packed_and_a_short_one_as_it_is() {
    let ws::Message::Text(short) = Message::Alive.written() else { panic!("it is short") };
    assert_eq!(short.as_str(), r#"{"type":"alive"}"#);

    let positions = (1..=2_000).map(|contract| position(contract, 50)).collect();
    let long = Message::Book(Update { clients: vec![client("C1", positions)], ..Update::default() }.into());
    let ws::Message::Binary(packed) = long.written() else { panic!("it is long") };
    let mut text = String::new();
    DeflateDecoder::new(&packed[..]).read_to_string(&mut text).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), serde_json::to_value(&long).unwrap());
    assert!(packed.len() * 4 < text.len(), "{} of {} bytes", packed.len(), text.len());
}
