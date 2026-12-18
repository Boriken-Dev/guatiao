// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Unix, ELF: the files the loader takes for a library's `DT_NEEDED`
//! entries from a directory its run path names relative to `$ORIGIN`,
//! read, shown to the check as imports and mapped before the library.
//!
//! A checked library is mapped from a descriptor or a copy, so the loader
//! never sees the directory it came from and `$ORIGIN` names another
//! place; what the author put beside it is not found by the loader's
//! search. It is found here, from the directory of the file named, and
//! mapped first so the library's own load binds to it: the loader answers
//! a name from a library already loaded under it (its `DT_SONAME`) before
//! it searches anywhere. A needed name no loaded library answers for and
//! no file beside the library holds is left to the loader, which does not
//! find it there either.
//!
//! A source file's `import_dirs` are searched after those, for a needed
//! name that no library loaded and no search of the loader's own answers:
//! the file found there is read, shown to the check and mapped first as
//! well, in the process's global scope (see `open_in` for the flags).
//!
//! Only `$ORIGIN` and `${ORIGIN}` at the start of a run-path entry, and
//! needed names that are bare file names, are followed. On macOS the same
//! walk follows a Mach-O library's `@loader_path/...` and `@rpath/...`
//! names instead, and maps what it finds as [`super::macho`] says.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use object::read::elf::{Dyn as _, FileHeader, ProgramHeader as _};
use object::{Endianness, FileKind, elf};

use super::{Allowance, Imports, MapError};

/// How deep a chain of needed libraries beside the library is followed; a
/// longer one is refused rather than left to the loader.
const MAX_DEPTH: usize = 64;

/// `RTLD_NOLOAD`: answer a library already loaded, load nothing.
#[cfg(not(any(target_os = "freebsd", target_vendor = "apple")))]
const RTLD_NOLOAD: i32 = 0x0004;
#[cfg(target_os = "freebsd")]
const RTLD_NOLOAD: i32 = 0x2000;
#[cfg(target_vendor = "apple")]
const RTLD_NOLOAD: i32 = 0x0010;
use libloading::os::unix::{RTLD_GLOBAL, RTLD_LAZY, RTLD_LOCAL, RTLD_NOW};

/// What the dynamic segment of an ELF file says about its search.
#[derive(Debug, Default)]
pub(super) struct Facts {
    /// `DT_NEEDED`, in order.
    pub(super) needed: Vec<String>,
    /// `DT_RUNPATH`, or `DT_RPATH` when there is no run path.
    pub(super) run_path: Vec<String>,
    /// Whether `run_path` is `DT_RPATH`, which the loader also applies to
    /// what this file's own needed libraries need.
    pub(super) rpath: bool,
}

/// The dynamic segment of `data`, read as the loader reads it: from the
/// program headers, never the sections a stripped file lacks.
fn facts(data: &[u8]) -> Result<Facts, String> {
    if cfg!(target_vendor = "apple") {
        return super::macho::facts(data);
    }
    match FileKind::parse(data) {
        Ok(FileKind::Elf32) => facts_in::<elf::FileHeader32<Endianness>>(data),
        Ok(FileKind::Elf64) => facts_in::<elf::FileHeader64<Endianness>>(data),
        _ => Err("it is not an ELF file".to_string()),
    }
}

