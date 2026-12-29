//! Fixed folders. Only their common root can move, so that a developer can run the programs without a container.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Paths {
    root: PathBuf,
}

impl Paths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Local sockets on which the containers talk to each other.
    pub fn socket(&self, role: &str) -> PathBuf {
        self.root.join("run/app").join(format!("{role}.sock"))
    }

    pub fn database_socket_folder(&self) -> PathBuf {
        self.root.join("run/postgresql")
    }

    pub fn secret(&self, name: &str) -> PathBuf {
        self.root.join("run/secrets").join(name)
    }

    /// Core's own small files.
    pub fn state(&self) -> PathBuf {
        self.root.join("state")
    }

    /// Exchange files, uploads and reports: written by intake, read by core.
    pub fn files(&self) -> PathBuf {
        self.root.join("files")
    }

    /// Files that describe other systems' formats, put there by hand once.
    pub fn settings(&self) -> PathBuf {
        self.root.join("settings")
    }

    /// The exchanges' margin files, packed.
    pub fn margin_files(&self) -> PathBuf {
        self.files().join("margin")
    }

    /// What was fetched from the exchanges, as they packed it, with a folder for each day.
    pub fn downloads(&self) -> PathBuf {
        self.files().join("downloads")
    }

    /// Folders of other machines, one below this for each.
    pub fn shares(&self) -> PathBuf {
        self.root.join("shares")
    }

    pub fn share(&self, name: &str) -> PathBuf {
        self.shares().join(name)
    }

    /// Certificate and key of the pages, if they have some.
    pub fn https(&self) -> PathBuf {
        self.root.join("https")
    }

    /// The built screens.
    pub fn screens(&self) -> PathBuf {
        self.root.join("ui")
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}
