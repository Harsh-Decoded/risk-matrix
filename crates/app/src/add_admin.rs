//! The first administrator, or one who forgot the password. Every other user is made on the page of users.

use std::io::{IsTerminal, Read};
use std::process::ExitCode;

use access::Access;
use anyhow::{Context, Result};
use jiff::Timestamp;
use platform::db;

use crate::settings::Installation;

pub async fn run(site: &Installation, name: &str) -> Result<ExitCode> {
    if std::io::stdin().is_terminal() {
        eprintln!("The password would be readable on the screen. Use infra/add-admin.sh {name} instead.");
        return Ok(ExitCode::FAILURE);
    }
    let mut password = String::new();
    std::io::stdin().read_to_string(&mut password).context("reading the password")?;
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let access = Access::new(db::pool(&login, 1));
    let password = password.trim_end_matches(['\r', '\n']).to_string();
    access.make_admin(name, password, Timestamp::now()).await?;
    println!("{} can sign in as administrator", name.trim().to_lowercase());
    Ok(ExitCode::SUCCESS)
}
