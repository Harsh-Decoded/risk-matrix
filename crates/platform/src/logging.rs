//! One line for each event, to standard output, where `docker compose logs` finds it.
//!
//! Every line has the time in UTC, the level, the program, its version, the environment, a trace number, the name of the
//! event and a sentence. Names of events never change, because searches depend on them.

use std::fmt::{self, Write as _};
use std::str::FromStr;

use jiff::Timestamp;
use kernel::TraceId;
use tracing::level_filters::LevelFilter;
use tracing::{Event, Subscriber};
use tracing_subscriber::filter::Targets;
use tracing_subscriber::fmt::format::{DefaultFields, JsonFields, Writer};
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt;

use crate::VERSION;

/// Libraries that write about every packet or statement. Only their warnings are written, whatever the level is.
const TALKATIVE: [&str; 6] = ["h2", "hyper", "hyper_util", "sqlx", "tonic", "tower"];

/// The event of a line that a library wrote.
const OF_A_LIBRARY: &str = "library.message";

/// What the installation chooses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logging {
    /// JSON for a server, plain text for a person.
    pub json: bool,
    pub level: Level,
    pub environment: Environment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level(LevelFilter);

/// Where the program runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Environment {
    Dev,
    Test,
    Staging,
    Prod,
}

impl FromStr for Level {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Ok(Self(match text {
            "error" => LevelFilter::ERROR,
            "warn" => LevelFilter::WARN,
            "info" => LevelFilter::INFO,
            "debug" => LevelFilter::DEBUG,
            "trace" => LevelFilter::TRACE,
            _ => return Err("use error, warn, info, debug or trace"),
        }))
    }
}

impl Environment {
    const ALL: [Self; 4] = [Self::Dev, Self::Test, Self::Staging, Self::Prod];

    fn name(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Test => "test",
            Self::Staging => "staging",
            Self::Prod => "prod",
        }
    }
}

impl FromStr for Environment {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::ALL.into_iter().find(|e| e.name() == text).ok_or("use dev, test, staging or prod")
    }
}

impl Default for Logging {
    fn default() -> Self {
        Self { json: false, level: Level(LevelFilter::INFO), environment: Environment::Dev }
    }
}

/// `service` is the program: core, intake, web or migrate.
pub fn start(service: &'static str, how: &Logging) {
    let filter = TALKATIVE.into_iter().fold(Targets::new().with_default(how.level.0), |f, name| {
        f.with_target(name, how.level.0.min(LevelFilter::WARN))
    });
    let line = Line { service, environment: how.environment, json: how.json };
    let lines = tracing_subscriber::fmt::layer().event_format(line).with_ansi(false);
    if how.json {
        tracing_subscriber::registry().with(lines.fmt_fields(JsonFields::new())).with(filter).init();
    } else {
        tracing_subscriber::registry().with(lines.fmt_fields(DefaultFields::new())).with(filter).init();
    }
    // instead of the standard way, which writes several lines without any of the fields
    std::panic::set_hook(Box::new(|info| tracing::error!(event = "program.panicked", "{info}")));
}

struct Line {
    service: &'static str,
    environment: Environment,
    json: bool,
}

impl<S, N> FormatEvent<S, N> for Line
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(&self, context: &FmtContext<'_, S, N>, mut out: Writer<'_>, event: &Event<'_>) -> fmt::Result {
        let mut fields = String::new();
        context.format_fields(Writer::new(&mut fields), event)?;
        let about = event.metadata();
        let library = about.fields().field("event").is_none().then_some(about.target());
        out.write_str(&without_pans(self.text(
            Timestamp::now(),
            about.level(),
            TraceId::current(),
            library,
            &fields,
        )?))
    }
}

