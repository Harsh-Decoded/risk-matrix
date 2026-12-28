//! The command that prints the live margin of a client or a broker account, and core's answer to it.

use std::process::ExitCode;

use anyhow::{Result, anyhow};
use rpc::margins::{MarginSource, explain};

use crate::live_margins::CurrentMargins;
use crate::node::Role;
use crate::settings::Installation;

/// What core answers.
pub fn source(margins: CurrentMargins) -> MarginSource {
    std::sync::Arc::new(move |code| {
        let margins = margins.borrow().clone().ok_or("there are no margins, the command status says why")?;
        let code = code.trim().to_uppercase();
        margins.explain(&code).ok_or_else(|| format!("nobody with positions has the code {code}"))
    })
}

/// The command.
pub async fn print(site: &Installation, code: String) -> Result<ExitCode> {
    let core = rpc::channel(site.paths.socket(Role::Core.name()));
    print!("{}", explain(core, code).await.map_err(|problem| anyhow!("core: {problem}"))?);
    Ok(ExitCode::SUCCESS)
}
