// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Registry operations for mapped files and the lifetime of source libraries.

#![forbid(unsafe_code)]

use alloc::sync::Arc;
use std::path::{Path, PathBuf};

use super::{Dlopen, ImportSearch, LoadError, Loaded, Loading, Registry, Skipped, UnloadError};
use crate::library::raw::{Host, Lease, MapError, Origin, ReadError, ReadFile};
use crate::library::scan::{Admitted, Reprobe};
use crate::library::verify::{Allowance, Checked, Role, Unsupported, Verified, Verify};
use crate::value::status::Status;

#[derive(Debug, Default)]
pub(super) struct FileSettings {
    import_search: ImportSearch,
    verify: Option<Verify>,
    dlopen: Dlopen,
    #[cfg(guatiao_foreign)]
    foreign: Option<crate::library::foreign::Settings>,
}

#[derive(Debug)]
pub(super) struct FileRecord {
    canonical: PathBuf,
    identity: Option<LibraryFile>,
    verified: Option<Verified>,
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// What a library file was when it was mapped: enough to tell later that
/// the file at its path is still that file, unchanged. Device and inode on
/// unix, volume serial and file index on Windows; size and last write on
/// both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Identity {
    volume: u64,
    index: u64,
    size: u64,
    modified: (i64, i64),
}

impl Identity {
    /// The identity of an open file.
    #[cfg(unix)]
    fn of(file: &std::fs::File) -> Result<Identity, std::io::Error> {
        use std::os::unix::fs::MetadataExt as _;
        let m = file.metadata()?;
        Ok(Identity {
            volume: m.dev(),
            index: m.ino(),
            size: m.size(),
            modified: (m.mtime(), m.mtime_nsec()),
        })
    }

    /// The identity of an open file.
    #[cfg(windows)]
    fn of(file: &std::fs::File) -> Result<Identity, std::io::Error> {
        let info = winapi_util::file::information(file)?;
        let written = info.last_write_time().unwrap_or(0);
        Ok(Identity {
            volume: info.volume_serial_number(),
            index: info.file_index(),
            size: info.file_size(),
            modified: (i64::try_from(written).unwrap_or(i64::MAX), 0),
        })
    }

    /// No identity where the platform names none.
    #[cfg(not(any(unix, windows)))]
    fn of(_file: &std::fs::File) -> Result<Identity, std::io::Error> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "this platform names no file identity",
        ))
    }

    /// The identity of the file at `path`.
    fn at(path: &Path) -> Result<Identity, std::io::Error> {
        Identity::of(&std::fs::File::open(path)?)
    }
}

/// A library file: its absolute path and its identity at load, known only
/// when it was the same immediately before and after the mapping. No
/// handle is held.
#[derive(Debug)]
struct LibraryFile {
    path: PathBuf,
    /// The identity, or why it is not known.
    identity: Result<Identity, String>,
    /// The digest once read.
    digest: std::sync::Mutex<Option<String>>,
}

impl LibraryFile {
    /// What a load of `path` saw, from the identities taken before and
    /// after the mapping.
    fn new(
        path: PathBuf,
        before: Result<Identity, std::io::Error>,
        after: Result<Identity, std::io::Error>,
    ) -> LibraryFile {
        let identity = match (before, after) {
            (Ok(before), Ok(after)) if before == after => Ok(before),
            (Ok(_), Ok(_)) => Err("the file changed while it was being loaded".to_string()),
            (Err(e), _) | (_, Err(e)) => Err(format!(
                "the file could not be examined when it loaded: {e}"
            )),
        };
        LibraryFile {
            path,
            identity,
            digest: std::sync::Mutex::new(None),
        }
    }

