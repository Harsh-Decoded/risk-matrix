//! The module rules of RiskMatrix, and pure functions that find where one is broken.
//! `tests/architecture.rs` applies them to the workspace, so a broken rule fails the build.

/// One of the ten modules. Not every module has code yet; its rule stands here before its first line is written.
pub struct Module {
    /// The crate is `rmx-<name>` in `crates/<name>`.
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
        may_use: &["reference", "market-data", "trades", "positions", "margin", "notices"],
    },
    Module {
        name: "reports",
        schema: "reports",
        may_use: &["reference", "trades", "positions", "margin", "limits", "day-cycle", "notices"],
    },
];

/// The crates around the modules, with the crates of ours that they may use. `None` means any.
pub const FRAME: [(&str, Option<&[&str]>); 5] = [
    ("rmx-kernel", Some(&[])),
    ("rmx-platform", Some(&["rmx-kernel"])),
    ("rmx-rpc", Some(&["rmx-kernel"])),
    ("rmx-architecture", Some(&[])),
    ("riskmatrix", None),
];

/// Names that have no place in a `domain` folder: files, network, database, threads and the clock.
pub const NOT_PURE: [&str; 12] = [
    "crate::adapters",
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
    let Some(module) = MODULES.iter().find(|m| package.strip_prefix("rmx-") == Some(m.name)) else {
        return Some(format!("{package} is neither a module nor part of the frame: add it to crates/architecture"));
    };
    let fine = dependency == "rmx-kernel"
        || dependency.strip_prefix("rmx-").is_some_and(|name| module.may_use.contains(&name));
    (!fine).then(|| format!("the {} module must not use {dependency}", module.name))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lower_layer_may_look_up_but_not_down() {
        assert_eq!(dependency_problem("rmx-positions", "rmx-market-data"), None);
        assert!(dependency_problem("rmx-market-data", "rmx-positions").is_some());
        assert!(dependency_problem("rmx-kernel", "rmx-platform").is_some());
        assert!(dependency_problem("rmx-surprise", "rmx-kernel").is_some());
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
    fn a_calculation_that_reads_the_clock_is_not_pure() {
        assert_eq!(impure_name("let t = Instant::now();"), Some("Instant::now"));
        assert_eq!(impure_name("// never call Instant::now here\nlet t = at;"), None);
    }
}
