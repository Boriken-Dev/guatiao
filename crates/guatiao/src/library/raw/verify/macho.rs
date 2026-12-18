// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! macOS, Mach-O: the files dyld takes for a library's `@loader_path/...`
//! and `@rpath/...` imports, found beside the library, read, shown to the
//! check as imports and mapped before the library, as [`super::needed`]
//! does for ELF.
//!
//! A checked library is mapped from a copy in the host's directory, so
//! `@loader_path` names that directory and not the one the file came from.
//! dyld answers an import from an image already loaded under the path it
//! expands the name to, so each import is written at the place beside the
//! copy that the same name expands to there (the same path below the
//! directory of the original, below the directory of the copy), mapped
//! from that path and removed again, before the library is opened. Matching
//! a loaded image by its install name (`LC_ID_DYLIB`) would serve an
//! `@rpath/...` import only, and only when the import's own id is the name
//! asked for; a name written `@loader_path/...` is matched by path alone.
//!
//! Only an install name starting with `@loader_path/`, or with `@rpath/`
//! when an `LC_RPATH` entry beginning `@loader_path` leads to the file, is
//! followed, and only through plain path components: a `..` leaves the
//! directory the copy stands in. `@executable_path`, absolute names and
//! the system's libraries are left to dyld, as an ELF name that is not a
//! bare file name is. `import_dirs` is not read.

use std::path::{Component, Path, PathBuf};

use object::macho;
use object::read::macho::{LoadCommandData, MachHeader};
use object::{Endianness, FileKind};

use super::needed::{Facts, flags};
use super::{Allowance, Imports, MapError};

/// The install names an image loads, and its `LC_RPATH` entries.
pub(super) fn facts(data: &[u8]) -> Result<Facts, String> {
    let bad = |e: object::Error| format!("its load commands cannot be read: {e}");
    let slice = match FileKind::parse(data) {
        Ok(FileKind::MachO32 | FileKind::MachO64) => data,
        Ok(FileKind::MachOFat32) => {
            let fat = object::read::macho::MachOFatFile32::parse(data).map_err(bad)?;
            crate::library::scan::fat_slice(data, fat.arches())
                .ok_or("it is a universal file with no slice for this architecture")?
        }
        Ok(FileKind::MachOFat64) => {
            let fat = object::read::macho::MachOFatFile64::parse(data).map_err(bad)?;
            crate::library::scan::fat_slice(data, fat.arches())
                .ok_or("it is a universal file with no slice for this architecture")?
        }
        _ => return Err("it is not a Mach-O file".to_string()),
    };
    match FileKind::parse(slice) {
        Ok(FileKind::MachO32) => facts_in::<macho::MachHeader32<Endianness>>(slice),
        Ok(FileKind::MachO64) => facts_in::<macho::MachHeader64<Endianness>>(slice),
        _ => Err("it is not a Mach-O file".to_string()),
    }
}

fn facts_in<H: MachHeader<Endian = Endianness>>(data: &[u8]) -> Result<Facts, String> {
    let bad = |e: object::Error| format!("its load commands cannot be read: {e}");
    let header = H::parse(data, 0).map_err(bad)?;
    let endian = header.endian().map_err(bad)?;
    let mut commands = header.load_commands(endian, data, 0).map_err(bad)?;
    let text = |cmd: &LoadCommandData<'_, Endianness>, s| -> Result<String, String> {
        let raw = cmd
            .string(endian, s)
            .map_err(|e| format!("a load command string cannot be read: {e}"))?;
        Ok(String::from_utf8_lossy(raw).into_owned())
    };
    let mut facts = Facts {
        // dyld applies the run paths of every image on the way to the
        // one being loaded.
        rpath: true,
        ..Facts::default()
    };
    while let Some(cmd) = commands.next().map_err(bad)? {
        if let Some(dylib) = cmd.dylib().map_err(bad)? {
            facts.needed.push(text(&cmd, dylib.dylib.name)?);
        } else if cmd.cmd() == macho::LC_RPATH {
            let rpath = cmd.data::<macho::RpathCommand<Endianness>>().map_err(bad)?;
            facts.run_path.push(text(&cmd, rpath.path)?);
        }
    }
    Ok(facts)
}

/// The path below the directory its image is in that `rest` names, when
/// every component is a plain name.
fn below(dir: &Path, rest: &str) -> Option<PathBuf> {
    let rest = Path::new(rest);
    rest.components()
        .all(|c| matches!(c, Component::Normal(_)))
        .then(|| dir.join(rest))
}

