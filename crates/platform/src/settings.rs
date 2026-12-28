//! Settings of the installation, read once at start from `RMX_` environment variables.
//!
//! A name nobody knows stops the program: a mistyped setting that is silently ignored is found only when something
//! is missing on a trading day.

use std::collections::BTreeMap;

pub const PREFIX: &str = "RMX_";

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum SettingError {
    #[error("unknown setting {0}")]
    Unknown(String),
    #[error("setting {name}: {reason}")]
    Invalid { name: String, reason: String },
}

#[derive(Debug, Clone)]
pub struct Settings {
    values: BTreeMap<String, String>,
}

impl Settings {
    pub fn from_env(known: &[&str]) -> Result<Self, SettingError> {
        Self::from_pairs(std::env::vars(), known)
    }

    pub fn from_pairs(pairs: impl IntoIterator<Item = (String, String)>, known: &[&str]) -> Result<Self, SettingError> {
        let mut values = BTreeMap::new();
        for (name, value) in pairs.into_iter().filter(|(name, _)| name.starts_with(PREFIX)) {
            if !known.contains(&name.as_str()) {
                return Err(SettingError::Unknown(name));
            }
            values.insert(name, value.trim().to_string());
        }
        Ok(Self { values })
    }

    /// An empty value counts as not set, because Compose passes an unset variable on as an empty one.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str).filter(|v| !v.is_empty())
    }

    pub fn parse<T, E: std::fmt::Display>(
        &self,
        name: &str,
        read: impl FnOnce(&str) -> Result<T, E>,
    ) -> Result<Option<T>, SettingError> {
        self.get(name)
            .map(|v| read(v).map_err(|e| SettingError::Invalid { name: name.to_string(), reason: e.to_string() }))
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(pairs: &[(&str, &str)]) -> Result<Settings, SettingError> {
        Settings::from_pairs(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())), &["RMX_PORT", "RMX_ROOT"])
    }

    #[test]
    fn a_mistyped_name_is_refused_and_foreign_ones_are_left_alone() {
        assert_eq!(read(&[("RMX_PROT", "1")]).unwrap_err(), SettingError::Unknown("RMX_PROT".into()));
        assert!(read(&[("PATH", "/bin")]).is_ok());
    }

    #[test]
    fn empty_is_not_set_and_a_bad_value_names_its_setting() {
        let s = read(&[("RMX_PORT", "80x"), ("RMX_ROOT", " ")]).unwrap();
        assert_eq!(s.get("RMX_ROOT"), None);
        let e = s.parse("RMX_PORT", str::parse::<u16>).unwrap_err();
        assert!(e.to_string().starts_with("setting RMX_PORT: "), "{e}");
    }
}
