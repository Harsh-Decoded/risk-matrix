//! One program, started once per container in a different role.

mod add_admin;
mod automatic_day;
mod check_recording;
mod company_actions;
mod compare_opening;
mod core;
mod database;
mod day;
mod day_results;
mod downloads;
mod intake;
mod left_out;
mod limits;
mod live_figures;
mod live_margins;
mod load_day;
mod margin_of;
mod margins;
mod migrate;
mod node;
mod order_systems;
mod own_trades;
mod positions;
mod scenario_gains;
mod screens;
mod settings;
mod settlement;
mod show_alerts;
mod show_history;
mod show_margins;
mod show_positions;
mod show_prices;
mod status;
mod table;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use jiff::civil::Date;
use kernel::{Segment, TraceId};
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
    /// Show what a client holds, what it is worth and what it gained
    Positions {
        /// The code of a client or a broker account, or an ID that somebody trades under
        code: String,
    },
    /// Show what every client gained on a day that is closed, or what one client held at its end
    DayResults {
        /// Such as 2026-12-29. Without it: the newest day of which a segment is closed
        day: Option<Date>,
        /// The code of one client, for its positions too
        #[arg(long)]
        client: Option<String>,
    },
    /// Show what every client gained and needed, day by day, with the sums of the month and of the financial year
    History {
        /// The first day, such as 2026-12-01. Without it: the first of the month
        #[arg(long)]
        from: Option<Date>,
        /// The last day. Without it: the newest day of which a segment is closed
        #[arg(long)]
        to: Option<Date>,
        /// The code of one client
        #[arg(long)]
        client: Option<String>,
    },
    /// Show how the broker's opening file differs from what our own count says was held at the close before
    CompareOpening {
        /// The day that the file opens, such as 2026-12-29. Without it: the newest loaded day
        day: Option<Date>,
    },
    /// Open a day from our own closing positions, when the broker's file does not come. The file takes its place later
    OpenFromOwn {
        /// The day to open, such as 2026-12-29
        day: Date,
    },
    /// Show what became of the contracts that ended on a day that is closed: money, shares or a future
    Settlement {
        /// Such as 2026-12-29. Without it: the newest day of which a segment is closed
        day: Option<Date>,
    },
    /// Show what companies did with their shares over the night before a day, and what became of the contracts on them
    CompanyActions {
        /// Such as 2026-12-29. Without it: the newest loaded day
        day: Option<Date>,
    },
    /// List what did not become a trade or a position, and trades that two order systems report differently
    LeftOut {
        /// Such as 2026-12-29. Without it: the newest loaded day
        day: Option<Date>,
    },
    /// List the alerts of a day, the open ones first
    Alerts {
        /// Such as 2026-12-29. Without it: the newest loaded day
        day: Option<Date>,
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
    /// Show the margin of a client or a broker account step by step, as it is now. Without a code: that of a list of
    /// positions, which comes in on the standard input in the form of docs/templates/positions.csv
    Margin {
        /// Of a client or a broker account
        #[arg(conflicts_with_all = ["tomorrow", "first_file", "cross"])]
        code: Option<String>,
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
    /// Make a user with this name an administrator, or let one in again who forgot the password. The password comes in on
    /// the standard input: use infra/add-admin.sh
    AddAdmin { name: String },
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
    run(cli.command).await.unwrap_or_else(|e| {
        eprintln!("error: {e:#}\ntrace number {}", TraceId::current());
        ExitCode::FAILURE
    })
}

async fn run(command: Command) -> anyhow::Result<ExitCode> {
    let site = Installation::from_env()?;
    match command {
        Command::Core => serve(&site, Role::Core).await,
        Command::Intake => serve(&site, Role::Intake).await,
        Command::Web => serve(&site, Role::Web).await,
        Command::Migrate => {
            logging::start("migrate", &site.logging);
            Ok(ended(migrate::run(&site).await))
        }
        Command::LoadDay { day, accept_doubtful } => load_day::run(&site, day, accept_doubtful).await,
        Command::Margin { code: Some(code), .. } => show_margins::print(&site, code).await,
        Command::Margin { tomorrow, first_file, cross, code: None } => {
            margin_of::run(&site, tomorrow, first_file, cross).await
        }
        Command::Positions { code } => show_positions::print(&site, code).await,
        Command::DayResults { day, client } => day_results::print(&site, day, client).await,
        Command::History { from, to, client } => show_history::print(&site, from, to, client).await,
        Command::CompareOpening { day } => compare_opening::print(&site, day).await,
        Command::OpenFromOwn { day } => compare_opening::open_from_own(&site, day).await,
        Command::Settlement { day } => settlement::print(&site, day).await,
        Command::CompanyActions { day } => company_actions::print(&site, day).await,
        Command::LeftOut { day } => left_out::print(&site, day).await,
        Command::Alerts { day } => show_alerts::print(&site, day).await,
        Command::ShowPrices { name, expiry } => show_prices::print(&site, name, expiry).await,
        Command::CheckRecording { segment, file } => check_recording::run(&site, segment, &file).await,
        Command::AddAdmin { name } => add_admin::run(&site, &name).await,
        Command::Status { role } => Ok(status::print(&site, role).await),
        Command::Healthy { role } => Ok(status::healthy(&site, role).await),
    }
}

/// Runs until it is asked to stop or something in it fails.
async fn serve(site: &Installation, role: Role) -> anyhow::Result<ExitCode> {
    logging::start(role.name(), &site.logging);
    let stop = stop::on_signal()?;
    Ok(ended(match role {
        Role::Core => core::run(site, stop).await,
        Role::Intake => intake::run(site, stop).await,
        Role::Web => screens::run(site, stop).await,
    }))
}

/// The reason goes to the log, where everything else about the program is.
fn ended(result: anyhow::Result<()>) -> ExitCode {
    match result {
        Ok(()) => {
            tracing::info!(event = "program.stopped", "stopped");
            ExitCode::SUCCESS
        }
        Err(e) => {
            tracing::error!(event = "program.failed", "{e:#}");
            ExitCode::FAILURE
        }
    }
}
