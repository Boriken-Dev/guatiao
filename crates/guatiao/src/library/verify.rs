// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Verified loading: the host's own check over exactly the bytes a
//! registry maps.
//!
//! Off unless a host sets a [`Verify`] on its registry
//! ([`Registry::set_verify`](super::Registry::set_verify)); a registry
//! without one reads, hashes and copies nothing. With one, every file the
//! registry opens is read once into memory, hashed with SHA-256, handed to
//! the check, and mapped from those same bytes, never reopened by its path:
//! on Windows the file is held open, readable by others and writable and
//! deletable by no one, until its library is unloaded; on Linux the bytes
//! are written into a sealed anonymous file that the loader maps. A check
//! that refuses means nothing of the file was mapped and none of its
//! initialisers ran.
//!
//! Every check here is strict, and each one a host can loosen is a
//! [`Weakening`] it allows on its [`Verify`]; one that applied to a library
//! is reported in [`Verified::weakened`].

#![forbid(unsafe_code)]

use alloc::sync::Arc;
use std::path::{Path, PathBuf};

/// Where the checked bytes are mapped from.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Placement {
    /// The file itself, held so that it cannot change between the read
    /// and the mapping: on Windows the file opened readable by others and
    /// writable and deletable by no one, mapped by the path that handle
    /// names, and kept so until the library is unloaded; on Linux a sealed
    /// anonymous file holding the bytes read, mapped through
    /// `/proc/self/fd`. Nothing is written to disk. Offered on Windows and
    /// Linux.
    Held,
    /// A copy of the checked bytes kept in the directory named, at
    /// `<dir>/<hex>/<name>` (`<hex>` the SHA-256 in 64 lowercase hex
    /// digits, `<name>` the file name loaded), mapped from there and kept
    /// after: a later load of the same bytes, from this process or another,
    /// maps it without writing it ([`Verified::reused`]), and one whose
    /// bytes differ from its name is replaced. The directory is made if it
    /// is missing; the copies in it are removed only by the host
    /// ([`remove_copies`](super::verified::remove_copies)).
    ///
    /// The original is read once and never held. The copy is opened, read
    /// back and hashed to its name, and that open file is mapped: held and
    /// mapped as [`Held`](Placement::Held) maps a file on Windows (so it
    /// cannot be removed while it is loaded), through `/proc/self/fd` on
    /// Linux, and by its path on macOS and FreeBSD, where there is no load
    /// by descriptor ([`Weakening::CopyByPath`], implied and reported).
    /// The directory, and each `<hex>` directory in it, must be one only
    /// this process's account can change ([`Weakening::SharedCopyDir`]
    /// admits one that is not): on unix owned by the effective user,
    /// writable by no one else, and under directories owned by root or
    /// that user and writable by no one else unless sticky; on Windows
    /// owned by the account (or SYSTEM or the Administrators), its access
    /// list granting no other account a change to what it holds, and no
    /// junction, and under directories held the same way (owned by one of
    /// them or the installer, none giving another account the right to
    /// delete a child or change the list). A `<hex>` that is a link or a junction is refused under
    /// every setting. On Windows `<dir>\<hex>\` is where the loader looks
    /// first for the copy's imports. Offered everywhere a library loads.
    Copy(PathBuf),
}

/// What the file being checked is to the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Role {
    /// A library: [`load_file`](super::Registry::load_file), a scan, a
    /// watched directory.
    Library,
    /// A source file: [`add_source_file`](super::Registry::add_source_file).
    Source,
    /// A library a file imports that the registry maps first. On Windows:
    /// one the loader's narrow search leaves missing, found in a source
    /// file's `import_dirs` or, under
    /// [`ImportSearch::Path`](super::ImportSearch::Path), the wider search,
    /// with what it forwards to beside it; and each file in the library's
    /// own directory the loader would take for an import of the library,
    /// of such an import, or for a library one forwards to (unless a
    /// library already loaded, an API set or a known DLL answers for the
    /// name). Held in place, never copied, and mapped from there. A
    /// delay-loaded import counts as an import here: the loader's
    /// delay-load helper searches as `LoadLibrary` does, so it takes a file
    /// beside the library only once the library adds that directory to the
    /// search, and the file it takes is then the one shown, still held.
    /// What the helper finds elsewhere at the first call (the host's
    /// directory, the current directory, `PATH`) is not shown. On Linux
    /// and FreeBSD: each file a bare `DT_NEEDED` name of the library, or of
    /// such a file, names in a directory its `DT_RUNPATH` (or `DT_RPATH`)
    /// gives as `$ORIGIN` or `${ORIGIN}`, alone or followed by a path, taken
    /// against the directory of the file named; unless a library already
    /// loaded answers to the name. Mapped from the bytes shown, under
    /// either placement, so the library binds to them by `DT_SONAME`: a
    /// file with none is not bound and the load fails. Every one is checked
    /// before the first is mapped. What the loader finds elsewhere
    /// (beside the host, a directory the process added, the system
    /// directory, `LD_LIBRARY_PATH`, an absolute run-path entry, a library
    /// already loaded) is not shown to the check, nor is anything on macOS.
    /// Also on Linux and FreeBSD, a bare `DT_NEEDED` name of a source file
    /// that no library loaded answers to and the loader does not find, in a
    /// directory of the source file's `import_dirs`, and what such a file
    /// needs the same way; mapped from the bytes shown too.
    Import,
    /// One of a library's own files a source reads through its host
    /// (`Host::read_file`): a script, a module it imports, wasm bytes, a
    /// manifest, a kind description. The bytes shown are the bytes the
    /// source interprets; nothing is mapped.
    File,
}