fn facts_in<H: FileHeader<Endian = Endianness>>(data: &[u8]) -> Result<Facts, String> {
    let bad = |e: object::Error| format!("its dynamic segment cannot be read: {e}");
    let header = H::parse(data).map_err(bad)?;
    let endian = header.endian().map_err(bad)?;
    let headers = header.program_headers(endian, data).map_err(bad)?;
    let mut segment = None;
    for h in headers {
        if let Some(found) = h.dynamic(endian, data).map_err(bad)?
            && segment.replace(found).is_some()
        {
            return Err("it has more than one dynamic segment".to_string());
        }
    }
    let Some(entries) = segment else {
        return Ok(Facts::default());
    };
    let live = || entries.iter().take_while(|d| d.tag(endian) != elf::DT_NULL);
    let value = |tag| live().find(|d| d.tag(endian) == tag).map(|d| d.val(endian));
    let (strtab, strsz) = (value(elf::DT_STRTAB), value(elf::DT_STRSZ));
    let strings = match (strtab, strsz) {
        (Some(at), Some(size)) => {
            // The table's address is a virtual one; its place in the file
            // is the load segment holding it.
            let offset = headers
                .iter()
                .filter(|h| h.p_type(endian) == elf::PT_LOAD)
                .find_map(|h| {
                    let (vaddr, filesz): (u64, u64) =
                        (h.p_vaddr(endian).into(), h.p_filesz(endian).into());
                    let into = at.checked_sub(vaddr).filter(|d| *d < filesz)?;
                    let start: u64 = h.p_offset(endian).into();
                    start.checked_add(into)
                })
                .ok_or("its string table lies in no load segment")?;
            let end = offset
                .checked_add(size)
                .ok_or("its string table is too large")?;
            Some(object::read::StringTable::new(data, offset, end))
        }
        _ => None,
    };
    let text = |d: &H::Dyn| -> Result<String, String> {
        let table = strings.ok_or("it names a string but has no string table")?;
        let raw = d
            .string(endian, table)
            .map_err(|e| format!("a dynamic string cannot be read: {e}"))?;
        Ok(String::from_utf8_lossy(raw).into_owned())
    };
    let mut facts = Facts::default();
    let mut run = None;
    let mut old = None;
    for d in live() {
        let tag = d.tag(endian);
        if tag == elf::DT_NEEDED {
            facts.needed.push(text(d)?);
        } else if tag == elf::DT_RUNPATH {
            run = Some(text(d)?);
        } else if tag == elf::DT_RPATH {
            old = Some(text(d)?);
        }
    }
    // The loader ignores `DT_RPATH` where there is a `DT_RUNPATH`.
    facts.rpath = run.is_none() && old.is_some();
    if let Some(path) = run.or(old) {
        facts.run_path = path.split(':').map(str::to_string).collect();
    }
    Ok(facts)
}

/// The directories among `entries` that are `$ORIGIN`, or below or beside
/// it (`@loader_path` for Mach-O), resolved against `dir`, the directory of
/// the file they are in.
fn origin_dirs(entries: &[String], dir: &Path) -> Vec<PathBuf> {
    if cfg!(target_vendor = "apple") {
        return super::macho::loader_dirs(entries, dir);
    }
    entries
        .iter()
        .filter_map(|entry| {
            let rest = entry
                .strip_prefix("${ORIGIN}")
                .or_else(|| entry.strip_prefix("$ORIGIN"))?;
            if rest.is_empty() {
                Some(dir.to_path_buf())
            } else {
                rest.strip_prefix('/')
                    .map(|below| dir.join(below.trim_start_matches('/')))
            }
        })
        .collect()
}

/// Whether a library answers to `name` in this process already: by its
/// `DT_SONAME`, or on macOS by the install name an `@rpath/...` name is.
fn loaded(name: &str) -> bool {
    // SAFETY: `RTLD_NOLOAD` maps nothing and runs nothing; it answers a
    // library already loaded under this name, or fails.
    unsafe { libloading::os::unix::Library::open(Some(name), RTLD_LAZY | RTLD_NOLOAD) }.is_ok()
}

/// The file in `dirs` that holds the bare needed `name`, when no library
/// loaded answers to it and the loader does not find it by itself: what
/// is left missing, as on Windows, so a copy the system has is not
/// shadowed.
fn in_dirs(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    if name.is_empty() || name.contains('/') || loaded(name) {
        return None;
    }
    let file = dirs.iter().map(|d| d.join(name)).find(|f| f.is_file())?;
    // SAFETY: a library the loader finds under this name is one the file
    // needs and would load next; it is let go again at once.
    let found = unsafe { libloading::os::unix::Library::open(Some(name), RTLD_LAZY | RTLD_LOCAL) };
    found.is_err().then_some(file)
}

