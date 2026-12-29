//! How the programs are doing.

use axum::Json;
use axum::extract::State;
use jiff::Timestamp;
use kernel::NodeStatus;
use serde::Serialize;

use super::Web;

#[derive(Serialize)]
pub struct Health {
    pub at: Timestamp,
    pub programs: Vec<ProgramLine>,
}

#[derive(Serialize)]
pub struct ProgramLine {
    pub name: &'static str,
    /// ok, waiting, warning or failed: the worst of the checks.
    pub state: &'static str,
    /// Why it does not answer. Then the rest is empty.
    pub problem: Option<String>,
    pub version: Option<String>,
    pub started_at: Option<Timestamp>,
    pub checks: Vec<CheckLine>,
}

#[derive(Serialize)]
pub struct CheckLine {
    pub name: String,
    pub state: &'static str,
    pub detail: String,
}

impl ProgramLine {
    pub fn new(name: &'static str, answer: Result<NodeStatus, String>) -> Self {
        match answer {
            Ok(status) => {
                let line = |check: kernel::Check| CheckLine {
                    name: check.name,
                    state: check.state.word(),
                    detail: check.detail,
                };
                Self {
                    name,
                    state: status.worst().word(),
                    problem: None,
                    version: Some(status.version),
                    started_at: Some(status.started_at),
                    checks: status.checks.into_iter().map(line).collect(),
                }
            }
            Err(problem) => Self {
                name,
                state: kernel::State::Failed.word(),
                problem: Some(problem),
                version: None,
                started_at: None,
                checks: Vec::new(),
            },
        }
    }
}

pub async fn programs(State(web): Web) -> Json<Health> {
    let mut programs = Vec::with_capacity(web.programs.len());
    for (name, connection) in &web.programs {
        programs.push(ProgramLine::new(name, rpc::ask_status(connection.clone()).await));
    }
    Json(Health { at: Timestamp::now(), programs })
}
