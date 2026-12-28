//! Settings that stand in a text file as lines of `name = value`.

use std::fmt;
use std::str::FromStr;

/// Something in the settings that cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub what: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.what)
    }
}

struct Entry {
    line: usize,
    key: String,
    value: String,
    used: bool,
}

/// Entries that belong together, such as those of one layout.
pub struct Entries {
    /// Where they begin.
    pub line: usize,
    entries: Vec<Entry>,
}

impl Entries {
    pub fn new(line: usize) -> Self {
        Self { line, entries: Vec::new() }
    }

    /// A whole file of entries. Lines that begin with # are remarks.
    pub fn read(text: &str) -> (Self, Vec<Problem>) {
        let mut out = Self::new(1);
        let mut problems = Vec::new();
        for (at, line) in text.lines().enumerate() {
            let entry = line.trim().trim_start_matches('\u{feff}');
            if !entry.is_empty() && !entry.starts_with('#') {
                problems.extend(out.add(at + 1, entry).err());
            }
        }
        (out, problems)
    }

    pub fn add(&mut self, line: usize, entry: &str) -> Result<(), Problem> {
        let problem = |what: String| Err(Problem { line, what });
        let Some((key, value)) = entry.split_once('=').map(|(key, value)| (key.trim(), value.trim())) else {
            return problem(format!("{entry:?} is not a name, = and a value"));
        };
        if value.is_empty() {
            return problem("the value is missing".into());
        }
        if self.entries.iter().any(|e| e.key == key) {
            return problem(format!("{key} is there twice"));
        }
        self.entries.push(Entry { line, key: key.into(), value: value.into(), used: false });
        Ok(())
    }

    /// The value and its line.
    fn text(&mut self, key: &str) -> Option<(usize, String)> {
        let entry = self.entries.iter_mut().find(|e| e.key == key)?;
        entry.used = true;
        Some((entry.line, entry.value.clone()))
    }

    pub fn maybe<T: FromStr<Err: fmt::Display>>(&mut self, key: &str) -> Result<Option<T>, Problem> {
        let Some((line, text)) = self.text(key) else { return Ok(None) };
        text.parse().map(Some).map_err(|e: T::Err| Problem { line, what: format!("{key}: {e}") })
    }

    pub fn need<T: FromStr<Err: fmt::Display>>(&mut self, key: &str) -> Result<T, Problem> {
        self.maybe(key)?.ok_or_else(|| Problem { line: self.line, what: format!("{key} is missing") })
    }

    pub fn separator(&mut self) -> Result<char, Problem> {
        let (line, text) = self.text("separator").unwrap_or((self.line, "comma".into()));
        match text.as_str() {
            "comma" => Ok(','),
            "semicolon" => Ok(';'),
            "tab" => Ok('\t'),
            "pipe" => Ok('|'),
            one => one.parse().map_err(|_| {
                let what = "separator: comma, semicolon, tab, pipe or one character".into();
                Problem { line, what }
            }),
        }
    }

    /// In a fixed order, so that a change can be noticed.
    pub fn words(&self) -> String {
        let mut lines: Vec<String> = self.entries.iter().map(|e| format!("{}={}", e.key, e.value)).collect();
        lines.sort();
        lines.join("\n")
    }

    /// Names that nobody asked for. A misspelled one must not go unnoticed.
    pub fn leftovers(&self) -> impl Iterator<Item = Problem> {
        let unused = self.entries.iter().filter(|e| !e.used);
        unused.map(|e| Problem { line: e.line, what: format!("{:?} means nothing here", e.key) })
    }
}