    /// `sha256:` and 64 lowercase hex digits of the file at the path, read
    /// while it is still the file that was loaded, and then kept.
    fn digest(&self) -> Result<String, std::io::Error> {
        use core::fmt::Write as _;
        use sha2::Digest as _;
        use std::io::Read as _;

        let changed = || std::io::Error::other("the file changed since it was loaded");
        // A poisoned lock guards nothing broken: the cache is set last.
        let mut cached = self
            .digest
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(done) = &*cached {
            return Ok(done.clone());
        }
        let loaded = self
            .identity
            .as_ref()
            .map_err(|why| std::io::Error::other(format!("no digest can be vouched for: {why}")))?;
        let mut file = std::fs::File::open(&self.path)?;
        if Identity::of(&file)? != *loaded {
            return Err(changed());
        }
        let mut hasher = sha2::Sha256::new();
        let mut buf = alloc::vec![0u8; 64 * 1024];
        loop {
            match file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => hasher.update(&buf[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        let mut text = String::with_capacity(7 + 64);
        text.push_str("sha256:");
        for byte in hasher.finalize() {
            // Writing to a `String` cannot fail.
            let _ = write!(text, "{byte:02x}");
        }
        // Written to while it was read: the bytes hashed are of no one
        // state of the file.
        if Identity::of(&file)? != *loaded {
            return Err(changed());
        }
        *cached = Some(text.clone());
        Ok(text)
    }
}

impl Loaded {
    /// The SHA-256 of the file this library was mapped from, as `sha256:`
    /// and 64 lowercase hex digits, or `None` for a library that came from
    /// no file: one the host registered, or one a source served.
    ///
    /// At load the registry maps the file by its absolute path and records
    /// the file's identity (device and inode on unix, volume and file index
    /// on Windows, with its size and last write) from that path just before
    /// and just after the mapping; no handle is kept. The first time a host
    /// asks, the file at that path is opened, its identity checked against
    /// the recorded one, hashed in full on the calling thread, and checked
    /// again; only then is the digest kept. So **a digest is answered only
    /// for the file that was loaded, unchanged**; a file replaced or
    /// written since is an error, never another file's digest. What it says
    /// is what was loaded, not whether it should have been: a host that
    /// pins libraries by digest checks the bytes before it loads them.
    ///
    /// # Errors
    ///
    /// "the file changed since it was loaded" when the identity differs;
    /// the reason when the identity could not be recorded at load (the file
    /// could not be examined, or changed during the load); the I/O error of
    /// a read. Only a success is kept, so a later call asks again.
    ///
    /// A library loaded under the registry's [`Verify`] answers the digest
    /// of the bytes that were checked and mapped, without opening the file
    /// again.
    pub fn digest(&self) -> Result<Option<String>, std::io::Error> {
        if let Some(verified) = self.verified() {
            return Ok(Some(verified.sha256.clone()));
        }
        self.file
            .as_ref()
            .and_then(|file| file.identity.as_ref())
            .map(LibraryFile::digest)
            .transpose()
    }

    /// What verified loading did for this library: the digest of the bytes
    /// checked and mapped, and the allowances that applied. `None` when the
    /// registry had no [`Verify`] when it loaded.
    pub fn verified(&self) -> Option<&Verified> {
        self.file.as_ref().and_then(|file| file.verified.as_ref())
    }

    /// Whether the registry closes it once nothing uses it: a mapping, or
    /// a library a source served.
    pub(crate) fn closes(&self) -> bool {
        self.origin.closes()
    }

    /// Whether a source served it.
    pub(crate) fn is_served(&self) -> bool {
        self.origin.is_served()
    }

    /// Its say in being unmapped, for `unload` to ask.
    pub(crate) fn unload_slot(
        &self,
    ) -> Option<unsafe extern "C" fn() -> crate::value::status::Status> {
        self.unload
    }

    /// The lease every handle into it holds.
    pub(crate) fn lease(&self) -> &Arc<Lease> {
        &self.lease
    }
    pub(crate) fn close(self) -> Result<(), String> {
        drop(self.lease);
        self.origin.close()
    }
}

/// A file read under a [`Verify`]'s hold and hashed: the bytes to map, and
/// what verified loading did for it so far.
#[derive(Debug)]
pub(crate) struct ReadChecked {
    /// The bytes, and what holds them.
    pub(crate) file: ReadFile,
    /// Their SHA-256.
    pub(crate) digest: [u8; 32],
    /// The digest as text, and the allowances that applied.
    pub(crate) verified: Verified,
}

impl ReadChecked {
    /// Shows the bytes to `verify`'s check as `role`.
    fn check(&self, path: &Path, verify: &Verify, role: Role) -> Result<(), LoadError> {
        let checked = Checked {
            path,
            bytes: &self.file.bytes,
            sha256: &self.digest,
            role,
        };
        verify.check(&checked).map_err(|reason| LoadError::Refused {
            path: path.to_path_buf(),
            sha256: self.verified.sha256.clone(),
            reason,
        })
    }
}

/// Reads the file at `path` in full, held as `verify` places it, and hashes
/// it.
fn read_hashed(path: &Path, verify: &Verify) -> Result<ReadChecked, LoadError> {
    let file = crate::library::raw::read_file(path, verify).map_err(|e| match e {
        ReadError::Io(e) => LoadError::Open {
            path: path.to_path_buf(),
            reason: e.to_string(),
        },
        ReadError::Unheld(reason) => LoadError::Unverifiable {
            path: path.to_path_buf(),
            reason,
        },
    })?;
    let allowances = if file.unheld() {
        vec![Allowance::Unheld]
    } else {
        Vec::new()
    };
    let digest = crate::library::verify::sha256(&file.bytes);
    let sha256 = crate::library::verify::digest_text(&digest);
    Ok(ReadChecked {
        file,
        digest,
        verified: Verified {
            sha256,
            copy: None,
            reused: false,
            allowances,
        },
    })
}

impl LoadError {
    /// The same error, naming `path` as the file.
    fn at(self, path: &Path) -> LoadError {
        let path = path.to_path_buf();
        match self {
            LoadError::Open { reason, .. } => LoadError::Open { path, reason },
            #[cfg(guatiao_foreign)]
            LoadError::Foreign { error, .. } => LoadError::Foreign { path, error },
            LoadError::Unverifiable { reason, .. } => LoadError::Unverifiable { path, reason },
            LoadError::Refused { sha256, reason, .. } => LoadError::Refused {
                path,
                sha256,
                reason,
            },
            other => other,
        }
    }
}

/// A library this registry mapped, retired and has not closed yet: kept
/// until no handle holds its lease and its slot agrees.
#[derive(Debug)]
pub(super) struct Leaving {
    key: String,
    lease: Arc<Lease>,
    origin: Origin,
    unload: Option<unsafe extern "C" fn() -> crate::value::status::Status>,
}

impl Registry {
    /// Where every file this registry opens from now on has its imports
    /// found: [`load_file`](Registry::load_file), a scan, a watched
    /// directory and [`add_source_file`](Registry::add_source_file).
    /// [`ImportSearch::Library`] unless the host says otherwise; what is
    /// already open stays as it was opened.
    pub fn set_import_search(&mut self, search: ImportSearch) {
        self.files.import_search = search;
    }

    /// Where a file this registry opens has its imports found.
    pub fn import_search(&self) -> ImportSearch {
        self.files.import_search
    }

    /// Checks every file this registry opens from now on with `verify`,
    /// or stops checking with `None` (the default):
    /// [`load_file`](Registry::load_file), a scan, a watched directory,
    /// [`add_source_file`](Registry::add_source_file) and the files a
    /// source reads through its host. What is already open stays as it was
    /// opened. A copy directory named relative to the current directory is
    /// made absolute here.
    ///
    /// Each file is read once, hashed, shown to the check as [`Checked`],
    /// and mapped from those same bytes; a refusal maps nothing
    /// ([`LoadError::Refused`]). A library whose digest is already loaded
    /// is [`Skipped::AlreadyLoaded`] before anything is checked or mapped.
    /// What it costs is paid per file at load, never per call: one read of
    /// the whole file (held in memory meanwhile), one SHA-256, the check,
    /// and then for a held file on Linux one copy into a sealed anonymous
    /// file kept for the mapping's life, or for
    /// [`Placement::Copy`](crate::library::Placement::Copy) one write of the copy
    /// (none when it is reused) and one read and SHA-256 of it. A library
    /// mapped through `/proc/self/fd` is named so in debuggers and
    /// backtraces; one whose imports sit beside it (`RUNPATH $ORIGIN`) does
    /// not find them that way on Linux, nor beside a copy anywhere.
    ///
    /// # Errors
    ///
    /// [`Unsupported`] for a placement this platform cannot offer, and
    /// nothing changes: [`Placement::Held`](crate::library::Placement::Held)
    /// outside Windows and Linux.
    pub fn set_verify(&mut self, verify: Option<Verify>) -> Result<(), Unsupported> {
        if let Some(verify) = &verify {
            verify.offered()?;
        }
        let verify = verify.map(Verify::absolute);
        let published = core::mem::replace(
            &mut *self
                .shared
                .verify
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            verify.clone(),
        );
        // Let go outside the lock: the last copy releases what the check
        // owns, which must not wait on a read.
        drop(published);
        self.files.verify = verify;
        Ok(())
    }

    /// Makes this thread the one a check bound to its thread answers on.
    pub(crate) fn verify_answers_here(&self) {
        if let Some(verify) = &self.files.verify {
            verify.answer_here();
        }
    }

    /// Whether this registry checks the files it opens.
    pub fn verifies(&self) -> bool {
        self.files.verify.is_some()
    }

    /// The setting, for a load to use while the registry changes.
    pub(crate) fn verify_setting(&self) -> Option<Verify> {
        self.files.verify.clone()
    }

    /// Reads `path` under `verify`'s hold, hashes it and runs the check as
    /// `role`: the bytes to map, and what verified loading did so far.
    pub(crate) fn read_checked(
        &self,
        path: &Path,
        verify: &Verify,
        role: Role,
    ) -> Result<ReadChecked, LoadError> {
        let read = read_hashed(path, verify)?;
        read.check(path, verify, role)?;
        Ok(read)
    }

    /// Which loader opens every file this registry opens from now on:
    /// [`load_file`](Registry::load_file), a scan and a watched directory.
    /// [`Dlopen::Auto`] unless the host says otherwise; what is already
    /// open stays as it was opened.
    pub fn set_dlopen(&mut self, dlopen: Dlopen) {
        self.files.dlopen = dlopen;
    }

    /// Which loader this registry opens files with.
    pub fn dlopen(&self) -> Dlopen {
        self.files.dlopen
    }

    /// How the foreign loader (`static-dlopen`) starts, when this registry
    /// is the first in the process to need it. A registry told nothing
    /// shares the one running, or starts it with its defaults; one told
    /// these settings refuses to load through a loader started with other
    /// ones ([`foreign::Error::AlreadyStarted`](crate::library::foreign::Error::AlreadyStarted)).
    #[cfg(guatiao_foreign)]
    pub fn set_foreign_settings(&mut self, settings: crate::library::foreign::Settings) {
        self.files.foreign = Some(settings);
    }

    /// The loader a file is opened with, `Auto` resolved.
    fn opener(&self) -> crate::library::raw::Opener<'_> {
        match self.files.dlopen.resolved() {
            #[cfg(guatiao_foreign)]
            Dlopen::Foreign => crate::library::raw::Opener::Foreign(self.files.foreign.as_ref()),
            #[cfg(not(guatiao_foreign))]
            Dlopen::Foreign => crate::library::raw::Opener::Foreign(None),
            _ => crate::library::raw::Opener::System,
        }
    }

    /// Finds a library by its path before calling its entry point.
    fn loaded_from_path(&self, path: &Path) -> Option<&Loaded> {
        let want = canonical(path);
        self.loaded.iter().find(|loaded| match &loaded.file {
            Some(file) => file.canonical == want,
            None => loaded.path == want,
        })
    }

    /// Loads one file the caller named.
    ///
    /// [`Loading::Skipped`] is an **answer**, not a failure: the file is
    /// not a library, the library declined this host, or it is one this
    /// registry already has. That is why a caller can hand this every file
    /// in a directory without pre-filtering by name, and why a repeat is
    /// cheap rather than loud — a host's search path and the directory
    /// beside its executable are routinely the same place.
    ///
    /// **Mapping a library runs its static initialisers**, which may do
    /// anything, including abort the process. Name files you are willing
    /// to run.
    ///
    /// A library's entry point may ask its [`Host`] what is loaded: it
    /// sees every library registered before it, and not itself. A
    /// provider that needs a peer offered by a library loaded later looks
    /// it up from a vtable call, not from `describe`.
    pub fn load_file(&mut self, path: &Path) -> Result<Loading<'_>, LoadError> {
        self.load_from(path, "")
    }

    /// [`load_file`](Registry::load_file) for a file `source` found.
    pub(crate) fn load_from(
        &mut self,
        path: &Path,
        source: &str,
    ) -> Result<Loading<'_>, LoadError> {
        self.load_admitted(path, source, None)
    }

