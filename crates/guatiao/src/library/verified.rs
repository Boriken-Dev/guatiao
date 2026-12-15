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
//! holds, [`remove_copies`] removes what the host's `keep` lets go, and
//! [`remove_unfinished`] the files a writer that died left half written. No
//! lock file is needed: Windows refuses to delete a copy any process holds
//! or maps, and that copy is reported as held; elsewhere a mapped copy is
//! mapped through its descriptor and outlives its deletion. None of them
//! follows a link or a junction: a `<hex>` that is one is passed over, and
//! so is anything in a `<hex>` that is not a plain file.

#![forbid(unsafe_code)]

use core::time::Duration;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::verify::Allowance;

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
/// not named by a digest or is a link or a junction, a file being written,
/// and anything else that is not a plain file is passed over.
///
/// # Errors
///
/// `dir` cannot be read. A `<hex>` directory or a copy that cannot be read
/// is passed over.
pub fn copies(dir: &Path) -> io::Result<Vec<KeptCopy>> {
    let mut found = Vec::new();
    for (hex, file, name, meta) in entries(dir)? {
        if name.starts_with('.') {
            continue;
        }
        found.push(KeptCopy {
            path: file,
            sha256: format!("sha256:{hex}"),
            name,
            modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        });
    }
    Ok(found)
}

/// Every plain file in each real `<hex>` directory of `dir`: the digest, its
/// path, its name and what its file system says of it, none of it read
/// through a link.
fn entries(dir: &Path) -> io::Result<Vec<(String, PathBuf, String, std::fs::Metadata)>> {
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
        // Read without following: a link or a junction here is not a
        // directory a placement made, and removing through it would remove
        // elsewhere.
        if !std::fs::symlink_metadata(entry.path()).is_ok_and(|m| is_real_dir(&m)) {
            continue;
        }
        let Ok(inner) = std::fs::read_dir(entry.path()) else {
            continue;
        };
        for file in inner.flatten() {
            let Some(name) = file.file_name().to_str().map(String::from) else {
                continue;
            };
            let Ok(meta) = std::fs::symlink_metadata(file.path()) else {
                continue;
            };
            if !is_plain_file(&meta) {
                continue;
            }
            found.push((hex.clone(), file.path(), name, meta));
        }
    }
    Ok(found)
}

/// A directory, and not a link or a junction to one.
fn is_real_dir(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_dir() && !is_reparse_point(meta)
}

/// A regular file, and not a link or any other reparse point.
fn is_plain_file(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_file() && !is_reparse_point(meta)
}

/// Whether Windows says `meta` is a reparse point (a junction, a link, a
/// mount point); `symlink_metadata` already says so for a link elsewhere.
#[cfg(windows)]
fn is_reparse_point(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt as _;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_reparse_point(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_symlink()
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
        remove_one(copy.path, &mut removal);
    }
    Ok(removal)
}

/// Removes the files writers left half written in `dir` (a writer that died
/// before renaming its copy into place) that were last changed at least
/// `older_than` ago, and each `<hex>` directory that leaves empty. A file
/// being written now is newer than any sensible `older_than`; on Windows
/// one still open is reported in [`Removal::held`].
///
/// # Errors
///
/// `dir` cannot be read; nothing was removed.
pub fn remove_unfinished(dir: &Path, older_than: Duration) -> io::Result<Removal> {
    let mut removal = Removal::default();
    let now = SystemTime::now();
    for (_, file, name, meta) in entries(dir)? {
        let unfinished = name.starts_with('.') && name.ends_with(".tmp");
        let old = meta
            .modified()
            .ok()
            .and_then(|at| now.duration_since(at).ok())
            .is_some_and(|age| age >= older_than);
        if unfinished && old {
            remove_one(file, &mut removal);
        }
    }
    Ok(removal)
}

