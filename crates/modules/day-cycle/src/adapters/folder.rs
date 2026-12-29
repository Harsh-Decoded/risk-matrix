//! The files of a folder, as they are or packed the way the exchanges pack them.

use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use flate2::read::MultiGzDecoder;
use jiff::civil::Date;
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::domain::input::{Input, recognise};

/// Many times the largest file of an exchange. A packed file can unpack to any size.
const LARGEST: u64 = 1 << 30;

#[derive(Debug, Clone)]
enum Packing {
    None,
    Gzip,
    /// Position in the archive.
    Zip(usize),
}

#[derive(Debug, Clone)]
pub struct FoundFile {
    /// As a person finds it, with the archive it is in.
    pub name: String,
    /// What it is and the date in its name, or `None` when the name says nothing to us.
    pub input: Option<(Input, Option<Date>)>,
    pub modified: SystemTime,
    path: PathBuf,
    packing: Packing,
}

/// Every file in `folder`, by name. A folder that does not exist has none. `recognise` says what a file is by its name.
pub fn list(folder: &Path, recognise: &impl Fn(&str) -> Option<(Input, Option<Date>)>) -> io::Result<Vec<FoundFile>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for entry in entries {
        let path = entry?.path();
        let about = fs::metadata(&path)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if about.is_dir() || name.starts_with('.') {
            continue;
        }
        out.extend(look_into(&path, &name, about.modified()?, recognise));
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// What a file is, or every file in it when it is an archive. `name` tells how it is packed.
pub fn look_into(
    path: &Path,
    name: &str,
    modified: SystemTime,
    recognise: &impl Fn(&str) -> Option<(Input, Option<Date>)>,
) -> Vec<FoundFile> {
    let found = |name: String, inner: &str, packing| FoundFile {
        name,
        input: recognise(inner),
        modified,
        path: path.to_path_buf(),
        packing,
    };
    match name.rsplit_once('.').map(|(stem, end)| (stem, end.to_lowercase())) {
        Some((stem, end)) if end == "gz" => vec![found(name.into(), stem, Packing::Gzip)],
        Some((_, end)) if end == "zip" => match members(path) {
            Ok(members) => {
                let one = |(at, member): (usize, String)| {
                    let inner = member.rsplit('/').next().filter(|n| !n.is_empty())?;
                    Some(found(format!("{inner} in {name}"), inner, Packing::Zip(at)))
                };
                members.into_iter().enumerate().filter_map(one).collect()
            }
            Err(e) => vec![found(format!("{name}, which cannot be opened: {e}"), "", Packing::None)],
        },
        _ => vec![found(name.into(), name, Packing::None)],
    }
}

/// Deletes the files of a folder, except archives and others with something in them that shall stay. The folder goes with
/// its last file. Gives how many files are gone.
pub fn delete(folder: &Path, may_go: impl Fn(&FoundFile) -> bool) -> io::Result<u64> {
    let mut gone = 0;
    let mut is_empty = true;
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if path.is_file() && look_into(&path, &name, SystemTime::UNIX_EPOCH, &recognise).iter().all(&may_go) {
            fs::remove_file(&path)?;
            gone += 1;
        } else {
            is_empty = false;
        }
    }
    if is_empty {
        fs::remove_dir(folder)?;
    }
    Ok(gone)
}

/// What tells whether anything in a folder has changed: name, size and time of every file, and who may read it.
pub type Marks = Vec<(String, u64, SystemTime, [u32; 3])>;

/// Without a look into the files. A folder that does not exist has none.
pub fn marks(folder: &Path) -> io::Result<Marks> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for entry in entries {
        let path = entry?.path();
        let about = match fs::metadata(&path) {
            Ok(about) => about,
            // taken away since the folder was listed
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if !about.is_dir() && !name.starts_with('.') {
            out.push((name, about.len(), about.modified()?, [about.mode(), about.uid(), about.gid()]));
        }
    }
    out.sort();
    Ok(out)
}

