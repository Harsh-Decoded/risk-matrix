//! Logs go to standard output, where `docker logs` finds them. Times are India time.

use std::fmt;

use rmx_kernel::ist;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::FormatTime;

struct IndiaTime;

impl FormatTime for IndiaTime {
    fn format_time(&self, w: &mut Writer<'_>) -> fmt::Result {
        write!(w, "{}", ist::now().strftime("%Y-%m-%dT%H:%M:%S%.3f%:z"))
    }
}

/// `json` writes one JSON object per line, for a log collector.
pub fn start(json: bool) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let lines = tracing_subscriber::fmt().with_env_filter(filter).with_timer(IndiaTime).with_ansi(false);
    if json {
        lines.json().init()
    } else {
        lines.init()
    }
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(panic = %info, "panicked");
        print(info);
    }));
}