/// Opens `path` with `flags`; when the loader refuses it, each needed
/// library of it that `dirs` hold and the loader does not find is opened
/// first by its full path (and what it needs in turn), then `path` again.
/// Every import opened stays in `held`.
///
/// Imports are opened `RTLD_NOW | RTLD_GLOBAL`: what they leave
/// unresolved fails here and not at a call, and their symbols serve a
/// library loaded later that binds to them without naming them, as a
/// Python extension module does libpython.
///
/// # Safety
///
/// Opening runs a library's initialisers.
unsafe fn open_in(
    path: &Path,
    flags: i32,
    dirs: &[PathBuf],
    held: &mut Vec<libloading::os::unix::Library>,
    seen: &mut Vec<PathBuf>,
    depth: usize,
) -> Result<libloading::os::unix::Library, String> {
    use libloading::os::unix::Library;
    // SAFETY: the caller's contract.
    let error = match unsafe { Library::open(Some(path), flags) } {
        Ok(library) => return Ok(library),
        Err(e) => e,
    };
    let reason = super::super::image::loader_words(&error);
    if dirs.is_empty() || depth == 0 {
        return Err(reason);
    }
    let Some(needs) = std::fs::read(path).ok().and_then(|d| facts(&d).ok()) else {
        return Err(reason);
    };
    let mut first = Vec::new();
    for name in &needs.needed {
        let Some(file) = in_dirs(name, dirs) else {
            continue;
        };
        if seen.contains(&file) {
            continue;
        }
        seen.push(file.clone());
        // SAFETY: the caller's contract.
        match unsafe { open_in(&file, RTLD_NOW | RTLD_GLOBAL, dirs, held, seen, depth - 1) } {
            Ok(library) => {
                held.push(library);
                first.push(name.as_str());
            }
            Err(why) => {
                return Err(format!(
                    "{reason}; an import it was missing, {}, did not load: {why}",
                    file.display()
                ));
            }
        }
    }
    if first.is_empty() {
        return Err(reason);
    }
    // SAFETY: the caller's contract.
    unsafe { Library::open(Some(path), flags) }.map_err(|e| {
        format!(
            "{}; after mapping {} first",
            super::super::image::loader_words(&e),
            first.join(", ")
        )
    })
}

/// Opens the source file `path` by its path; when the loader refuses it
/// because a library it needs is missing, each such library found in
/// `dirs` is opened first, by its full path, and the file again. Only
/// what the loader does not find itself is taken from `dirs`.
///
/// # Safety
///
/// Opening runs a library's initialisers.
pub(in crate::library::raw) unsafe fn open_with_dirs(
    path: &Path,
    dirs: &[PathBuf],
) -> Result<libloading::Library, String> {
    // Mach-O's `import_dirs` are not read.
    let dirs = if cfg!(target_vendor = "apple") {
        &[]
    } else {
        dirs
    };
    let mut held = Vec::new();
    let mut seen = vec![path.to_path_buf()];
    // SAFETY: the caller's contract.
    let library = unsafe {
        open_in(
            path,
            RTLD_LAZY | RTLD_LOCAL,
            dirs,
            &mut held,
            &mut seen,
            MAX_DEPTH,
        )
    }?;
    // The file's own needs hold what it was missing now.
    drop(held);
    Ok(library.into())
}