/// Removes the file at `path`, and its `<hex>` directory when that leaves it
/// empty, noting which in `removal`.
fn remove_one(path: PathBuf, removal: &mut Removal) {
    match std::fs::remove_file(&path) {
        Ok(()) => {
            if let Some(parent) = path.parent() {
                // Refused while anything else is in it, which is the point.
                let _ = std::fs::remove_dir(parent);
            }
            removal.removed.push(path);
        }
        Err(e) => removal.held.push((path, e.to_string())),
    }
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
    /// [`Allowance::SharedCopyDir`] when the directory needed it.
    pub(crate) allowances: Vec<Allowance>,
}

/// Puts `bytes`, whose SHA-256 is `digest`, at `<dir>/<hex>/<name>` and
/// opens it: a copy there whose bytes hash to `digest` is reused, any other
/// is replaced. `allow_shared` admits a directory another account can
/// write, or one reached through a link or junction.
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
    place_with(dir, digest, name, bytes, allow_shared, &|_| {})
}

/// Why a placement failed: for good, or because a removal running at the
/// same time took the copy or its directory, which one more try mends.
enum Failed {
    Placing(String),
    Raced(String),
}

impl From<String> for Failed {
    fn from(why: String) -> Failed {
        Failed::Placing(why)
    }
}

/// [`place`], calling `after_rename` between a new copy's rename and its
/// reopening (where a removal may take it).
fn place_with(
    dir: &Path,
    digest: &[u8; 32],
    name: &OsStr,
    bytes: &[u8],
    allow_shared: bool,
    after_rename: &dyn Fn(&Path),
) -> Result<Copied, String> {
    match place_once(dir, digest, name, bytes, allow_shared, after_rename) {
        Ok(copied) => Ok(copied),
        Err(Failed::Placing(why)) => Err(why),
        Err(Failed::Raced(_)) => {
            match place_once(dir, digest, name, bytes, allow_shared, &|_| {}) {
                Ok(copied) => Ok(copied),
                Err(Failed::Placing(why) | Failed::Raced(why)) => Err(why),
            }
        }
    }
}

fn place_once(
    dir: &Path,
    digest: &[u8; 32],
    name: &OsStr,
    bytes: &[u8],
    allow_shared: bool,
    after_rename: &dyn Fn(&Path),
) -> Result<Copied, Failed> {
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    let mut allowances = Vec::new();
    let inner = dir.join(&hex);
    private_dir(dir).map_err(|e| format!("the copy directory {}: {e}", dir.display()))?;
    private_dir(&inner).map_err(|e| format!("the copy directory {}: {e}", inner.display()))?;
    // Never under any setting: a `<hex>` that is a link or a junction is
    // not a directory a placement made, and a copy written through it
    // would sit, and find its imports, where it points.
    if !std::fs::symlink_metadata(&inner).is_ok_and(|m| is_real_dir(&m)) {
        return Err(Failed::Placing(format!(
            "the copy directory {} is a link or a junction, not a directory",
            inner.display()
        )));
    }
    for (at, why) in [
        (dir, dir_alone(dir)),
        (inner.as_path(), owned_alone(&inner)),
    ] {
        if let Err(why) = why {
            if !allow_shared {
                return Err(Failed::Placing(format!(
                    "the copy directory {} {why}, so another account could replace a copy; \
                     allow `shared-copy-dir` to use it",
                    at.display()
                )));
            }
            if allowances.is_empty() {
                allowances.push(Allowance::SharedCopyDir);
            }
        }
    }
    let path = inner.join(name);
    let found = |reused: bool, file: File, allowances: Vec<Allowance>| Copied {
        file,
        path: path.clone(),
        reused,
        allowances,
    };
    if let Some(file) = matching(&path, digest, allow_shared)? {
        return Ok(found(true, file, allowances));
    }
    let temp = write_temp(&inner, name, bytes).map_err(|e| {
        if e.1 {
            Failed::Raced(e.0)
        } else {
            Failed::Placing(e.0)
        }
    })?;
    match std::fs::rename(&temp, &path) {
        Ok(()) => {
            after_rename(&path);
            match matching(&path, digest, allow_shared)? {
                Some(file) => Ok(found(false, file, allowances)),
                None => Err(Failed::Raced(format!(
                    "the copy written at {} does not read back as the bytes checked",
                    path.display()
                ))),
            }
        }
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            if e.kind() == io::ErrorKind::NotFound {
                return Err(Failed::Raced(format!(
                    "the copy directory {} went while the copy was written: {e}",
                    inner.display()
                )));
            }
            // Another writer's copy may have taken the name first, and be
            // held already; it is the same bytes if it hashes to them.
            match matching(&path, digest, allow_shared)? {
                Some(file) => Ok(found(true, file, allowances)),
                None => Err(Failed::Placing(format!(
                    "a copy at {} holds other bytes and cannot be replaced: {e}",
                    path.display()
                ))),
            }
        }
    }
}