/// A strict check a host may loosen on its [`Verify`].
///
/// Its `Display` is the name a refusal and a report use:
/// `shared-copy-dir`, `unheld`, `copy-by-path`, `changed-declaration`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Weakening {
    /// A copy directory (or a `<hex>` directory in it) that another account
    /// owns or can change, one under a directory another account can
    /// change (unix), or one that is a junction (Windows). Allowed, the
    /// copy is placed there anyway, so that account can replace it before
    /// it is mapped (by its path), rewrite it after (through its
    /// descriptor, whose pages are read from the file later) or, on
    /// Windows, put the imports the loader finds beside it: code it chose
    /// would run as the host. A reused copy that account may write is
    /// reused too.
    SharedCopyDir,
    /// A file that cannot be held: on Windows, one another handle has open
    /// for writing, or a writable mapping of. Allowed, the file is read and
    /// checked and then mapped by its path with no hold, so a writer can
    /// change it between the check and the mapping, or a module loaded
    /// earlier under that path answers for it, and the check no longer
    /// describes what runs.
    Unheld,
    /// A copy mapped by its path rather than through its descriptor: on
    /// Linux where `/proc` is not mounted, when allowed; on macOS and
    /// FreeBSD always, implied by choosing a copy, and reported. Whoever
    /// can write the copy directory can replace the copy between its check
    /// and the mapping; with a directory only the host can write, only the
    /// host's own account.
    CopyByPath,
    /// A scanned file whose declaration in the bytes read differs from what
    /// its probe of the path showed: it changed in between. Allowed, the
    /// scan's rules or filter run again on the declaration in the bytes (a
    /// filter is called twice for that file) and it loads if they pass.
    ChangedDeclaration,
}

impl Weakening {
    /// The bit of a C `allow` mask that names it.
    pub(crate) const fn bit(self) -> u32 {
        match self {
            Weakening::SharedCopyDir => 1,
            Weakening::Unheld => 2,
            Weakening::CopyByPath => 4,
            Weakening::ChangedDeclaration => 8,
        }
    }

    /// Every weakening, in bit order.
    pub(crate) const ALL: [Weakening; 4] = [
        Weakening::SharedCopyDir,
        Weakening::Unheld,
        Weakening::CopyByPath,
        Weakening::ChangedDeclaration,
    ];
}

impl core::fmt::Display for Weakening {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Weakening::SharedCopyDir => "shared-copy-dir",
            Weakening::Unheld => "unheld",
            Weakening::CopyByPath => "copy-by-path",
            Weakening::ChangedDeclaration => "changed-declaration",
        })
    }
}

/// What a check is shown: the file's bytes, exactly the ones that will be
/// mapped, and their SHA-256.
#[derive(Debug, Clone, Copy)]
pub struct Checked<'a> {
    /// The file, as the host named it.
    pub path: &'a Path,
    /// Every byte of it, read once.
    pub bytes: &'a [u8],
    /// The SHA-256 of `bytes`.
    pub sha256: &'a [u8; 32],
    /// What the file is to the registry.
    pub role: Role,
}