impl Line {
    /// `fields` are written as JSON or as text already, as `json` says. `library` is there when they name no event.
    fn text(
        &self,
        at: Timestamp,
        level: &tracing::Level,
        trace: TraceId,
        library: Option<&str>,
        fields: &str,
    ) -> Result<String, fmt::Error> {
        let at = at.strftime("%Y-%m-%dT%H:%M:%S%.3fZ");
        let (service, environment) = (self.service, self.environment.name());
        let mut out = String::new();
        if self.json {
            write!(out, r#"{{"timestamp":"{at}","level":"{level}","service":"{service}","version":"{VERSION}","#)?;
            write!(out, r#""environment":"{environment}","trace_id":"{trace}""#)?;
            if let Some(library) = library {
                write!(out, r#","event":"{OF_A_LIBRARY}","library":"{library}""#)?;
            }
            let fields = fields.strip_prefix('{').and_then(|f| f.strip_suffix('}')).unwrap_or_default();
            let between = if fields.is_empty() { "" } else { "," };
            writeln!(out, "{between}{fields}}}")?;
        } else {
            write!(out, "{at} {level:<5} {service} {VERSION} {environment} {trace} {fields}")?;
            if let Some(library) = library {
                write!(out, " event=\"{OF_A_LIBRARY}\" library=\"{library}\"")?;
            }
            writeln!(out)?;
        }
        Ok(out)
    }
}

/// Hides everything of a PAN but its last four characters. No line should have one. This is for the message of a
/// library or a line of a file that nobody thought of.
pub fn without_pans(line: String) -> String {
    const LENGTH: usize = 10;
    let is_pan = |bytes: &[u8]| {
        let (letters, rest) = bytes.split_at(5);
        letters.iter().all(u8::is_ascii_alphabetic)
            && rest[..4].iter().all(u8::is_ascii_digit)
            && rest[4].is_ascii_alphabetic()
    };
    let bytes = line.as_bytes();
    let is_word = |at: Option<usize>| at.and_then(|at| bytes.get(at)).is_some_and(u8::is_ascii_alphanumeric);
    // the letter of \n or \t, which stand for a new line and a tab
    let is_escape = |at: usize| at.checked_sub(2).is_some_and(|at| bytes[at] == b'\\');
    let found: Vec<usize> = (0..(bytes.len() + 1).saturating_sub(LENGTH))
        .filter(|at| is_pan(&bytes[*at..at + LENGTH]))
        .filter(|at| (!is_word(at.checked_sub(1)) || is_escape(*at)) && !is_word(Some(at + LENGTH)))
        .collect();
    let mut out = line;
    for at in found {
        out.replace_range(at..at + LENGTH - 4, "******");
    }
    out
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::{Arc, Mutex};

    use serde_json::Value;
    use tracing_subscriber::fmt::MakeWriter;

    use super::*;

    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Kept {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl MakeWriter<'_> for Kept {
        type Writer = Self;

        fn make_writer(&self) -> Self {
            self.clone()
        }
    }

    fn logged(json: bool, work: impl FnOnce()) -> String {
        let kept = Kept::default();
        let line = Line { service: "core", environment: Environment::Test, json };
        let lines = tracing_subscriber::fmt::layer().event_format(line).with_ansi(false).with_writer(kept.clone());
        if json {
            let lines = tracing_subscriber::registry().with(lines.fmt_fields(JsonFields::new()));
            tracing::subscriber::with_default(lines, work);
        } else {
            tracing::subscriber::with_default(tracing_subscriber::registry().with(lines), work);
        }
        String::from_utf8(kept.0.lock().unwrap().clone()).unwrap()
    }

    #[test]
    fn every_line_says_when_who_what_and_why() {
        let text = logged(true, || tracing::warn!(event = "feed.stopped", segment = "MCX", "a \"quoted\"\nreason"));
        let line: Value = serde_json::from_str(&text).unwrap();
        for (name, value) in [
            ("level", "WARN"),
            ("service", "core"),
            ("version", VERSION),
            ("environment", "test"),
            ("trace_id", &TraceId::current().to_string()),
            ("event", "feed.stopped"),
            ("segment", "MCX"),
            ("message", "a \"quoted\"\nreason"),
        ] {
            assert_eq!(line[name], *value, "{name}");
        }
        let at = line["timestamp"].as_str().unwrap();
        assert!(at.parse::<Timestamp>().is_ok() && at.len() == "2026-12-29T04:30:00.000Z".len(), "{at}");
        assert_eq!(text.lines().count(), 1);
    }

    #[test]
    fn a_person_gets_the_same_as_text() {
        let text = logged(false, || tracing::info!(event = "program.started", "started"));
        assert!(text.contains(" INFO  core ") && text.contains("started event=\"program.started\""), "{text}");
        assert!(!text.contains("library"), "{text}");
    }

    #[test]
    fn the_line_of_a_library_has_an_event_too() {
        use tracing::warn;
        let write = || warn!(target: "sqlx::query", "slow");
        let line: Value = serde_json::from_str(&logged(true, write)).unwrap();
        assert_eq!((&line["event"], &line["library"]), (&OF_A_LIBRARY.into(), &"sqlx::query".into()));
        assert!(logged(false, write).ends_with("slow event=\"library.message\" library=\"sqlx::query\"\n"));
    }

    #[test]
    fn a_pan_shows_its_last_four_characters_only() {
        let text = logged(true, || tracing::error!(event = "file.refused", line = "7,ABCDE1234F,x", "of abcde1234f"));
        assert!(text.contains("7,******234F,x") && text.contains("of ******234f"), "{text}");
        let text = logged(true, || tracing::error!(event = "file.refused", "two lines\nABCDE1234F"));
        assert!(text.contains("******234F") && !text.contains("ABCDE"), "{text}");
        for fine in ["NIFTY26DEC24000CE", "XABCDE1234F", "ABCDE1234F5", "ABCDE1234", ""] {
            assert_eq!(without_pans(fine.into()), fine);
        }
        assert_eq!(without_pans("é ABCDE1234F".into()), "é ******234F");
    }

    #[test]
    fn unknown_levels_and_environments_are_refused() {
        assert!("debug".parse::<Level>().is_ok() && "prod".parse::<Environment>().is_ok());
        assert!("verbose".parse::<Level>().is_err() && "live".parse::<Environment>().is_err());
    }
}
