//! Applies the module rules to the code as it is.

use std::path::{Path, PathBuf};
use std::process::Command;

use architecture::{
    MODULES, dependency_problem, entries_without_event, foreign_tables, impure_name, line_with_name, place_problem,
};
use serde_json::Value;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn rust_files(folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn module_folder(name: &str) -> PathBuf {
    root().join("crates/modules").join(name)
}

/// Every module that has code, with its source files.
fn modules() -> Vec<(&'static str, &'static str, Vec<PathBuf>)> {
    let mut out = Vec::new();
    for m in &MODULES {
        let mut files = Vec::new();
        rust_files(&module_folder(m.name).join("src"), &mut files);
        if !files.is_empty() {
            out.push((m.name, m.schema, files));
        }
    }
    assert!(!out.is_empty(), "no module found, so nothing was checked");
    out
}

fn report(problems: Vec<String>) {
    assert!(problems.is_empty(), "\n  {}\n", problems.join("\n  "));
}

#[test]
fn modules_use_only_what_they_may() {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--no-deps", "--offline", "--format-version", "1"])
        .current_dir(root())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    let packages = data["packages"].as_array().unwrap();
    let ours: Vec<&str> = packages.iter().map(|p| p["name"].as_str().unwrap()).collect();
    let mut problems = Vec::new();
    for package in packages {
        let name = package["name"].as_str().unwrap();
        for dependency in package["dependencies"].as_array().unwrap() {
            let used = dependency["name"].as_str().unwrap();
            if ours.contains(&used) {
                problems.extend(dependency_problem(name, used));
            }
        }
    }
    report(problems);
}

#[test]
fn modules_stand_in_their_folder_and_nothing_else_does() {
    let mut problems = Vec::new();
    for entry in std::fs::read_dir(root().join("crates/modules")).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if !MODULES.iter().any(|m| m.name == name) {
            problems.push(format!("crates/modules/{name} is not one of the modules"));
        }
    }
    for m in MODULES.iter().filter(|m| root().join("crates").join(m.name).exists()) {
        problems.push(format!("crates/{} belongs in crates/modules", m.name));
    }
    report(problems);
}

#[test]
fn every_module_has_the_same_folders_inside() {
    let mut problems = Vec::new();
    for (name, _, _) in modules() {
        for entry in std::fs::read_dir(module_folder(name).join("src")).unwrap() {
            let entry = entry.unwrap();
            let problem = place_problem(&entry.file_name().to_string_lossy(), entry.path().is_dir());
            problems.extend(problem.map(|p| format!("{name}: {p}")));
        }
    }
    report(problems);
}

#[test]
fn modules_touch_only_their_own_tables() {
    let mut problems = Vec::new();
    for (name, schema, files) in modules() {
        for file in files {
            for table in foreign_tables(schema, &std::fs::read_to_string(&file).unwrap()) {
                problems.push(format!("{}: the {name} module reads or writes {table}", file.display()));
            }
        }
    }
    report(problems);
}

#[test]
fn calculations_are_pure() {
    let mut problems = Vec::new();
    for (_, _, files) in modules() {
        for file in files.iter().filter(|f| f.components().any(|c| c.as_os_str() == "domain")) {
            if let Some(found) = impure_name(&std::fs::read_to_string(file).unwrap()) {
                problems.push(format!("{}: a domain file must not use {found}", file.display()));
            }
        }
    }
    report(problems);
}

#[test]
fn every_log_entry_has_an_event_name() {
    let mut files = Vec::new();
    rust_files(&root().join("crates"), &mut files);
    let mut problems = Vec::new();
    for file in files.iter().filter(|f| !f.starts_with(root().join("crates/architecture"))) {
        for line in entries_without_event(&std::fs::read_to_string(file).unwrap()) {
            problems.push(format!("{}:{line}: the log entry must start with event = \"...\"", file.display()));
        }
    }
    report(problems);
}

#[test]
fn the_product_name_stands_in_the_brand_folder_only() {
    let name = std::fs::read_to_string(root().join("brand/name.txt")).unwrap();
    let out = Command::new("git")
        .args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
        .current_dir(root())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let files = String::from_utf8(out.stdout).unwrap();
    let mut problems = Vec::new();
    for file in files.split_terminator('\0').filter(|f| !f.starts_with("brand/")) {
        if line_with_name(&name, file).is_some() {
            problems.push(format!("{file}: the file's own name contains the product's name"));
        }
        // a file that is deleted but not yet committed is still listed
        let Ok(content) = std::fs::read(root().join(file)) else { continue };
        if let Some(line) = line_with_name(&name, &String::from_utf8_lossy(&content)) {
            problems.push(format!("{file}:{}: contains the product's name", line + 1));
        }
    }
    report(problems);
}

#[test]
fn the_first_migration_creates_every_modules_schema() {
    let sql = std::fs::read_to_string(root().join("migrations/0001_module_schemas.sql")).unwrap();
    let missing =
        MODULES.iter().filter(|m| !sql.contains(&format!("CREATE SCHEMA {};", m.schema))).map(|m| m.schema.to_string());
    report(missing.collect());
}
