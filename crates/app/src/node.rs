//! What core, intake and web have in common: they answer how they are, and they watch the database and each other.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use jiff::Timestamp;
use kernel::{Check, NodeStatus, State};
use platform::board::Board;
use platform::stop::Stop;
use platform::{VERSION, db};
use rpc::{StatusSource, ask_status, channel};
use tonic::service::Routes;

use crate::settings::Installation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Role {
    Core,
    Intake,
    Web,
}

impl Role {
    pub const ALL: [Role; 3] = [Role::Core, Role::Intake, Role::Web];

    pub fn name(self) -> &'static str {
        match self {
            Role::Core => "core",
            Role::Intake => "intake",
            Role::Web => "web",
        }
    }
}

const EVERY: Duration = Duration::from_secs(5);
/// Long enough for one slow answer, short enough to be believed.
const VALID_FOR: Duration = Duration::from_secs(20);
/// Docker waits longer than this before it kills the container.
const STOP_WITHIN: Duration = Duration::from_secs(10);

/// Start the common parts. `services` are the questions that only this program answers. The result ends after the stop signal, once open questions are answered.
pub fn start(
    site: &Installation,
    role: Role,
    board: Arc<Board>,
    services: Routes,
    stop: Stop,
) -> Result<impl Future<Output = Result<()>>> {
    let socket = site.paths.socket(role.name());
    let incoming = rpc::listen(&socket).with_context(|| format!("opening {}", socket.display()))?;
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    watch_database(db::pool(&login, 2), Arc::clone(&board));
    watch_others(site, role, Arc::clone(&board));

    let started_at = Timestamp::now();
    let status: StatusSource = Arc::new(move || NodeStatus {
        role: role.name().to_string(),
        version: VERSION.to_string(),
        started_at,
        checks: board.read(),
    });
    tracing::info!(event = "program.started", "started");
    let server = tonic::transport::Server::builder()
        .layer(rpc::Traced)
        .add_routes(services.add_service(rpc::node_server(status)))
        .serve_with_incoming_shutdown(incoming, stop.clone().wait());
    Ok(async move {
        tokio::pin!(server);
        tokio::select! {
            ended = &mut server => return ended.context("answering the other programs"),
            () = stop.wait() => {}
        }
        match tokio::time::timeout(STOP_WITHIN, server).await {
            Ok(ended) => ended.context("answering the other programs"),
            Err(_) => {
                tracing::warn!(event = "request.still_open", "a question from another program was still open");
                Ok(())
            }
        }
    })
}

fn watch_database(pool: db::PgPool, board: Arc<Board>) {
    tokio::spawn(async move {
        loop {
            board.post("Database", VALID_FOR, vec![db::check(&pool).await]);
            tokio::time::sleep(EVERY).await;
        }
    });
}

/// Another program that is down is a warning here and not a failure: this one still does its own work.
fn watch_others(site: &Installation, me: Role, board: Arc<Board>) {
    let others: Vec<_> =
        Role::ALL.into_iter().filter(|r| *r != me).map(|r| (r, channel(site.paths.socket(r.name())))).collect();
    tokio::spawn(async move {
        loop {
            let mut checks = Vec::with_capacity(others.len());
            for (role, channel) in &others {
                let name = format!("Program {}", role.name());
                checks.push(match ask_status(channel.clone()).await {
                    Ok(_) => Check::new(name, State::Ok, "answers"),
                    Err(problem) => Check::new(name, State::Warning, problem),
                });
            }
            board.post("Other programs", VALID_FOR, checks);
            tokio::time::sleep(EVERY).await;
        }
    });
}