    /// [`load_from`](Registry::load_from) for a file a scan or a watched
    /// directory admitted by what its path's probe declared: verified
    /// loading compares that with what the bytes it reads declare.
    pub(crate) fn load_admitted(
        &mut self,
        path: &Path,
        source: &str,
        admitted: Option<Admitted<'_>>,
    ) -> Result<Loading<'_>, LoadError> {
        self.collect();
        // By path first: the only dedup that can happen without loading.
        if let Some(already) = self.loaded_from_path(path) {
            let from = already.path.clone();
            return Ok(Loading::Skipped(Skipped::AlreadyLoaded { from }));
        }

        // The entry point runs with nothing of this registry borrowed or
        // locked: the host it reads is the leaked block, and what the
        // block answers is the last published snapshot.
        let host = self.host();
        // One absolute path for the mapping and for `Loaded::digest`: a bare
        // name is the file in the current directory on every platform, not
        // whatever the loader's own search finds.
        let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        if let Some(verify) = self.files.verify.clone() {
            return self.load_verified(path, &absolute, source, host, &verify, admitted);
        }
        let before = Identity::at(&absolute);
        let opened = crate::library::raw::open_library(
            &absolute,
            host,
            self.files.import_search,
            self.opener(),
        )
        .map_err(|e| match e {
            crate::library::raw::OpenError::Text(reason) => LoadError::Open {
                path: path.to_path_buf(),
                reason,
            },
            #[cfg(guatiao_foreign)]
            crate::library::raw::OpenError::Foreign(error) => LoadError::Foreign {
                path: path.to_path_buf(),
                error,
            },
        })?;
        let after = Identity::at(&absolute);
        let file = LibraryFile::new(absolute, before, after);
        self.absorb_record(
            path,
            source,
            opened,
            Some(FileRecord {
                canonical: canonical(path),
                identity: Some(file),
                verified: None,
            }),
        )
    }

    /// [`load_admitted`](Registry::load_admitted) under `verify`: read and
    /// hash the file at `absolute`, skip a digest already loaded, re-probe
    /// what a scan admitted, run the check, and map the bytes read.
    fn load_verified(
        &mut self,
        path: &Path,
        absolute: &Path,
        source: &str,
        host: Host,
        verify: &Verify,
        admitted: Option<Admitted<'_>>,
    ) -> Result<Loading<'_>, LoadError> {
        if self.files.dlopen.resolved() == Dlopen::Foreign {
            return Err(LoadError::Unverifiable {
                path: path.to_path_buf(),
                reason: "verified loading maps through the platform's own loader, and this \
                         registry opens files with the foreign loader"
                    .to_string(),
            });
        }
        let mut read = read_hashed(absolute, verify).map_err(|e| e.at(path))?;
        if let Some(already) = self.loaded.iter().find(|l| {
            l.verified()
                .is_some_and(|v| v.sha256 == read.verified.sha256)
        }) {
            let from = already.path.clone();
            return Ok(Loading::Skipped(Skipped::AlreadyLoaded { from }));
        }
        if let Some(admitted) = admitted {
            let allow = verify.allows(Allowance::ChangedDeclaration);
            match crate::library::scan::reprobe(&read.file.bytes, admitted, allow) {
                Reprobe::Same => {}
                Reprobe::Changed(Ok(())) => {
                    read.verified.allowances.push(Allowance::ChangedDeclaration);
                }
                Reprobe::Changed(Err(skipped)) => return Ok(Loading::Skipped(skipped)),
                Reprobe::Refused(reason) => {
                    return Err(LoadError::Unverifiable {
                        path: path.to_path_buf(),
                        reason,
                    });
                }
            }
        }
        read.check(path, verify, Role::Library)?;
        let ReadChecked {
            file,
            digest,
            mut verified,
        } = read;
        let (opened, placed) = crate::library::raw::open_read(
            absolute,
            file,
            verify,
            &digest,
            host,
            self.files.import_search,
        )
        .map_err(|e| match e {
            MapError::Open(reason) => LoadError::Open {
                path: path.to_path_buf(),
                reason,
            },
            MapError::Unverifiable(reason) => LoadError::Unverifiable {
                path: path.to_path_buf(),
                reason,
            },
            MapError::Refused {
                path,
                sha256,
                reason,
            } => LoadError::Refused {
                path,
                sha256,
                reason,
            },
        })?;
        verified.copy = placed.copy;
        verified.reused = placed.reused;
        for allowance in placed.allowances {
            if !verified.allowances.contains(&allowance) {
                verified.allowances.push(allowance);
            }
        }
        self.absorb_record(
            path,
            source,
            opened,
            Some(FileRecord {
                canonical: canonical(path),
                identity: None,
                verified: Some(verified),
            }),
        )
    }

    /// Gives up the handle of a file passed over after its entry point ran.
    ///
    /// A second handle to an image this registry already holds is closed:
    /// the loader counted the open against that image, so closing is a
    /// decrement and the image stays, and keeping it would leave `unload`
    /// unable to unmap. Any other image keeps its mapping, since whatever
    /// its entry point started may still address it.
    pub(super) fn pass_over(&self, origin: Origin) {
        // Opened and not kept: the source hears of it at once.
        if origin.is_served() {
            let _ = origin.close();
            return;
        }
        if self.loaded.iter().any(|l| l.origin.same_image(&origin)) {
            // A failed close leaves the handle given up, which is `keep`.
            let _ = origin.close();
        }
    }

    pub(super) fn defer_close(
        &mut self,
        key: &str,
        origin: Origin,
        lease: Arc<Lease>,
        unload: Option<unsafe extern "C" fn() -> Status>,
    ) {
        if origin.closes() {
            self.leaving.push(Leaving {
                key: key.to_string(),
                lease,
                origin,
                unload,
            });
        }
    }

    pub(super) fn collect_files(&mut self) -> Vec<String> {
        let mut closed = Vec::new();
        let mut kept = Vec::new();
        for leaving in core::mem::take(&mut self.leaving) {
            // The registry's own entry is the only hold left.
            if Arc::strong_count(&leaving.lease) > 1 {
                kept.push(leaving);
                continue;
            }
            // A served library with no slot of its own has its source's
            // `close` as its promise; a mapped one with none promises nothing.
            let agrees = match leaving.unload {
                Some(ask) => crate::library::raw::ask_unload(ask) == Status::GUATIAO_OK,
                None => leaving.origin.is_served(),
            };
            if !agrees {
                kept.push(leaving);
                continue;
            }
            let Leaving {
                key, lease, origin, ..
            } = leaving;
            drop(lease);
            // A failed close leaves the handle given up, as `libloading`
            // does; the library is gone from the registry either way.
            let _ = origin.close();
            closed.push(key);
        }
        self.leaving = kept;
        closed
    }

    /// How many holds `loaded`'s lease has besides this registry's own:
    /// its record, and the views of its providers it keeps. Asked once its
    /// providers are unpublished, so the snapshot holds it no more.
    pub(crate) fn holds_besides_own(&self, loaded: &Loaded) -> usize {
        let lease = &loaded.lease;
        let mine = self
            .providers
            .iter()
            .filter(|p| p.view.hold.holds(lease))
            .count();
        Arc::strong_count(lease).saturating_sub(1 + mine)
    }

    pub(crate) fn take_for_close(&mut self, key: &str) -> Result<Loaded, UnloadError> {
        self.remove_library(key).map(|(_, loaded)| loaded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_could_not_be_examined_at_load_has_no_digest_but_a_reason() {
        let unseen = || std::io::Error::other("permission denied");
        let same = Identity {
            volume: 1,
            index: 2,
            size: 3,
            modified: (4, 5),
        };
        for (before, after, why) in [
            (
                Err(unseen()),
                Ok(same),
                "the file could not be examined when it loaded: permission denied",
            ),
            (
                Ok(same),
                Ok(Identity { size: 9, ..same }),
                "the file changed while it was being loaded",
            ),
        ] {
            let file = LibraryFile::new(PathBuf::from("unused"), before, after);
            let refused = file.digest().expect_err("nothing to vouch for");
            assert_eq!(
                refused.to_string(),
                format!("no digest can be vouched for: {why}")
            );
        }
    }
}
