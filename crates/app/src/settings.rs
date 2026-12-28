//! What differs from one installation to the next. Everything the desk can choose will live in the database instead.

use anyhow::Result;
use kernel::Segment;
use market_data::FeedAddress;
use platform::folders::FolderList;
use platform::paths::Paths;
use platform::settings::Settings;

#[derive(Clone)]
pub struct Installation {
    pub paths: Paths,
    pub database_host: String,
    pub log_json: bool,
    pub feeds: Vec<(Segment, FeedAddress)>,
    pub folders: FolderList,
    pub web_port: u16,
}

const ROOT: &str = "APP_ROOT";
const DATABASE_HOST: &str = "APP_DATABASE_HOST";
const LOG_JSON: &str = "APP_LOG_JSON";
const FOLDERS: &str = "APP_FOLDERS";
const WEB_PORT: &str = "APP_WEB_PORT";
const FEED: &str = "APP_FEED_";

impl Installation {
    pub fn from_env() -> Result<Self> {
        let feed_names = Segment::ALL.map(|s| (s, format!("{FEED}{}", s.code())));
        let mut known = vec![ROOT, DATABASE_HOST, LOG_JSON, FOLDERS, WEB_PORT];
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
        Ok(Self {
            paths,
            database_host,
            log_json: s.parse(LOG_JSON, str::parse)?.unwrap_or(false),
            feeds,
            folders: s.parse(FOLDERS, str::parse)?.unwrap_or_default(),
            web_port: s.parse(WEB_PORT, str::parse)?.unwrap_or(8080),
        })
    }
}
