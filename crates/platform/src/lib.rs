//! What every program needs to run in a container. No business rule belongs here.

pub mod board;
pub mod db;
pub mod folders;
pub mod logging;
pub mod main_loop;
pub mod paths;
pub mod settings;
pub mod stop;
pub mod watchdog;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