/// The host's check: `Ok` maps the file, `Err` refuses it in the host's
/// own words.
type CheckFn = dyn Fn(&Checked<'_>) -> Result<(), String> + Send + Sync;

/// Why a check bound to its thread was not called: the file was read on
/// another thread.
pub(crate) const OFF_ITS_THREAD: &str = "the host's check answers on its own thread only, and \
     this file was read on another one (a source reading on a thread of its own, such as a \
     script engine's), so it was not shown to the check";

/// A registry's verified loading: where the checked bytes are mapped
/// from, the host's check, and the weakenings it allows.
///
/// One setting per registry, for every file it opens from then on
/// ([`Registry::set_verify`](super::Registry::set_verify)). The check runs
/// before anything of a file is mapped or interpreted, on whichever thread
/// reads the file: the thread that loads, for a library, a scan or a
/// source file; for a source's own files ([`Role::File`]), the thread the
/// source reads on, which may be a thread of its own (a script engine's)
/// or the thread calling a provider (a module imported at call time). Two
/// may run at once. The check must not call the registry it checks for.
/// Each read holds the setting while it runs, so the last copy, and with
/// it whatever the check owns, may be let go after `set_verify` or the
/// registry's drop has returned, on that reading thread.
/// [`Verify::on_this_thread`] keeps every call, and that last copy, on one
/// thread.
#[derive(Clone)]
pub struct Verify {
    placement: Placement,
    check: Arc<CheckFn>,
    allowed: u32,
    /// The one thread the check may be called on, when it is bound to one.
    home: Option<Arc<Home>>,
}

/// The thread a bound check answers on. Shared by every copy of the
/// setting, so the C surface can move it with the host's calls.
#[derive(Debug)]
struct Home(std::sync::Mutex<std::thread::ThreadId>);

impl Home {
    fn here() -> Home {
        Home(std::sync::Mutex::new(std::thread::current().id()))
    }

    fn is_here(&self) -> bool {
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            == std::thread::current().id()
    }

    fn move_here(&self) {
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = std::thread::current().id();
    }
}

impl core::fmt::Debug for Verify {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let allowed: Vec<Weakening> = Weakening::ALL
            .into_iter()
            .filter(|w| self.allows(*w))
            .collect();
        f.debug_struct("Verify")
            .field("placement", &self.placement)
            .field("allowed", &allowed)
            .field("on_one_thread", &self.home.is_some())
            .finish_non_exhaustive()
    }
}

impl Verify {
    /// Verified loading placed as `placement`, refusing what `check`
    /// refuses, with every check strict.
    pub fn new(
        placement: Placement,
        check: impl Fn(&Checked<'_>) -> Result<(), String> + Send + Sync + 'static,
    ) -> Verify {
        Verify {
            placement,
            check: Arc::new(check),
            allowed: 0,
            home: None,
        }
    }

    /// The same, with the check called on this thread only: a file read on
    /// any other thread is refused without the check being called, before
    /// that thread takes a copy of the setting, so the setting is let go on
    /// the thread that replaces it or drops the registry. For a check that
    /// cannot be called from another thread (a callback into an interpreter
    /// bound to its own thread); a source that reads a library's files on a
    /// thread of its own cannot load that library then.
    pub fn on_this_thread(mut self) -> Verify {
        self.home = Some(Arc::new(Home::here()));
        self
    }

    /// Whether the check is called on one thread only
    /// ([`on_this_thread`](Verify::on_this_thread)).
    pub fn is_on_one_thread(&self) -> bool {
        self.home.is_some()
    }

    /// The same, allowing `weakening` as well.
    pub fn allow(mut self, weakening: Weakening) -> Verify {
        self.allowed |= weakening.bit();
        self
    }

    /// Whether `weakening` is allowed.
    pub fn allows(&self, weakening: Weakening) -> bool {
        self.allowed & weakening.bit() != 0
    }

    /// Where the checked bytes are mapped from.
    pub fn placement(&self) -> &Placement {
        &self.placement
    }

    /// Runs the host's check, or refuses on any thread but its own when it
    /// is bound to one.
    pub(crate) fn check(&self, checked: &Checked<'_>) -> Result<(), String> {
        if !self.answers_here() {
            return Err(OFF_ITS_THREAD.to_string());
        }
        (self.check)(checked)
    }

    /// Whether the check may be called on this thread.
    pub(crate) fn answers_here(&self) -> bool {
        self.home.as_ref().is_none_or(|home| home.is_here())
    }

    /// Makes this thread the one a bound check answers on: the host calls
    /// its registry from here now (a host whose own thread moves, as a Dart
    /// isolate does between turns of its event loop).
    pub(crate) fn answer_here(&self) {
        if let Some(home) = &self.home {
            home.move_here();
        }
    }

    /// The same setting with a copy directory named relative to the current
    /// directory made absolute, so a later change of directory does not move
    /// it.
    pub(crate) fn absolute(mut self) -> Verify {
        if let Placement::Copy(dir) = &mut self.placement
            && let Ok(absolute) = std::path::absolute(&*dir)
        {
            *dir = absolute;
        }
        self
    }

    /// Whether this platform can place as `self` says, or why not.
    pub(crate) fn offered(&self) -> Result<(), Unsupported> {
        match &self.placement {
            Placement::Held if cfg!(any(windows, target_os = "linux")) => Ok(()),
            Placement::Held => Err(Unsupported {
                reason: "a held file is offered on Windows and Linux only: this platform has \
                         no sealed anonymous file and no load by descriptor; use a copy"
                    .to_string(),
            }),
            Placement::Copy(_) => Ok(()),
        }
    }
}

/// What verified loading did for one library.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Verified {
    /// `sha256:` and 64 lowercase hex digits of the bytes checked and
    /// mapped.
    pub sha256: String,
    /// The copy mapped, or `None` for a held file.
    pub copy: Option<PathBuf>,
    /// Whether that copy was already there, written by an earlier load.
    pub reused: bool,
    /// The weakenings the host allowed that applied to this library, in
    /// the order they applied; empty when it loaded under every strict
    /// check.
    pub weakened: Vec<Weakening>,
}

