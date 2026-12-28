//! RiskMatrix. One program, started once per container in a different role.

mod core;
mod intake;
mod migrate;
mod node;
mod settings;
mod status;
mod web;

use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rmx_platform::{logging, stop};

use crate::node::Role;
use crate::settings::Installation;

#[derive(Parser)]
#[command(version, about = "Broker risk management")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Prices, positions, margins and limits
    Core,
    /// Trades, files, BOD and EOD
    Intake,
    /// The screens
    Web,
    /// Bring the database schema up to date, then end
    Migrate,
    /// Show how the programs are doing, all of them or one
    Status { role: Option<Role> },
    /// For Docker: succeeds when the program is running and nothing in it has failed
    Healthy { role: Role },
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli.command).await {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run(command: Command) -> anyhow::Result<ExitCode> {
    let site = Installation::from_env()?;
    match command {
        Command::Status { role } => return Ok(status::print(&site, role).await),
        Command::Healthy { role } => return Ok(status::healthy(&site, role).await),
        _ => {}
    }
    logging::start(site.log_json);
    if let Command::Migrate = command {
        migrate::run(&site).await?;
        return Ok(ExitCode::SUCCESS);
    }
    let stop = stop::on_signal()?;
    match command {
        Command::Core => core::run(&site, stop).await?,
        Command::Intake => intake::run(&site, stop).await?,
        Command::Web => web::run(&site, stop).await?,
        Command::Migrate | Command::Status { .. } | Command::Healthy { .. } => unreachable!("handled above"),
    }
    tracing::info!("stopped");
    Ok(ExitCode::SUCCESS)
}
