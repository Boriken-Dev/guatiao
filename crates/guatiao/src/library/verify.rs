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
    /// On unix the directory, and each `<hex>` directory in it, must be
    /// owned by the process's effective user and writable by no one else
    /// ([`Weakening::SharedCopyDir`] admits one that is not); on Windows the
    /// host keeps the directory its own. Offered everywhere a library loads.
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
    /// A library a file imports that the registry maps first on Windows:
    /// one the loader's narrow search leaves missing, found in a source
    /// file's `import_dirs` or, under
    /// [`ImportSearch::Path`](super::ImportSearch::Path), the wider search,
    /// with what it forwards to beside it. Held in place, never copied, and
    /// mapped from there; every one is checked before the first is mapped.
    /// What the loader finds for itself (beside the file, the system
    /// directory, a library already loaded) is not shown to the check.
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
    /// owns or can write (unix). Allowed, the copy is placed there anyway,
    /// so that account can replace it before it is mapped (by its path) or
    /// rewrite it after (through its descriptor, whose pages are read from
    /// the file later): code it chose would run as the host.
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

/// A registry's verified loading: where the checked bytes are mapped
/// from, the host's check, and the weakenings it allows.
///
/// One setting per registry, for every file it opens from then on
/// ([`Registry::set_verify`](super::Registry::set_verify)). The check runs
/// on the thread that loads, before anything of the file is mapped, and
/// must not call the registry that is loading.
#[derive(Clone)]
pub struct Verify {
    placement: Placement,
    check: Arc<CheckFn>,
    allowed: u32,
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
        }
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

    /// Runs the host's check.
    pub(crate) fn check(&self, checked: &Checked<'_>) -> Result<(), String> {
        (self.check)(checked)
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
