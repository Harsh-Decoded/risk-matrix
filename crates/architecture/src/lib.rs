//! The rules of this code base, and pure functions that find where one is broken.
//! `tests/architecture.rs` applies them to the workspace, so a broken rule fails the build.

/// One of the ten modules. Not every module has code yet; its rule stands here before its first line is written.
pub struct Module {
    /// Also the name of its crate, in `crates/modules/<name>`.
    pub name: &'static str,
    /// The database schema that only this module reads and writes.
    pub schema: &'static str,
    /// Modules whose public interface it may call. They point up the data layers, never down.
    pub may_use: &'static [&'static str],
}

pub const MODULES: [Module; 10] = [
    Module { name: "reference", schema: "reference", may_use: &[] },
    Module { name: "notices", schema: "notices", may_use: &[] },
    Module { name: "access", schema: "access", may_use: &["reference"] },
    Module { name: "market-data", schema: "market_data", may_use: &["reference"] },
    Module { name: "trades", schema: "trades", may_use: &["reference", "notices"] },
    Module { name: "positions", schema: "positions", may_use: &["reference", "market-data", "trades"] },
    Module { name: "margin", schema: "margin", may_use: &["reference", "market-data", "positions"] },
    Module {
        name: "limits",
        schema: "limits",
        may_use: &["reference", "market-data", "positions", "margin", "notices"],
    },
    Module {
        name: "day-cycle",
        schema: "day_cycle",
        may_use: &["reference", "market-data", "trades", "positions", "margin", "limits", "notices"],
    },
    Module {
        name: "reports",
        schema: "reports",
        may_use: &["reference", "trades", "positions", "margin", "limits", "day-cycle", "notices"],
    },
];

/// The crates around the modules, with the crates of ours that they may use. `None` means any.
pub const FRAME: [(&str, Option<&[&str]>); 6] = [
    ("kernel", Some(&[])),
    ("platform", Some(&["kernel"])),
    ("rpc", Some(&["kernel"])),
    ("architecture", Some(&[])),
    (
        "web",
        Some(&[
            "kernel",
            "platform",
            "rpc",
            "access",
            "day-cycle",
            "limits",
            "margin",
            "positions",
            "reference",
            "reports",
            "trades",
        ]),
    ),
    ("app", None),
];

/// The folders a module may have, from the outside to the inside.
pub const FOLDERS: [&str; 3] = ["adapters", "application", "domain"];

/// Names that have no place in a `domain` folder: the outer folders, files, network, database, threads and the clock.
pub const NOT_PURE: [&str; 13] = [
    "crate::adapters",
    "crate::application",
    "sqlx",
    "tokio",
    "tonic",
    "socket2",
    "std::fs",
    "std::net::Udp",
    "std::net::Tcp",
    "std::thread",
    "Instant::now",
    "Timestamp::now",
    "ist::now",
];

/// What is wrong with `package` using `dependency`, both crates of this workspace.
pub fn dependency_problem(package: &str, dependency: &str) -> Option<String> {
    if let Some((_, allowed)) = FRAME.iter().find(|(name, _)| *name == package) {
        let fine = allowed.is_none_or(|list| list.contains(&dependency));
        return (!fine).then(|| format!("{package} must not use {dependency}"));
    }
    let Some(module) = MODULES.iter().find(|m| m.name == package) else {
        return Some(format!("{package} is neither a module nor part of the frame: add it to crates/architecture"));
    };
    let fine = dependency == "kernel" || module.may_use.contains(&dependency);
    (!fine).then(|| format!("the {} module must not use {dependency}", module.name))
}

/// What is wrong with an entry named `name` in a module's `src` folder.
pub fn place_problem(name: &str, is_folder: bool) -> Option<String> {
    let fine = if is_folder { FOLDERS.contains(&name) } else { name == "lib.rs" };
    (!fine).then(|| format!("{name} must stand in one of the folders {}", FOLDERS.join(", ")))
}

/// Tables of other modules named by the SQL in `source`, as `schema.table`.
pub fn foreign_tables(own_schema: &str, source: &str) -> Vec<String> {
    const BEFORE_A_TABLE: [&str; 6] = ["from", "join", "into", "update", "table", "only"];
    let mut out = Vec::new();
    let words: Vec<&str> =
        source.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).filter(|w| !w.is_empty()).collect();
    for pair in words.windows(2) {
        if !BEFORE_A_TABLE.contains(&pair[0].to_ascii_lowercase().as_str()) {
            continue;
        }
        if let Some((schema, table)) = pair[1].split_once('.')
            && !table.is_empty()
            && schema != own_schema
            && MODULES.iter().any(|m| m.schema == schema)
        {
            out.push(pair[1].to_string());
        }
    }
    out
}

/// The first name in `source` that a pure calculation must not contain. Comments may mention them.
pub fn impure_name(source: &str) -> Option<&'static str> {
    let code: String = source.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    NOT_PURE.into_iter().find(|name| code.contains(name))
}

