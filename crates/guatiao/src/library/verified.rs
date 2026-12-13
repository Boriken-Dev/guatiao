// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The copies verified loading keeps under
//! [`Placement::Copy`](super::Placement::Copy), and their removal.
//!
//! A copy is `<dir>/<hex>/<name>`: `<hex>` the SHA-256 of its bytes in 64
//! lowercase hex digits, `<name>` the file name the library was loaded
//! from (Windows binds imports by module name, so a copy answers the same
//! one). A load finding a copy whose bytes hash to its `<hex>` maps it
//! without writing (`Verified::reused`); one whose bytes do not is
//! replaced. A copy is written whole under a temporary name in the same
//! directory and then renamed into place, so no reader sees part of one.
//!
//! guatiao removes nothing on its own: [`copies`] lists what a directory
//! holds and [`remove_copies`] removes what the host's `keep` lets go. No
//! lock file is needed: Windows refuses to delete a copy any process holds
//! or maps, and that copy is reported as held; elsewhere a mapped copy is
//! mapped through its descriptor and outlives its deletion.

#![forbid(unsafe_code)]

use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::verify::Weakening;

/// One copy a directory holds.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct KeptCopy {
    /// `<dir>/<hex>/<name>`.
    pub path: PathBuf,
    /// `sha256:` and the 64 hex digits its directory is named by, as
    /// [`Verified::sha256`](super::Verified::sha256) writes them.
    pub sha256: String,
    /// The file name the library was loaded from.
    pub name: String,
    /// When it was written, as its file system says.
    pub modified: SystemTime,
}

/// What [`remove_copies`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Removal {
    /// The copies removed.
    pub removed: Vec<PathBuf>,
    /// The copies that could not be removed, each with the system's
    /// reason: on Windows, one a process holds or maps.
    pub held: Vec<(PathBuf, String)>,
}

/// Every copy kept in `dir`, in no particular order. A directory that is
/// not named by a digest, a file being written, and anything else that is
/// not a copy is passed over.
///
/// # Errors
///
/// `dir` cannot be read. A `<hex>` directory or a copy that cannot be read
/// is passed over.
pub fn copies(dir: &Path) -> io::Result<Vec<KeptCopy>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        let Some(hex) = entry
            .file_name()
            .to_str()
            .filter(|h| is_digest(h))
            .map(String::from)
        else {
            continue;
        };
        let Ok(inner) = std::fs::read_dir(entry.path()) else {
            continue;
        };
        for file in inner.flatten() {
            let Some(name) = file.file_name().to_str().map(String::from) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let Ok(meta) = file.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            found.push(KeptCopy {
                path: file.path(),
                sha256: format!("sha256:{hex}"),
                name,
                modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            });
        }
    }
    Ok(found)
}

/// Removes every copy in `dir` that `keep` answers `false` for, and its
/// `<hex>` directory once nothing is left in it. Nothing is removed unless
/// `keep` says so; a load never removes a copy.
///
/// # Errors
///
/// `dir` cannot be read; nothing was removed. A copy that cannot be
/// removed is reported in [`Removal::held`].
pub fn remove_copies(dir: &Path, mut keep: impl FnMut(&KeptCopy) -> bool) -> io::Result<Removal> {
    let mut removal = Removal::default();
    for copy in copies(dir)? {
        if keep(&copy) {
            continue;
        }
        match std::fs::remove_file(&copy.path) {
            Ok(()) => {
                if let Some(parent) = copy.path.parent() {
                    // Refused while anything else is in it, which is the
                    // point.
                    let _ = std::fs::remove_dir(parent);
                }
                removal.removed.push(copy.path);
            }
            Err(e) => removal.held.push((copy.path, e.to_string())),
        }
    }
    Ok(removal)
}

