//! What differs from one installation to the next. Everything the desk can choose will live in the database instead.

use std::net::{IpAddr, Ipv4Addr};

use anyhow::Result;
use kernel::Segment;
use market_data::FeedAddress;
use platform::folders::FolderList;
use platform::logging::Logging;
use platform::paths::Paths;
use platform::settings::Settings;

#[derive(Clone)]
pub struct Installation {
    pub paths: Paths,
    pub database_host: String,
    pub logging: Logging,
    pub feeds: Vec<(Segment, FeedAddress)>,
    pub folders: FolderList,
    /// Where the pages can be opened: on this server only, or by others too.
    pub web_address: IpAddr,
    pub web_port: u16,
    /// Whether the program asks the exchanges for their files.
    pub downloads: bool,
}

const ROOT: &str = "APP_ROOT";
const DATABASE_HOST: &str = "APP_DATABASE_HOST";
const LOG_JSON: &str = "APP_LOG_JSON";
const LOG_LEVEL: &str = "APP_LOG_LEVEL";
const ENVIRONMENT: &str = "APP_ENVIRONMENT";
const FOLDERS: &str = "APP_FOLDERS";
const WEB_ADDRESS: &str = "APP_WEB_ADDRESS";
const WEB_PORT: &str = "APP_WEB_PORT";
const DOWNLOADS: &str = "APP_DOWNLOADS";
const FEED: &str = "APP_FEED_";

impl Installation {
    pub fn from_env() -> Result<Self> {
        let feed_names = Segment::ALL.map(|s| (s, format!("{FEED}{}", s.code())));
        let mut known =
            vec![ROOT, DATABASE_HOST, LOG_JSON, LOG_LEVEL, ENVIRONMENT, FOLDERS, WEB_ADDRESS, WEB_PORT, DOWNLOADS];
        known.extend(feed_names.iter().map(|(_, name)| name.as_str()));
        let s = Settings::from_env(&known)?;

        let paths = Paths::new(s.get(ROOT).unwrap_or("/"));
        let database_host = match s.get(DATABASE_HOST) {
            Some(host) => host.to_string(),
            None => paths.database_socket_folder().to_string_lossy().into_owned(),
        };
        let mut feeds = Vec::new();
        for (segment, name) in &feed_names {
            if let Some(address) = s.parse(name, str::parse)? {
                feeds.push((*segment, address));
            }
        }
        let standard = Logging::default();
        let logging = Logging {
            json: s.parse(LOG_JSON, str::parse)?.unwrap_or(standard.json),
            level: s.parse(LOG_LEVEL, str::parse)?.unwrap_or(standard.level),
            environment: s.parse(ENVIRONMENT, str::parse)?.unwrap_or(standard.environment),
        };
        Ok(Self {
            paths,
            database_host,
            logging,
            feeds,
            folders: s.parse(FOLDERS, str::parse)?.unwrap_or_default(),
            web_address: s.parse(WEB_ADDRESS, str::parse)?.unwrap_or(Ipv4Addr::LOCALHOST.into()),
            web_port: s.parse(WEB_PORT, str::parse)?.unwrap_or(8080),
            // a program that somebody only tries out asks nobody for anything
            downloads: s.parse(DOWNLOADS, str::parse)?.unwrap_or(false),
        })
    }
}