/// What is wrong with the log entries in `source`, with the line of each, counted from 1.
pub fn log_entry_problems(source: &str) -> Vec<(usize, String)> {
    const ENTRIES: [&str; 5] = ["trace!(", "debug!(", "info!(", "warn!(", "error!("];
    /// Every line has these already.
    const TAKEN: [&str; 8] =
        ["timestamp", "level", "service", "version", "environment", "trace_id", "library", "message"];
    let mut out = Vec::new();
    for (at, _) in source.match_indices("tracing::") {
        let entry = &source[at + "tracing::".len()..];
        let Some(inside) = ENTRIES.iter().find_map(|name| entry.strip_prefix(name)) else { continue };
        let line = source[..at].matches('\n').count() + 1;
        if !inside.trim_start().starts_with("event = \"") {
            out.push((line, "must start with event = \"...\"".into()));
        }
        let fields = inside.split(");").next().unwrap_or_default();
        for name in TAKEN.into_iter().filter(|name| has_field(fields, name)) {
            out.push((line, format!("needs another name for its field {name}, which every line has")));
        }
    }
    out
}

/// Fields are written as `name = value`, `%name` or `?name`.
fn has_field(fields: &str, name: &str) -> bool {
    fields.match_indices(name).any(|(at, _)| {
        let before = fields[..at].chars().next_back();
        let after = fields[at + name.len()..].trim_start();
        match before {
            Some('%' | '?') => after.starts_with(','),
            Some(c) if c.is_whitespace() => after.starts_with('=') && !after.starts_with("=="),
            _ => false,
        }
    })
}

/// The first line of `text` that names the product, in any of the ways a name of several words is written.
pub fn line_with_name(name: &str, text: &str) -> Option<usize> {
    let words = words(name);
    assert!(!words.is_empty(), "the product has no name");
    let spellings = ["", " ", "-", "_"].map(|between| words.join(between));
    text.lines().position(|line| {
        let line = line.to_lowercase();
        spellings.iter().any(|s| line.contains(s))
    })
}

/// `OneName`, `One Name` and `one-name` are the same two words.
fn words(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut previous = ' ';
    for c in name.chars() {
        if c.is_alphanumeric() {
            let starts = !previous.is_alphanumeric() || (c.is_uppercase() && previous.is_lowercase());
            if starts {
                out.push(String::new());
            }
            out.last_mut().expect("the first letter starts a word").extend(c.to_lowercase());
        }
        previous = c;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lower_layer_may_look_up_but_not_down() {
        assert_eq!(dependency_problem("positions", "market-data"), None);
        assert!(dependency_problem("market-data", "positions").is_some());
        assert!(dependency_problem("kernel", "platform").is_some());
        assert!(dependency_problem("surprise", "kernel").is_some());
    }

    #[test]
    fn a_file_beside_the_folders_of_a_module_is_out_of_place() {
        assert_eq!(place_problem("lib.rs", false), None);
        assert_eq!(place_problem("domain", true), None);
        assert!(place_problem("load.rs", false).is_some());
        assert!(place_problem("helpers", true).is_some());
    }

    #[test]
    fn no_two_modules_use_each_other() {
        for (at, module) in MODULES.iter().enumerate() {
            for used in module.may_use {
                let place = MODULES.iter().position(|m| m.name == *used).expect("a module that exists");
                assert!(place < at, "{} uses {used}, which stands below it", module.name);
            }
        }
    }

    #[test]
    fn another_modules_table_is_found_in_sql_only() {
        let source = r#"sqlx::query("SELECT 1 FROM positions.opening p LEFT JOIN trades.trade t"); positions.len();"#;
        assert_eq!(foreign_tables("positions", source), ["trades.trade"]);
        assert!(foreign_tables("trades", "UPDATE\n  margin.peak_snapshot SET x = 1").len() == 1);
    }

    #[test]
    fn the_product_name_is_found_however_it_is_written() {
        for text in ["OneName", "one-name:local", "ONE_NAME_TAG", "the One Name page", "/run/onename"] {
            assert_eq!(line_with_name("OneName", &format!("first line\n{text}")), Some(1), "{text}");
            assert_eq!(line_with_name("One Name", text), Some(0), "{text}");
        }
        assert_eq!(line_with_name("OneName", "one other name"), None);
    }

    #[test]
    fn a_log_entry_starts_with_the_name_of_its_event() {
        let good = "tracing::info!(event = \"day.loaded\", \"loaded\");\ntracing::error!(\n    event = \"x\",\n);";
        assert!(log_entry_problems(good).is_empty());
        let lines = |source| log_entry_problems(source).into_iter().map(|(line, _)| line).collect::<Vec<_>>();
        assert_eq!(lines("let x = 1;\n    tracing::warn!(\"slow\");"), [2]);
    }

    #[test]
    fn a_log_entry_uses_no_name_that_every_line_has() {
        let entry = |field: &str| format!("tracing::info!(event = \"x\", {field}, \"a level\");");
        for bad in ["version = 3", "level = %l", "%service", "?trace_id"] {
            assert_eq!(log_entry_problems(&entry(bad)).len(), 1, "{bad}");
        }
        for fine in ["schema_version = 3", "price = %p.level", "same = a.version == b"] {
            assert!(log_entry_problems(&entry(fine)).is_empty(), "{fine}");
        }
    }

    #[test]
    fn a_calculation_that_reads_the_clock_is_not_pure() {
        assert_eq!(impure_name("let t = Instant::now();"), Some("Instant::now"));
        assert_eq!(impure_name("// never call Instant::now here\nlet t = at;"), None);
    }
}
