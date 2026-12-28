//! The state of every program in words: for a terminal, for Docker and for the web page.

use std::process::ExitCode;

use rmx_kernel::{NodeStatus, State, ist};
use rmx_rpc::{ask_status, channel};

use crate::node::Role;
use crate::settings::Installation;

pub type Answer = (Role, Result<NodeStatus, String>);

pub async fn ask_all(site: &Installation) -> Vec<Answer> {
    let mut out = Vec::with_capacity(Role::ALL.len());
    for role in Role::ALL {
        out.push((role, ask_status(channel(site.paths.socket(role.name()))).await));
    }
    out
}

pub fn started(status: &NodeStatus) -> String {
    format!("version {}, started {}", status.version, ist::from_utc(status.started_at).format("%d %b %Y %H:%M:%S"))
}

pub async fn print_all(site: &Installation) -> ExitCode {
    let answers = ask_all(site).await;
    let mut good = true;
    for (role, answer) in &answers {
        match answer {
            Ok(status) => {
                println!("{:<8} {}", role.name(), started(status));
                for c in &status.checks {
                    println!("  {:<8} {:<16} {}", c.state.word(), c.name, c.detail);
                }
                good &= status.worst() < State::Failed;
            }
            Err(problem) => {
                println!("{:<8} {problem}", role.name());
                good = false;
            }
        }
    }
    if good { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

pub async fn healthy(site: &Installation, role: Role) -> ExitCode {
    match ask_status(channel(site.paths.socket(role.name()))).await {
        Ok(status) if status.worst() < State::Failed => {
            println!("{}", status.worst().word());
            ExitCode::SUCCESS
        }
        Ok(status) => {
            for c in status.checks.iter().filter(|c| c.state == State::Failed) {
                println!("{}: {}", c.name, c.detail);
            }
            ExitCode::FAILURE
        }
        Err(problem) => {
            println!("{} {problem}", role.name());
            ExitCode::FAILURE
        }
    }
}
