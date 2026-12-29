//! Intake: the files of the order systems, the days with their files, and its folders.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use platform::board::Board;
use platform::folders::{Watched, check_writable};
use platform::stop::Stop;
use tonic::service::Routes;

use crate::automatic_day;
use crate::downloads;
use crate::node::{self, Role};
use crate::order_systems;
use crate::settings::Installation;

const EVERY: Duration = Duration::from_secs(5);

pub async fn run(site: &Installation, stop: Stop) -> Result<()> {
    let board = Arc::new(Board::default());
    let answers = node::start(site, Role::Intake, Arc::clone(&board), Routes::default(), stop)?;
    order_systems::follow(site, Arc::clone(&board))?;
    automatic_day::start(site, Arc::clone(&board))?;
    downloads::start(site, Arc::clone(&board))?;
    let watched = site
        .folders
        .0
        .iter()
        .map(|f| Watched::start(f, site.paths.share(&f.name)))
        .collect::<std::io::Result<Vec<_>>>()
        .context("watching the folders")?;
    let files = site.paths.files();
    tokio::spawn(async move {
        loop {
            let mut checks = vec![check_writable("Folder files", &files)];
            checks.extend(watched.iter().map(Watched::check));
            board.post("Folders", EVERY * 4, checks);
            tokio::time::sleep(EVERY).await;
        }
    });
    answers.await.context("intake")
}