/// The directories among `entries` that are `@loader_path`, or below it,
/// resolved against `dir`, the directory of the file they are in.
pub(super) fn loader_dirs(entries: &[String], dir: &Path) -> Vec<PathBuf> {
    entries
        .iter()
        .filter_map(|entry| {
            let rest = entry.strip_prefix("@loader_path")?;
            if rest.is_empty() {
                Some(dir.to_path_buf())
            } else {
                below(dir, rest.strip_prefix('/')?.trim_start_matches('/'))
            }
        })
        .collect()
}

/// The file the install name `name` leads to, from the directory `dir` of
/// the file that names it and the run-path directories `search`, when it
/// is one dyld would find there and this walk follows.
pub(super) fn locate(name: &str, dir: &Path, search: &[PathBuf]) -> Option<PathBuf> {
    if let Some(rest) = name.strip_prefix("@loader_path/") {
        below(dir, rest).filter(|f| f.is_file())
    } else if let Some(rest) = name.strip_prefix("@rpath/") {
        search
            .iter()
            .filter_map(|d| below(d, rest))
            .find(|f| f.is_file())
    } else {
        None
    }
}

impl Imports<'_> {
    /// Maps the import `file`, whose checked bytes are `bytes`, where the
    /// copy of the library finds what its name leads to: at `file`'s place
    /// below the directory of the original, taken below the directory the
    /// copy is in. The file stands there only while it is opened.
    ///
    /// # Safety
    ///
    /// As [`super::map_read`].
    pub(super) unsafe fn map_mirrored(
        &mut self,
        file: &Path,
        bytes: &[u8],
    ) -> Result<libloading::Library, MapError> {
        let (Some(root), Some(base)) = (self.mirror.as_deref(), self.own_dir.as_deref()) else {
            return Err(MapError::Unverifiable(
                "an import is mapped beside the copy of the library, and there is none".to_string(),
            ));
        };
        let at = file
            .strip_prefix(base)
            .map(|rel| root.join(rel))
            .map_err(|_| {
                MapError::Unverifiable(format!(
                    "{} is not below the directory of the library",
                    file.display()
                ))
            })?;
        let made = write_beside(root, &at, bytes).map_err(MapError::Unverifiable)?;
        // SAFETY: forwarded; the file was written from the bytes the check
        // accepted, in a directory only its owner can change.
        let opened = unsafe { libloading::os::unix::Library::open(Some(&at), flags(false)) };
        remove(&made, Some(&at));
        let library = opened
            .map(libloading::Library::from)
            .map_err(|e| MapError::Open(super::super::image::loader_words(&e)))?;
        if !self.allowances.contains(&Allowance::CopyByPath) {
            self.allowances.push(Allowance::CopyByPath);
        }
        Ok(library)
    }
}

/// Writes `bytes` to a new file `at` below `root`, making the directories
/// between them owner-only; the directories made, outermost first. A file
/// already there is not replaced.
fn write_beside(root: &Path, at: &Path, bytes: &[u8]) -> Result<Vec<PathBuf>, String> {
    use std::io::Write as _;
    use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
    let failed = |what: &Path, e: std::io::Error| format!("{}: {e}", what.display());
    let mut missing: Vec<&Path> = at
        .parent()
        .into_iter()
        .flat_map(Path::ancestors)
        .take_while(|d| *d != root && !d.exists())
        .collect();
    missing.reverse();
    let mut made = Vec::new();
    for dir in missing {
        let mut builder = std::fs::DirBuilder::new();
        builder.mode(0o700);
        if let Err(e) = builder.create(dir) {
            remove(&made, None);
            return Err(failed(dir, e));
        }
        made.push(dir.to_path_buf());
    }
    let mut file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(at)
    {
        Ok(file) => file,
        Err(e) => {
            remove(&made, None);
            return Err(format!(
                "an import cannot be placed beside the copy of the library: {}",
                failed(at, e)
            ));
        }
    };
    if let Err(e) = file.write_all(bytes) {
        remove(&made, Some(at));
        return Err(format!(
            "an import cannot be placed beside the copy of the library: {}",
            failed(at, e)
        ));
    }
    Ok(made)
}

/// Removes `file` if named, then the directories `made`, innermost first.
fn remove(made: &[PathBuf], file: Option<&Path>) {
    if let Some(file) = file {
        let _ = std::fs::remove_file(file);
    }
    for dir in made.iter().rev() {
        let _ = std::fs::remove_dir(dir);
    }
}