/// The copy at `path` opened for reading when its bytes hash to `digest`;
/// `None` when there is none, it holds other bytes, it is not a plain file
/// (a link, a junction), or, unless `allow_shared`, another account owns it
/// or may write it (unix): such a copy is replaced.
fn matching(path: &Path, digest: &[u8; 32], allow_shared: bool) -> Result<Option<File>, String> {
    use sha2::Digest as _;
    match std::fs::symlink_metadata(path) {
        Ok(meta) if !is_plain_file(&meta) => return Ok(None),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(format!(
                "the copy at {} cannot be read: {e}",
                path.display()
            ));
        }
    }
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
    if found != *digest {
        return Ok(None);
    }
    if !allow_shared && !file_alone(&file) {
        return Ok(None);
    }
    Ok(Some(file))
}

/// Whether only this process's effective user may write the opened copy:
/// it owns it and neither its group nor others may write it. A copy kept
/// from an earlier allowance, or changed since, is replaced rather than reused.
#[cfg(unix)]
fn file_alone(file: &File) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    file.metadata()
        .is_ok_and(|m| m.uid() == super::raw::effective_uid() && m.mode() & 0o022 == 0)
}

/// Windows holds the copy open sharing only reads while it is mapped, so no
/// one may write it then; its directory's owner and access list are judged
/// before.
#[cfg(not(unix))]
fn file_alone(_file: &File) -> bool {
    true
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
/// no reader takes for a copy; its path. An error says why, and whether
/// the directory went meanwhile (a removal raced the write).
fn write_temp(inner: &Path, name: &OsStr, bytes: &[u8]) -> Result<PathBuf, (String, bool)> {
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
                        Err((
                            format!("a copy could not be written in {}: {e}", inner.display()),
                            false,
                        ))
                    }
                };
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => {
                return Err((
                    format!("a copy could not be written in {}: {e}", inner.display()),
                    e.kind() == io::ErrorKind::NotFound,
                ));
            }
        }
    }
    Err((
        format!(
            "no free name for a copy in {}: {}",
            inner.display(),
            last.map(|e| e.to_string()).unwrap_or_default()
        ),
        false,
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

/// Makes `dir` if it is missing, for its owner alone: mode `0700` on unix,
/// on Windows an access list of its own inheriting nothing (directories
/// above it that are missing are made as any other).
#[cfg(not(windows))]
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

#[cfg(windows)]
fn private_dir(dir: &Path) -> io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    super::raw::private_dir(dir)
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

/// `dir` judged as [`owned_alone`], and every directory above it as it
/// resolves, and the directory holding each link on the way to it as
/// named, owned by root or this process's effective user and writable by
/// no one else unless sticky (as `/tmp` is): another account that could
/// rename a directory above it, or replace a link to it, could put a tree
/// of its own in its place between this check and the copy's opening.
#[cfg(unix)]
fn dir_alone(dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt as _;
    owned_alone(dir)?;
    let euid = super::raw::effective_uid();
    let real = std::fs::canonicalize(dir).map_err(|e| format!("cannot be resolved ({e})"))?;
    let mut above: Vec<PathBuf> = real.ancestors().skip(1).map(Path::to_path_buf).collect();
    let mut named = PathBuf::new();
    for part in dir.components() {
        named.push(part);
        if std::fs::symlink_metadata(&named).is_ok_and(|m| m.file_type().is_symlink())
            && let Some(holder) = named.parent().and_then(|p| std::fs::canonicalize(p).ok())
        {
            above.push(holder);
        }
    }
    for above in &above {
        if above.as_os_str().is_empty() {
            continue;
        }
        let meta = std::fs::metadata(above)
            .map_err(|e| format!("lies under {}, which cannot be read ({e})", above.display()))?;
        if meta.uid() != 0 && meta.uid() != euid {
            return Err(format!(
                "lies under {}, owned by user {}",
                above.display(),
                meta.uid()
            ));
        }
        const STICKY: u32 = 0o1000;
        if meta.mode() & 0o022 != 0 && meta.mode() & STICKY == 0 {
            return Err(format!(
                "lies under {}, writable by its group or others (mode {:o})",
                above.display(),
                meta.mode() & 0o7777
            ));
        }
    }
    Ok(())
}

/// `Ok` when only this process's own account (or the system and the
/// administrators) owns `dir` and may add to it or remove from it; or why
/// not.
#[cfg(windows)]
fn owned_alone(dir: &Path) -> Result<(), String> {
    super::raw::owned_alone(dir)
}

/// `dir` judged as [`owned_alone`], and not a junction or a link: what it
/// points at would be where copies sit and where their imports are found.
/// Every directory above it as it resolves, and the directory holding each
/// link or junction on the way to it as named, must be held by no one else
/// either, as on unix: another account that could rename one could put a
/// tree of its own in its place between this check and the copy's opening.
#[cfg(windows)]
fn dir_alone(dir: &Path) -> Result<(), String> {
    if !std::fs::symlink_metadata(dir).is_ok_and(|m| is_real_dir(&m)) {
        return Err("is a junction or a link, not a directory".to_string());
    }
    owned_alone(dir)?;
    let real = std::fs::canonicalize(dir).map_err(|e| format!("cannot be resolved ({e})"))?;
    let mut above: Vec<PathBuf> = real.ancestors().skip(1).map(Path::to_path_buf).collect();
    let mut named = PathBuf::new();
    let mut rooted = !dir.has_root();
    for part in dir.components() {
        named.push(part);
        rooted |= matches!(part, std::path::Component::RootDir);
        if rooted
            && std::fs::symlink_metadata(&named).is_ok_and(|m| !is_real_dir(&m))
            && let Some(holder) = named.parent().and_then(|p| std::fs::canonicalize(p).ok())
        {
            above.push(holder);
        }
    }
    for above in &above {
        if above.as_os_str().is_empty() {
            continue;
        }
        super::raw::holds_alone(above)
            .map_err(|why| format!("lies under {}, which {why}", above.display()))?;
    }
    Ok(())
}

/// Nothing to judge where neither applies.
#[cfg(not(any(unix, windows)))]
fn owned_alone(_dir: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(not(any(unix, windows)))]
fn dir_alone(_dir: &Path) -> Result<(), String> {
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

    /// A removal taking a new copy, and its directory, between the rename
    /// and the reopening costs one more try, not the load.
    #[test]
    fn a_copy_removed_while_it_is_placed_is_placed_again() {
        use sha2::Digest as _;
        let dir =
            std::env::temp_dir().join(format!("guatiao-verified-raced-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bytes = b"library bytes";
        let digest: [u8; 32] = sha2::Sha256::digest(bytes).into();
        let taken = core::cell::Cell::new(false);
        let take = |copy: &Path| {
            if !taken.replace(true) {
                std::fs::remove_file(copy).unwrap();
                std::fs::remove_dir(copy.parent().unwrap()).unwrap();
            }
        };
        // The temp directory's own parents may be shared (Windows), which
        // this test is not about.
        let shared = cfg!(windows);
        let placed = place_with(&dir, &digest, OsStr::new("lib.bin"), bytes, shared, &take)
            .expect("placed on the second try");
        assert!(taken.get(), "the race ran");
        assert!(!placed.reused);
        drop(placed);
        assert_eq!(copies(&dir).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