/// Whether `name` is 64 lowercase hex digits.
fn is_digest(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A copy in place, opened for reading: held on Windows (no one may write,
/// rename or delete it while the handle is open), and the descriptor the
/// loader maps through on Linux.
#[derive(Debug)]
pub(crate) struct Copied {
    /// The copy, opened, read through and hashed to its name.
    pub(crate) file: File,
    /// `<dir>/<hex>/<name>`.
    pub(crate) path: PathBuf,
    /// Whether it was there already.
    pub(crate) reused: bool,
    /// [`Weakening::SharedCopyDir`] when the directory needed it.
    pub(crate) weakened: Vec<Weakening>,
}

/// Puts `bytes`, whose SHA-256 is `digest`, at `<dir>/<hex>/<name>` and
/// opens it: a copy there whose bytes hash to `digest` is reused, any other
/// is replaced. `allow_shared` admits a directory another account can
/// write (unix).
///
/// Errors are the reason the bytes cannot be placed, for
/// [`LoadError::Unverifiable`](super::LoadError::Unverifiable).
pub(crate) fn place(
    dir: &Path,
    digest: &[u8; 32],
    name: &OsStr,
    bytes: &[u8],
    allow_shared: bool,
) -> Result<Copied, String> {
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    let mut weakened = Vec::new();
    let inner = dir.join(&hex);
    private_dir(dir).map_err(|e| format!("the copy directory {}: {e}", dir.display()))?;
    private_dir(&inner).map_err(|e| format!("the copy directory {}: {e}", inner.display()))?;
    for at in [dir, &inner] {
        if let Err(why) = owned_alone(at) {
            if !allow_shared {
                return Err(format!(
                    "the copy directory {} {why}, so another account could replace a copy; \
                     allow `shared-copy-dir` to use it",
                    at.display()
                ));
            }
            if weakened.is_empty() {
                weakened.push(Weakening::SharedCopyDir);
            }
        }
    }
    let path = inner.join(name);
    let found = |reused: bool, file: File, weakened: Vec<Weakening>| Copied {
        file,
        path: path.clone(),
        reused,
        weakened,
    };
    if let Some(file) = matching(&path, digest)? {
        return Ok(found(true, file, weakened));
    }
    let temp = write_temp(&inner, name, bytes)?;
    match std::fs::rename(&temp, &path) {
        Ok(()) => match matching(&path, digest)? {
            Some(file) => Ok(found(false, file, weakened)),
            None => Err(format!(
                "the copy written at {} does not read back as the bytes checked",
                path.display()
            )),
        },
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            // Another writer's copy may have taken the name first, and be
            // held already; it is the same bytes if it hashes to them.
            match matching(&path, digest)? {
                Some(file) => Ok(found(true, file, weakened)),
                None => Err(format!(
                    "a copy at {} holds other bytes and cannot be replaced: {e}",
                    path.display()
                )),
            }
        }
    }
}

/// The copy at `path` opened for reading when its bytes hash to `digest`;
/// `None` when there is none, or it holds other bytes.
fn matching(path: &Path, digest: &[u8; 32]) -> Result<Option<File>, String> {
    use sha2::Digest as _;
    let mut file = match open_copy(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(format!(
                "the copy at {} cannot be opened: {e}",
                path.display()
            ));
        }
    };
    let mut hasher = sha2::Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("the copy at {} cannot be read: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let found: [u8; 32] = hasher.finalize().into();
    Ok((found == *digest).then_some(file))
}

/// The copy opened for reading, sharing only reads: no one may write,
/// rename or delete it while the handle is open.
#[cfg(windows)]
fn open_copy(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt as _;
    const FILE_SHARE_READ: u32 = 1;
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
}

/// The copy opened for reading.
#[cfg(not(windows))]
fn open_copy(path: &Path) -> io::Result<File> {
    File::open(path)
}

/// `bytes` written whole into a new file under a name beside `name`'s that
/// no reader takes for a copy; its path.
fn write_temp(inner: &Path, name: &OsStr, bytes: &[u8]) -> Result<PathBuf, String> {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut last = None;
    for attempt in 0..16u32 {
        let mut temp_name = std::ffi::OsString::from(".");
        temp_name.push(name);
        temp_name.push(format!(".{}-{stamp}-{attempt}.tmp", std::process::id()));
        let temp = inner.join(temp_name);
        match create_new(&temp) {
            Ok(mut file) => {
                let written = file.write_all(bytes).and_then(|()| file.sync_all());
                drop(file);
                return match written {
                    Ok(()) => Ok(temp),
                    Err(e) => {
                        let _ = std::fs::remove_file(&temp);
                        Err(format!(
                            "a copy could not be written in {}: {e}",
                            inner.display()
                        ))
                    }
                };
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => {
                return Err(format!(
                    "a copy could not be written in {}: {e}",
                    inner.display()
                ));
            }
        }
    }
    Err(format!(
        "no free name for a copy in {}: {}",
        inner.display(),
        last.map(|e| e.to_string()).unwrap_or_default()
    ))
}

/// A new file, refused if anything is at `path`; on unix readable and
/// executable by its owner alone.
fn create_new(path: &Path) -> io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o500);
    }
    options.open(path)
}

/// Makes `dir` if it is missing; on unix, for its owner alone.
fn private_dir(dir: &Path) -> io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(dir)
}

/// `Ok` when only this process's effective user can change what `dir`
/// holds: it owns it, and neither its group nor others may write it; or
/// why not.
#[cfg(unix)]
fn owned_alone(dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt as _;
    let meta = std::fs::metadata(dir).map_err(|e| format!("cannot be read ({e})"))?;
    let euid = super::raw::effective_uid();
    if meta.uid() != euid {
        return Err(format!(
            "is owned by user {}, not this process's {euid}",
            meta.uid()
        ));
    }
    if meta.mode() & 0o022 != 0 {
        return Err(format!(
            "is writable by its group or others (mode {:o})",
            meta.mode() & 0o7777
        ));
    }
    Ok(())
}

/// Windows judges no ownership here: the host keeps the directory its own.
#[cfg(not(unix))]
fn owned_alone(_dir: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_digest_name_is_64_lowercase_hex_digits() {
        assert!(is_digest(&"a0".repeat(32)));
        assert!(!is_digest(&"A0".repeat(32)));
        assert!(!is_digest(&"a0".repeat(31)));
        assert!(!is_digest("library"));
    }
}
