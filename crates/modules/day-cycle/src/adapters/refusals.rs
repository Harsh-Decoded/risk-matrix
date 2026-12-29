//! Keeps refused sign-ins in a small file, for the next start of the program.

use std::io;
use std::path::Path;

use crate::domain::logins::Refusals;

/// `None` when nothing was refused, or when nobody can read any more what was.
pub fn read(path: &Path) -> Option<Refusals> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

pub fn write(path: &Path, refusals: Option<&Refusals>) -> io::Result<()> {
    let Some(refusals) = refusals else {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    };
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // a stop in the middle must not leave half a file
    let part = path.with_extension("part");
    std::fs::write(&part, serde_json::to_vec(refusals)?)?;
    std::fs::rename(part, path)
}