/// A [`Verify`] this platform cannot place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsupported {
    /// Why, and what to use instead.
    pub reason: String,
}

impl core::fmt::Display for Unsupported {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.reason)
    }
}

impl core::error::Error for Unsupported {}

/// The SHA-256 of `bytes`.
pub(crate) fn sha256(bytes: &[u8]) -> [u8; 32] {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes).into()
}

/// `sha256:` and 64 lowercase hex digits of `digest`, as
/// [`Loaded::digest`](super::Loaded::digest) writes one.
pub(crate) fn digest_text(digest: &[u8; 32]) -> String {
    use core::fmt::Write as _;
    let mut text = String::with_capacity(7 + 64);
    text.push_str("sha256:");
    for byte in digest {
        // Writing to a `String` cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_weakening_has_its_own_bit_and_name() {
        let mut bits = 0;
        for w in Weakening::ALL {
            assert_eq!(bits & w.bit(), 0, "{w} shares a bit");
            bits |= w.bit();
        }
        assert_eq!(bits, 0b1111);
        let names: Vec<String> = Weakening::ALL.iter().map(ToString::to_string).collect();
        assert_eq!(
            names,
            [
                "shared-copy-dir",
                "unheld",
                "copy-by-path",
                "changed-declaration"
            ]
        );
    }

    #[test]
    fn a_verify_is_strict_until_a_weakening_is_allowed() {
        let v = Verify::new(Placement::Held, |_| Ok(()));
        assert!(Weakening::ALL.iter().all(|w| !v.allows(*w)));
        let v = v
            .allow(Weakening::Unheld)
            .allow(Weakening::Unheld)
            .allow(Weakening::ChangedDeclaration);
        assert!(v.allows(Weakening::Unheld));
        assert!(v.allows(Weakening::ChangedDeclaration));
        assert!(!v.allows(Weakening::SharedCopyDir));
        assert!(format!("{v:?}").contains("Unheld"));
    }

    #[test]
    fn a_check_bound_to_its_thread_answers_nowhere_else() {
        let v = Verify::new(Placement::Held, |_| Ok(())).on_this_thread();
        assert!(v.is_on_one_thread());
        let checked = Checked {
            path: Path::new("f"),
            bytes: b"",
            sha256: &[0; 32],
            role: Role::File,
        };
        assert_eq!(v.check(&checked), Ok(()));
        let other = v.clone();
        let refused = std::thread::spawn(move || other.check(&checked))
            .join()
            .unwrap();
        assert_eq!(refused, Err(OFF_ITS_THREAD.to_string()));
        let moved = v.clone();
        std::thread::spawn(move || {
            moved.answer_here();
            assert_eq!(moved.check(&checked), Ok(()), "its thread moved here");
        })
        .join()
        .unwrap();
        assert!(!v.answers_here(), "and no longer answers where it was");
        let free = Verify::new(Placement::Held, |_| Ok(()));
        assert!(
            std::thread::spawn(move || free.answers_here())
                .join()
                .unwrap()
        );
    }

    #[test]
    fn a_copy_is_offered_everywhere() {
        let v = Verify::new(Placement::Copy(PathBuf::from("copies")), |_| Ok(()));
        assert!(v.offered().is_ok());
    }

    #[test]
    fn the_digest_is_written_as_the_loaded_digest_is() {
        // The SHA-256 of the empty string.
        assert_eq!(
            digest_text(&sha256(b"")),
            "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
