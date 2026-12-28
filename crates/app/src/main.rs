//! One program, started once per container in a different role.

mod brand;
mod check_recording;
mod core;
mod day;
mod intake;
mod load_day;
mod migrate;
mod node;
mod settings;
mod show_prices;
mod status;
mod web;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use jiff::civil::Date;
use kernel::Segment;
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
    /// Show the prices, volatilities and Greeks that core holds for a name
    ShowPrices {
        /// As the exchange writes it, such as NIFTY
        name: String,
        /// Futures and options of this day, such as 2026-12-29. Without it: the shares
        expiry: Option<Date>,
    },
    /// Compare a recorded session of an exchange line with that day's closing prices
    CheckRecording {
        /// NSECM, NSEFO, NSECD, BSECM, BSEFO or MCX
        segment: Segment,
        /// In the pcap format, as tcpdump writes it
        file: PathBuf,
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
        Command::ShowPrices { name, expiry } => return show_prices::print(&site, name, expiry).await,
        Command::CheckRecording { segment, file } => return check_recording::run(&site, segment, &file).await,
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
        | Command::ShowPrices { .. }
        | Command::CheckRecording { .. } => unreachable!("handled above"),
    }
    tracing::info!("stopped");
    Ok(ExitCode::SUCCESS)
}
