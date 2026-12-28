//! One program, started once per container in a different role.

mod brand;
mod core;
mod day;
mod intake;
mod load_day;
mod margin_of;
mod margins;
mod migrate;
mod node;
mod settings;
mod status;
mod web;

use std::process::ExitCode;

use clap::{Parser, Subcommand};
use jiff::civil::Date;
use platform::{logging, stop};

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
    /// Load the files of a trading day and show what became of each
    LoadDay {
        /// The trading day, such as 2026-12-29
        day: Date,
        /// Load files that are much shorter than the last ones or have many lines that cannot be read
        #[arg(long)]
        accept_doubtful: bool,
    },
    /// Show the margin of a list of positions step by step. The list comes in on the standard input, in the form of
    /// docs/templates/positions.csv
    Margin {
        /// For the next trading day, without what expires today
        #[arg(long)]
        tomorrow: bool,
        /// With the day's first SPAN files, which the peak is calculated with, and not the newest
        #[arg(long)]
        first_file: bool,
        /// Also what a broker account with these positions saves by cross margin
        #[arg(long, conflicts_with = "tomorrow")]
        cross: bool,
    },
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
        Command::LoadDay { day, accept_doubtful } => return load_day::run(&site, day, accept_doubtful).await,
        Command::Margin { tomorrow, first_file, cross } => {
            return margin_of::run(&site, tomorrow, first_file, cross).await;
        }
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
        Command::Migrate
        | Command::Status { .. }
        | Command::Healthy { .. }
        | Command::LoadDay { .. }
        | Command::Margin { .. } => {
            unreachable!("handled above")
        }
    }
    tracing::info!("stopped");
    Ok(ExitCode::SUCCESS)
}
