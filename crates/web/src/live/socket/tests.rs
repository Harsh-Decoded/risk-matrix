//! A browser's side of the connection, over a real one, against a real PostgreSQL.

use std::net::Ipv4Addr;

use access::Role;
use axum::http::Method;
use rpc::live::{Alert, Alerts, Update};
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

use super::*;
use crate::listener::Peer;
use crate::tests::Office;

const SOON: Duration = Duration::from_secs(5);

struct Line(TcpStream);

impl Line {
    /// The status that the server answers with, and the connection.
    async fn open(office: &Office, cookie: &str, origin: &str) -> (String, Self) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let mut stream = TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
        let service = office.router.clone().into_make_service_with_connect_info::<Peer>();
        tokio::spawn(axum::serve(listener, service).into_future());
        let request = format!(
            "GET /api/live HTTP/1.1\r\nHost: risk.test\r\nOrigin: {origin}\r\nCookie: {cookie}\r\nConnection: Upgrade\r\n\
             Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(timeout(SOON, stream.read_u8()).await.unwrap().unwrap());
        }
        let status = String::from_utf8(head).unwrap().split(' ').nth(1).unwrap().to_string();
        (status, Self(stream))
    }

    /// The next message, or `None` when the server ends the connection. That it is still alive is no message here.
    async fn next(&mut self) -> Option<Value> {
        loop {
            let kind = timeout(SOON, self.0.read_u8()).await.unwrap().ok()?;
            let length = match self.0.read_u8().await.unwrap() {
                126 => self.0.read_u16().await.unwrap().into(),
                127 => self.0.read_u64().await.unwrap(),
                short => short.into(),
            };
            let mut text = vec![0; length.try_into().unwrap()];
            self.0.read_exact(&mut text).await.unwrap();
            if kind != 0x81 {
                return None;
            }
            let message: Value = serde_json::from_slice(&text).unwrap();
            if message["type"] != "alive" {
                return Some(message);
            }
        }
    }

    /// Browsers mix every byte with a mask. This one is made of zeros.
    async fn say(&mut self, text: &str) {
        let mut frame = vec![0x81, 0x80 | u8::try_from(text.len()).unwrap(), 0, 0, 0, 0];
        frame.extend(text.as_bytes());
        self.0.write_all(&frame).await.unwrap();
    }
}

fn update() -> Update {
    let alerts = Some(Alerts { open: vec![Alert { who: "C1".into(), ..Alert::default() }] });
    Update { whole: true, day: "2026-12-29".into(), alerts, ..Update::default() }
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn a_page_gets_alerts_at_once_and_positions_when_it_wants_them(db: PgPool) {
    let office = Office::new(db).await;
    office.shared.live.take(update());
    let boss = office.signed_in("boss").await;
    let (status, mut line) = Line::open(&office, &boss.cookie, "http://risk.test").await;
    assert_eq!(status, "101");
    assert_eq!(line.next().await.unwrap(), json!({ "type": "problem", "message": null }));
    assert_eq!(line.next().await.unwrap()["open"][0]["who"], "C1");
    line.say(r#"{"book":true}"#).await;
    let (_, _, book) = (line.next().await, line.next().await, line.next().await.unwrap());
    assert_eq!((&book["type"], &book["day"]), (&json!("book"), &json!("2026-12-29")));
    office.shared.live.take(Update { whole: false, at: 7, alerts: None, ..update() });
    assert_eq!(line.next().await.unwrap()["at"], 7);
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn s7_the_connection_ends_with_the_session_and_follows_the_clients_of_the_user(db: PgPool) {
    let office = Office::new(db).await;
    office.shared.live.take(update());
    let trader = office.with_role(Role::Trader).await;
    let (_, mut line) = Line::open(&office, &trader.cookie, "http://risk.test").await;
    let _ = line.next().await;
    assert_eq!(line.next().await.unwrap()["open"], json!([]), "no client was given to this user");

    let boss = office.signed_in("boss").await;
    let users = boss.get("/api/users").await.json();
    let user = users["users"].as_array().unwrap().iter().find(|u| u["username"] == "one.trader").unwrap().clone();
    let address = format!("/api/users/{}", user["id"]);
    let change = json!({ "version": user["version"], "change": { "clients": ["C1"] } });
    assert_eq!(boss.ask(Method::PUT, &address, Some(change)).await.status, 200);
    let _ = line.next().await;
    assert_eq!(line.next().await.unwrap()["open"][0]["who"], "C1");

    trader.ask(Method::DELETE, "/api/session", None).await;
    assert_eq!(line.next().await.unwrap(), json!({ "type": "signed_out" }));
    assert_eq!(line.next().await, None);
}

#[sqlx::test(migrations = "../../migrations")]
#[ignore = "needs a database"]
async fn r3_a_page_of_another_site_or_without_a_session_gets_no_connection(db: PgPool) {
    let office = Office::new(db).await;
    let boss = office.signed_in("boss").await;
    assert_eq!(Line::open(&office, &boss.cookie, "http://other.test").await.0, "403");
    assert_eq!(Line::open(&office, "", "http://risk.test").await.0, "401");
}