fn members(path: &Path) -> io::Result<Vec<String>> {
    let mut archive = ZipArchive::new(File::open(path)?)?;
    (0..archive.len()).map(|at| Ok(archive.by_index_raw(at)?.name()?.into_owned())).collect()
}

impl FoundFile {
    pub fn read(&self) -> io::Result<Vec<u8>> {
        let file = File::open(&self.path)?;
        match self.packing {
            Packing::None => read_all(file),
            Packing::Gzip => read_all(MultiGzDecoder::new(io::BufReader::new(file))),
            Packing::Zip(at) => read_all(ZipArchive::new(file)?.by_index(at)?),
        }
    }

    /// The hash of what is in it. One that cannot be unpacked is told from others by the packed file.
    pub fn hash(&self) -> io::Result<String> {
        let bytes = self.read().or_else(|_| read_all(File::open(&self.path)?))?;
        Ok(hash(&bytes))
    }
}

fn read_all(from: impl Read) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let read = from.take(LARGEST + 1).read_to_end(&mut out)?;
    if read as u64 > LARGEST {
        return Err(io::Error::other("it is far too large"));
    }
    Ok(out)
}

pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;

    use flate2::Compression;
    use flate2::write::GzEncoder;
    use jiff::civil::date;
    use kernel::Segment;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;
    use crate::domain::input::recognise;

    #[test]
    fn a_file_is_the_same_file_plain_or_packed() {
        let folder = std::env::temp_dir().join(format!("folder-test-{}", std::process::id()));
        fs::create_dir_all(folder.join("a folder")).unwrap();
        fs::write(folder.join("NSE_FO_contract_29122026.csv"), "plain").unwrap();
        fs::write(folder.join(".hidden"), "x").unwrap();
        fs::write(folder.join("broken.zip"), "x").unwrap();
        let mut gz =
            GzEncoder::new(File::create(folder.join("NSE_CM_security_29122026.csv.gz")).unwrap(), Compression::fast());
        gz.write_all(b"packed").unwrap();
        gz.finish().unwrap();
        let mut zip = ZipWriter::new(File::create(folder.join("bhavcopy.zip")).unwrap());
        zip.start_file("BhavCopy_NSE_FO_0_0_0_20261228_F_0000.csv", SimpleFileOptions::default()).unwrap();
        zip.write_all(b"zipped").unwrap();
        zip.finish().unwrap();

        let files = list(&folder, &recognise).unwrap();
        let known: Vec<_> = files.iter().filter_map(|f| Some((f.input?, f.read().unwrap()))).collect();
        assert_eq!(
            known,
            [
                ((Input::ClosingPrices(Segment::NseFo), Some(date(2026, 12, 28))), b"zipped".to_vec()),
                ((Input::Contracts(Segment::NseCash), Some(date(2026, 12, 29))), b"packed".to_vec()),
                ((Input::Contracts(Segment::NseFo), Some(date(2026, 12, 29))), b"plain".to_vec()),
            ]
        );
        assert_eq!(files.len(), 4, "the broken archive is named too");
        let before = marks(&folder).unwrap();
        assert_eq!(before.len(), 4, "without the folder and the hidden file");
        assert_eq!(marks(&folder).unwrap(), before);
        fs::set_permissions(folder.join("broken.zip"), fs::Permissions::from_mode(0o600)).unwrap();
        assert_ne!(marks(&folder).unwrap(), before, "whoever could not read it may be able to now");
        let before = marks(&folder).unwrap();
        fs::write(folder.join("broken.zip"), "xy").unwrap();
        assert_ne!(marks(&folder).unwrap(), before);
        fs::remove_dir_all(&folder).unwrap();
        assert!(list(&folder, &recognise).unwrap().is_empty());
    }

    #[test]
    fn the_hash_tells_two_contents_apart() {
        assert!(hash(b"").starts_with("e3b0c44298fc1c14"));
        assert_ne!(hash(b"a"), hash(b"b"));
    }
}