impl Imports<'_> {
    /// Maps, before the library at `path` whose checked bytes are `bytes`,
    /// each file the loader would take for its needed libraries from a
    /// directory its run path names relative to `$ORIGIN` (the directory
    /// `path` is in, whatever placement maps the library from), and for
    /// theirs in turn: every one read and shown to the check before the
    /// first is mapped, then mapped bottom-up, what a file needs before it.
    /// A library already loaded under a needed name answers for it and is
    /// not followed. The handles keep each mapped until dropped; the
    /// library holds them once it is mapped.
    ///
    /// # Safety
    ///
    /// As [`super::map_read`].
    pub(super) unsafe fn preload_needed(
        &mut self,
        path: &Path,
        bytes: &[u8],
        dirs: &[PathBuf],
    ) -> Result<Vec<libloading::Library>, MapError> {
        let apple = cfg!(target_vendor = "apple");
        // A Mach-O library is mapped from a copy, and its imports are
        // placed beside that.
        if apple && self.mirror.is_none() {
            return Ok(Vec::new());
        }
        let dirs = if apple { &[] } else { dirs };
        let Some(dir) = self.own_dir.clone() else {
            return Ok(Vec::new());
        };
        let gone = |why: String| {
            MapError::Open(format!(
                "{}: an import beside it did not load: {why}",
                path.display()
            ))
        };
        let root = facts(bytes).map_err(|why| {
            MapError::Unverifiable(format!(
                "{}: {why}, so the files the loader takes beside it cannot be told",
                path.display()
            ))
        })?;
        let mut seen = vec![path.to_path_buf()];
        let mut order: Vec<Import> = Vec::new();
        self.collect(&root, &dir, &[], dirs, &mut seen, &mut order, MAX_DEPTH)
            .map_err(|e| match e {
                Walk::Check(e) => e,
                Walk::Refused(why) => gone(why),
            })?;
        let mut mapped = Vec::new();
        for Import { file, data, global } in &order {
            // SAFETY: the caller's contract; `data` is what the check
            // accepted for `file`.
            let one = if apple {
                unsafe { self.map_mirrored(file, data) }
            } else {
                unsafe { self.map_import(file, data, *global) }
            };
            mapped.push(one.map_err(|e| match e {
                MapError::Open(why) => gone(format!("{}: {why}", file.display())),
                other => other,
            })?);
        }
        Ok(mapped)
    }

    /// The files beside `dir` that `needs` names, then the ones `dirs`
    /// hold that nothing else finds, each read once through the check, in
    /// the order each can be mapped: what a file needs first.
    #[allow(clippy::too_many_arguments)]
    fn collect(
        &mut self,
        needs: &Facts,
        dir: &Path,
        inherited: &[PathBuf],
        dirs: &[PathBuf],
        seen: &mut Vec<PathBuf>,
        order: &mut Vec<Import>,
        depth: usize,
    ) -> Result<(), Walk> {
        let own = origin_dirs(&needs.run_path, dir);
        let search: Vec<PathBuf> = own.iter().chain(inherited).cloned().collect();
        let below: Vec<PathBuf> = if needs.rpath {
            search.clone()
        } else {
            inherited.to_vec()
        };
        for name in &needs.needed {
            let found = if cfg!(target_vendor = "apple") {
                // dyld answers an `@rpath/...` name from the first image
                // loaded with that install name, before any search.
                if name.starts_with("@rpath/") && loaded(name) {
                    None
                } else {
                    super::macho::locate(name, dir, &search).map(|file| (file, false))
                }
            } else if name.is_empty() || name.contains('/') || loaded(name) {
                None
            } else {
                let beside = search.iter().map(|d| d.join(name)).find(|f| f.is_file());
                let global = beside.is_none();
                beside.or_else(|| in_dirs(name, dirs)).map(|f| (f, global))
            };
            let Some((file, global)) = found else {
                continue;
            };
            if seen.contains(&file) {
                continue;
            }
            seen.push(file.clone());
            if depth == 0 {
                return Err(Walk::Refused(format!(
                    "{}: imports beside the library are nested more than {MAX_DEPTH} deep",
                    file.display()
                )));
            }
            let data = self.read_import(&file)?;
            let needs =
                facts(&data).map_err(|why| Walk::Refused(format!("{}: {why}", file.display())))?;
            let at = file.parent().unwrap_or(dir).to_path_buf();
            self.collect(&needs, &at, &below, dirs, seen, order, depth - 1)?;
            order.push(Import { file, data, global });
        }
        Ok(())
    }

    /// The bytes of `file`, read and shown to the check as an import.
    fn read_import(&mut self, file: &Path) -> Result<Vec<u8>, Walk> {
        let refused = |e: std::io::Error| Walk::Refused(format!("{}: {e}", file.display()));
        let mut opened = super::open_regular(file, |p| std::fs::File::open(p)).map_err(refused)?;
        let mut bytes = Vec::new();
        opened.read_to_end(&mut bytes).map_err(refused)?;
        let digest = crate::library::verify::sha256(&bytes);
        let checked = crate::library::Checked {
            path: file,
            bytes: &bytes,
            sha256: &digest,
            role: crate::library::Role::Import,
        };
        self.verify.check(&checked).map_err(|reason| {
            Walk::Check(MapError::Refused {
                path: file.to_path_buf(),
                sha256: crate::library::verify::digest_text(&digest),
                reason,
            })
        })?;
        Ok(bytes)
    }

    /// Maps `bytes`, the import at `file` the check accepted, from a
    /// sealed anonymous file where `/proc` is mounted (as the library is),
    /// else from a copy in the host's directory when the placement is one.
    ///
    /// The mapping is lazy and local: the library's own load finds it by
    /// its `DT_SONAME` among the libraries already loaded, so it needs no
    /// wider scope, and a library elsewhere that wants the same name is not
    /// handed this one.
    ///
    /// # Safety
    ///
    /// As [`super::map_read`].
    unsafe fn map_import(
        &mut self,
        file: &Path,
        bytes: &[u8],
        global: bool,
    ) -> Result<libloading::Library, MapError> {
        use crate::library::verify::Placement;
        #[cfg(target_os = "linux")]
        if Path::new("/proc/self/fd").is_dir() {
            let name = file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "guatiao-import".to_string());
            let sealed = super::memfd::sealed(&name, bytes).map_err(MapError::Unverifiable)?;
            // SAFETY: forwarded; the descriptor holds exactly `bytes`.
            return unsafe { super::memfd::map(sealed, Path::new("/proc"), global) };
        }
        let Placement::Copy(dir) = self.verify.placement() else {
            return Err(MapError::Unverifiable(
                "a held file is mapped through /proc/self/fd, and /proc is not mounted".to_string(),
            ));
        };
        #[cfg(target_os = "linux")]
        if !self.verify.allows(Allowance::CopyByPath) {
            return Err(MapError::Unverifiable(
                "a copy is mapped through /proc/self/fd, which is not mounted; allow \
                 `copy-by-path` to map it by its path"
                    .to_string(),
            ));
        }
        let name = file
            .file_name()
            .unwrap_or_else(|| std::ffi::OsStr::new("library"));
        let digest = crate::library::verify::sha256(bytes);
        let copied = crate::library::verified::place(
            dir,
            &digest,
            name,
            bytes,
            self.verify.allows(Allowance::SharedCopyDir),
        )
        .map_err(MapError::Unverifiable)?;
        for allowance in copied
            .allowances
            .iter()
            .copied()
            .chain([Allowance::CopyByPath])
        {
            if !self.allowances.contains(&allowance) {
                self.allowances.push(allowance);
            }
        }
        // SAFETY: forwarded; the copy was hashed to the bytes checked just
        // now, and only the directory's owner can replace it.
        unsafe { libloading::os::unix::Library::open(Some(&copied.path), flags(global)) }
            .map(libloading::Library::from)
            .map_err(|e| MapError::Open(super::super::image::loader_words(&e)))
    }
}

/// The flags an import is opened with: lazy and local beside the library,
/// where the library's own load binds to it by name; now and global for one
/// taken from `import_dirs`, as [`open_in`] says.
pub(super) fn flags(global: bool) -> i32 {
    if global {
        RTLD_NOW | RTLD_GLOBAL
    } else {
        RTLD_LAZY | RTLD_LOCAL
    }
}

/// A file to map before the library, and the bytes the check accepted.
struct Import {
    file: PathBuf,
    data: Vec<u8>,
    /// Taken from `import_dirs`.
    global: bool,
}

/// Why a walk stopped.
enum Walk {
    /// The check refused a file, or could not be asked.
    Check(MapError),
    /// A file could not be read or followed.
    Refused(String),
}
