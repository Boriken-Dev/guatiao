// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A file read once, held, and mapped from exactly the bytes read.
//!
//! Windows: the file is opened readable by others and writable, deletable
//! and renamable by no one, read through that handle, and mapped by the
//! path the same handle names; the handle is kept until the library is
//! closed, so neither the file nor a directory above it can be renamed or
//! replaced meanwhile. Linux: the bytes are written into an anonymous file
//! sealed against every write, which the loader maps through
//! `/proc/self/fd`; the file on disk is never opened again.
//!
//! A copy (`Placement::Copy`) is written from the bytes read into the
//! host's directory, opened, read back and hashed to its name, and that
//! open file is what is mapped: held and mapped by the path its handle
//! names on Windows, through `/proc/self/fd` on Linux, by its path where
//! there is no `/proc`. The original is read once and never held: nothing
//! of it is mapped.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use crate::library::verify::{Allowance, Placement, Verify};

#[cfg(unix)]
pub(super) mod macho;
#[cfg(unix)]
pub(super) mod needed;

/// A file this registry read, and what keeps it from changing until it is
/// mapped.
#[derive(Debug)]
pub(crate) struct ReadFile {
    /// Every byte, read through `hold` where there is one.
    pub(crate) bytes: Vec<u8>,
    /// The hold, or `None` when the file is copied or was read unheld.
    hold: Option<Hold>,
    /// Whether a hold was wanted and could not be had.
    unheld: bool,
}

impl ReadFile {
    /// Whether it was read with no hold although one was wanted.
    pub(crate) fn unheld(&self) -> bool {
        self.unheld
    }
}

/// Where checked bytes were mapped from, beyond the file itself.
#[derive(Debug, Default)]
pub(crate) struct Placed {
    /// The copy mapped, for `Placement::Copy`.
    pub(crate) copy: Option<PathBuf>,
    /// Whether that copy was there already.
    pub(crate) reused: bool,
    /// The allowances placing it needed: `shared-copy-dir`, `copy-by-path`.
    pub(crate) allowances: Vec<Allowance>,
}

/// The effective user of this process, as the copy directory's owner must
/// be.
#[cfg(unix)]
pub(crate) fn effective_uid() -> u32 {
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    // SAFETY: takes nothing and cannot fail.
    unsafe { geteuid() }
}

/// What keeps a held file, or a copy, as it was read: on Windows its
/// handle, opened sharing nothing but reading. Nothing elsewhere, where the
/// bytes are mapped through a descriptor instead.
#[derive(Debug, Default)]
pub(crate) struct Hold {
    #[cfg(windows)]
    file: Option<std::fs::File>,
    /// The imports mapped first from `import_dirs` or the wider search,
    /// each held as the file is.
    #[cfg(windows)]
    imports: Vec<std::fs::File>,
}

/// Why a file could not be read for a check.
#[derive(Debug)]
pub(crate) enum ReadError {
    /// It could not be opened or read.
    Io(std::io::Error),
    /// It cannot be held, and the host did not allow `unheld`. Only
    /// Windows refuses a hold; elsewhere the sealed copy is the hold.
    #[cfg_attr(not(windows), allow(dead_code))]
    Unheld(String),
}

/// Why checked bytes could not be mapped.
#[derive(Debug)]
pub(crate) enum MapError {
    /// The placement cannot work here: no sealed anonymous file, no
    /// `/proc`; or a check on an import failed.
    Unverifiable(String),
    /// The loader refused the bytes, in its own words.
    Open(String),
    /// The check refused a library the file imports, mapped first from
    /// `import_dirs` or the wider search; nothing was mapped.
    Refused {
        /// The import, where it was found.
        path: PathBuf,
        /// `sha256:` and the hex digest of the bytes the check was shown.
        sha256: String,
        /// The check's own words.
        reason: String,
    },
}

/// Reads the file at `path` in full, as `verify` places it: held for
/// `Placement::Held` (a file that cannot be held is read without one when
/// `unheld` is allowed), plainly for a copy, which is made from the bytes.
pub(crate) fn read(path: &Path, verify: &Verify) -> Result<ReadFile, ReadError> {
    let (mut file, hold) = match verify.placement() {
        Placement::Held => open_held(path, verify.allows(Allowance::Unheld))?,
        Placement::Copy(_) => (
            open_regular(path, |p| std::fs::File::open(p)).map_err(ReadError::Io)?,
            None,
        ),
    };
    let unheld = hold.is_none() && matches!(verify.placement(), Placement::Held);
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(ReadError::Io)?;
    let hold = hold.map(|mut hold| {
        hold.keep(file);
        hold
    });
    Ok(ReadFile {
        bytes,
        hold,
        unheld,
    })
}

/// `path` opened by `open` when it is a regular file, asked before the open
/// (opening a FIFO waits for a writer) and again of what was opened; a
/// device, a directory or a FIFO is refused rather than read to an end that
/// may never come.
pub(crate) fn open_regular(
    path: &Path,
    open: impl FnOnce(&Path) -> std::io::Result<std::fs::File>,
) -> std::io::Result<std::fs::File> {
    let not_regular = || {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{} is not a regular file", path.display()),
        )
    };
    if !std::fs::metadata(path)?.is_file() {
        return Err(not_regular());
    }
    let file = open(path)?;
    if !file.metadata()?.is_file() {
        return Err(not_regular());
    }
    Ok(file)
}

/// The file opened sharing only reads, and its hold; or, refused because
/// another handle writes it and `allow_unheld` says so, opened plainly.
#[cfg(windows)]
fn open_held(path: &Path, allow_unheld: bool) -> Result<(std::fs::File, Option<Hold>), ReadError> {
    use std::os::windows::fs::OpenOptionsExt as _;
    const FILE_SHARE_READ: u32 = 1;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    match open_regular(path, |path| {
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(path)
    }) {
        Ok(file) => Ok((file, Some(Hold::default()))),
        Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => {
            if !allow_unheld {
                return Err(ReadError::Unheld(format!(
                    "it cannot be held while it is read and mapped: another handle has it open \
                     for writing or mapped writable ({e}); allow `unheld` to load it with no hold"
                )));
            }
            open_regular(path, |p| std::fs::File::open(p))
                .map(|file| (file, None))
                .map_err(ReadError::Io)
        }
        Err(e) => Err(ReadError::Io(e)),
    }
}

/// The file opened for reading; the hold is the sealed copy made from the
/// bytes, so there is nothing to refuse here.
#[cfg(not(windows))]
fn open_held(path: &Path, _allow_unheld: bool) -> Result<(std::fs::File, Option<Hold>), ReadError> {
    open_regular(path, |p| std::fs::File::open(p))
        .map(|file| (file, Some(Hold::default())))
        .map_err(ReadError::Io)
}

impl Hold {
    /// Keeps the handle the bytes were read through.
    #[cfg(windows)]
    fn keep(&mut self, file: std::fs::File) {
        self.file = Some(file);
    }

    /// Nothing to keep: the copy holds the bytes.
    #[cfg(not(windows))]
    fn keep(&mut self, _file: std::fs::File) {}
}

/// Maps a library file read and accepted by the registry's check, calls its
/// entry point and reads what it answers; where its image lies is read from
/// the loader, or from the bytes read, never from the path again.
///
/// Safe to call for the reason [`super::open_library`] is: naming a file
/// is choosing to run it, the contract on
/// [`Registry::load_file`](crate::library::Registry::load_file).
pub(crate) fn open_read(
    path: &Path,
    mut read: ReadFile,
    verify: &Verify,
    digest: &[u8; 32],
    host: super::Host,
    search: crate::library::registry::ImportSearch,
) -> Result<(super::Opened, Placed), MapError> {
    // SAFETY: naming a file is choosing to run it, and the host's check
    // accepted these bytes.
    let (library, hold, placed) =
        unsafe { map_read(path, &mut read, verify, digest, search, &[])? };
    let bytes = &read.bytes;
    // SAFETY: forwarded; `library` was just mapped from `bytes`.
    let opened = unsafe {
        super::image::enter(library, hold, host, |entry_at| {
            super::mapped::place(path, entry_at, |_| {
                crate::library::scan::layout_bytes(bytes)
            })
        })
    };
    Ok((opened, placed))
}

/// Maps `read`, the file at `path`, whose SHA-256 is `digest`, as `verify`
/// places it: held, the path its handle names on Windows and a sealed copy
/// of its bytes on Linux, or by `path` itself when it was read unheld; or a
/// copy in the host's directory. Hands back the loader's handle, the hold
/// to keep with it, and where the bytes were placed.
///
/// # Safety
///
/// As [`super::image::open`]: mapping the bytes runs their initialisers.
pub(crate) unsafe fn map_read(
    path: &Path,
    read: &mut ReadFile,
    verify: &Verify,
    digest: &[u8; 32],
    search: crate::library::registry::ImportSearch,
    import_dirs: &[PathBuf],
) -> Result<(libloading::Library, Hold, Placed), MapError> {
    let mut imports = Imports::new(verify).beside(path);
    let (library, mut hold, mut placed) = if let Placement::Copy(dir) = verify.placement() {
        let copying = Copying {
            dir,
            digest,
            allow_shared: verify.allows(Allowance::SharedCopyDir),
            allow_by_path: verify.allows(Allowance::CopyByPath),
            proc_root: Path::new("/proc"),
        };
        // SAFETY: forwarded.
        unsafe {
            map_copy(
                path,
                &read.bytes,
                &copying,
                search,
                import_dirs,
                &mut imports,
            )?
        }
    } else if let Some(hold) = read.hold.take() {
        // SAFETY: forwarded.
        let library =
            unsafe { map_held(path, &read.bytes, &hold, search, import_dirs, &mut imports)? };
        (library, hold, Placed::default())
    } else {
        // SAFETY: forwarded.
        let library = unsafe { map_path(path, &read.bytes, search, import_dirs, &mut imports)? };
        (library, Hold::default(), Placed::default())
    };
    imports.settle(&mut hold, &mut placed);
    Ok((library, hold, placed))
}

/// Maps `path` by itself, its imports found as [`super::image::map`] finds
/// them; on Windows each import mapped first is read, checked and mapped
/// through `imports`.
///
/// # Safety
///
/// As [`map_read`].
#[cfg_attr(windows, allow(unused_variables))]
unsafe fn map_path(
    path: &Path,
    bytes: &[u8],
    search: crate::library::registry::ImportSearch,
    import_dirs: &[PathBuf],
    imports: &mut Imports<'_>,
) -> Result<libloading::Library, MapError> {
    #[cfg(windows)]
    // SAFETY: forwarded.
    return unsafe { super::image::map_with(path, search, import_dirs, imports) };
    #[cfg(not(windows))]
    {
        // What `import_dirs` hold that the loader does not find is read,
        // checked and mapped first, so the loader never opens those files
        // itself.
        // SAFETY: forwarded.
        let _needed = unsafe { imports.preload_needed(path, bytes, import_dirs)? };
        // SAFETY: forwarded.
        unsafe { super::image::map(path, search, &[]) }.map_err(MapError::Open)
    }
}

/// What verified loading does with each library a file imports that the
/// registry maps first: on Windows from `import_dirs`, the wider search or
/// beside the library; on Linux and FreeBSD each `DT_NEEDED` file in a
/// directory the run path names relative to `$ORIGIN`; on macOS each
/// `@loader_path/...` or `@rpath/...` import beside the library. Held as a held file
/// is, read, shown to the check as [`Role::Import`], and mapped in place,
/// under either placement. Each is read and checked before the first is
/// mapped.
///
/// [`Role::Import`]: crate::library::Role::Import
pub(crate) struct Imports<'a> {
    verify: &'a Verify,
    /// Each import read and not mapped yet, and its handle unless it was
    /// read unheld.
    #[cfg(windows)]
    read: Vec<(PathBuf, Option<std::fs::File>)>,
    /// The handles of the imports mapped, kept with the library's hold.
    #[cfg(windows)]
    held: Vec<std::fs::File>,
    /// Whether an import was read with no hold, `unheld` allowing it.
    #[cfg_attr(not(windows), allow(dead_code))]
    unheld: bool,
    /// The directory the library came from, whose files the narrow search
    /// takes for its imports; those are read, checked and mapped first as
    /// well, even when the library itself is mapped from a copy.
    own_dir: Option<PathBuf>,
    /// macOS: the directory the library's copy is in, below which its
    /// imports are mapped as the copy finds them.
    #[cfg(unix)]
    mirror: Option<PathBuf>,
    /// The allowances placing imports needed beyond the library's own.
    allowances: Vec<Allowance>,
}

impl<'a> Imports<'a> {
    pub(crate) fn new(verify: &'a Verify) -> Imports<'a> {
        Imports {
            verify,
            #[cfg(windows)]
            read: Vec::new(),
            #[cfg(windows)]
            held: Vec::new(),
            unheld: false,
            own_dir: None,
            #[cfg(unix)]
            mirror: None,
            allowances: Vec::new(),
        }
    }

    /// Takes the imports the loader finds beside the library at `path`.
    fn beside(mut self, path: &Path) -> Imports<'a> {
        let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        self.own_dir = absolute.parent().map(Path::to_path_buf);
        self
    }

    /// Keeps the imports' handles with the library's `hold`, and reports an
    /// import read unheld.
    fn settle(self, hold: &mut Hold, placed: &mut Placed) {
        #[cfg(windows)]
        hold.imports.extend(self.held);
        #[cfg(not(windows))]
        let _ = hold;
        if self.unheld && !placed.allowances.contains(&Allowance::Unheld) {
            placed.allowances.push(Allowance::Unheld);
        }
        for allowance in self.allowances {
            if !placed.allowances.contains(&allowance) {
                placed.allowances.push(allowance);
            }
        }
    }
}

#[cfg(windows)]
impl super::imports::Preloader for Imports<'_> {
    fn beside(&self) -> Option<&Path> {
        self.own_dir.as_deref()
    }

    fn read(&mut self, file: &Path) -> Result<Vec<u8>, super::imports::Preload> {
        use super::imports::Preload;
        let (mut opened, hold) =
            open_held(file, self.verify.allows(Allowance::Unheld)).map_err(|e| match e {
                ReadError::Io(e) => Preload::Refused(format!("{}: {e}", file.display())),
                ReadError::Unheld(why) => Preload::Verify(MapError::Unverifiable(format!(
                    "{}, which it imports: {why}",
                    file.display()
                ))),
            })?;
        let mut bytes = Vec::new();
        opened
            .read_to_end(&mut bytes)
            .map_err(|e| Preload::Refused(format!("{}: {e}", file.display())))?;
        let digest = crate::library::verify::sha256(&bytes);
        let checked = crate::library::Checked {
            path: file,
            bytes: &bytes,
            sha256: &digest,
            role: crate::library::Role::Import,
        };
        self.verify.check(&checked).map_err(|reason| {
            Preload::Verify(MapError::Refused {
                path: file.to_path_buf(),
                sha256: crate::library::verify::digest_text(&digest),
                reason,
            })
        })?;
        self.unheld |= hold.is_none();
        self.read.push((file.to_path_buf(), hold.map(|_| opened)));
        Ok(bytes)
    }

    unsafe fn map(
        &mut self,
        file: &Path,
    ) -> Result<libloading::os::windows::Library, super::imports::Preload> {
        use super::imports::{NARROW, Preload};
        use libloading::os::windows::Library;
        let at = self
            .read
            .iter()
            .position(|(f, _)| f == file)
            .ok_or_else(|| {
                Preload::Verify(MapError::Unverifiable(format!(
                    "{} was not read before it was mapped",
                    file.display()
                )))
            })?;
        let (_, handle) = self.read.swap_remove(at);
        let load = |named: &Path| {
            // SAFETY: forwarded; the file the check accepted.
            unsafe { Library::load_with_flags(named, NARROW) }
                .map(libloading::Library::from)
                .map_err(|e| {
                    MapError::Open(format!(
                        "{}: {}",
                        file.display(),
                        super::image::loader_words(&e)
                    ))
                })
        };
        let mapped = match &handle {
            // SAFETY: forwarded.
            Some(held) => unsafe { map_guarded(file, held, load) },
            // Read unheld, as allowed: by its path.
            None => load(file),
        };
        let library = mapped.map_err(|e| match e {
            MapError::Open(why) => Preload::Refused(why),
            other => Preload::Verify(other),
        })?;
        self.held.extend(handle);
        Ok(Library::from(library))
    }
}

/// How a copy is placed.
struct Copying<'a> {
    /// The host's directory.
    dir: &'a Path,
    /// The SHA-256 of the bytes, which names the copy.
    digest: &'a [u8; 32],
    /// Whether a directory another account can write is admitted.
    allow_shared: bool,
    /// Whether the copy may be mapped by its path where `/proc` is not.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    allow_by_path: bool,
    /// Where `/proc` is mounted; a parameter so a test can name one that
    /// is not there.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    proc_root: &'a Path,
}

/// Puts `bytes`, read from `path`, in a copy as `copying` says and maps
/// it: held as a held file is on Windows, through its descriptor on Linux,
/// by its path elsewhere or, when allowed, where `/proc` is not mounted.
///
/// # Safety
///
/// As [`map_read`].
unsafe fn map_copy(
    path: &Path,
    bytes: &[u8],
    copying: &Copying<'_>,
    search: crate::library::registry::ImportSearch,
    import_dirs: &[PathBuf],
    imports: &mut Imports<'_>,
) -> Result<(libloading::Library, Hold, Placed), MapError> {
    let name = path
        .file_name()
        .unwrap_or_else(|| std::ffi::OsStr::new("library"));
    let copied = crate::library::verified::place(
        copying.dir,
        copying.digest,
        name,
        bytes,
        copying.allow_shared,
    )
    .map_err(MapError::Unverifiable)?;
    let placed = Placed {
        copy: Some(copied.path.clone()),
        reused: copied.reused,
        allowances: copied.allowances,
    };
    #[cfg(windows)]
    {
        let hold = Hold {
            file: Some(copied.file),
            ..Hold::default()
        };
        // SAFETY: forwarded; the copy is held and holds exactly `bytes`.
        let library =
            unsafe { map_held(&copied.path, bytes, &hold, search, import_dirs, imports)? };
        Ok((library, hold, placed))
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::OwnedFd;
        let mut placed = placed;
        // What the library needs beside the original is mapped first, so
        // the copy binds to it.
        // SAFETY: forwarded.
        let _needed = unsafe { imports.preload_needed(path, bytes, import_dirs)? };
        let library = if copying.proc_root.join("self/fd").is_dir() {
            // SAFETY: forwarded; the descriptor was read through and hashed
            // to the bytes checked.
            unsafe { memfd::map(OwnedFd::from(copied.file), copying.proc_root, false)? }
        } else if copying.allow_by_path {
            placed.allowances.push(Allowance::CopyByPath);
            // SAFETY: forwarded; the copy was hashed to the bytes checked
            // just now, and only the directory's owner can replace it.
            unsafe { super::image::map(&copied.path, search, &[]) }.map_err(MapError::Open)?
        } else {
            return Err(MapError::Unverifiable(format!(
                "a copy is mapped through {}/self/fd, which is not mounted; allow \
                 `copy-by-path` to map it by its path",
                copying.proc_root.display()
            )));
        };
        Ok((library, Hold::default(), placed))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        // No load by descriptor: by its path, which the host allowed by
        // choosing a copy here.
        #[cfg(unix)]
        // SAFETY: forwarded.
        let _needed = {
            // A Mach-O copy finds its imports beside itself.
            imports.mirror = copied.path.parent().map(Path::to_path_buf);
            unsafe { imports.preload_needed(path, bytes, import_dirs)? }
        };
        #[cfg(not(unix))]
        let _ = imports;
        let mut placed = placed;
        placed.allowances.push(Allowance::CopyByPath);
        // SAFETY: forwarded; the copy was hashed to the bytes checked just
        // now, and only the directory's owner can replace it.
        let library =
            unsafe { super::image::map(&copied.path, search, &[]) }.map_err(MapError::Open)?;
        drop(copied.file);
        Ok((library, Hold::default(), placed))
    }
}

/// Windows: the path the held handle names, mapped with the import search,
/// unless the module the loader answers for that path was mapped from
/// another file.
///
/// The loader answers a module already loaded under the same name,
/// whatever file is at that path now: one mapped from this path before the
/// file was renamed away and another put there keeps answering for it. So
/// the module found under the name before the map, and the one the map
/// answers, must each be an image of the held file itself; a file backing
/// a loaded image cannot be opened for writing, so such a module holds the
/// bytes read.
///
/// # Safety
///
/// As [`map_read`].
#[cfg(windows)]
unsafe fn map_held(
    path: &Path,
    _bytes: &[u8],
    hold: &Hold,
    search: crate::library::registry::ImportSearch,
    import_dirs: &[PathBuf],
    imports: &mut Imports<'_>,
) -> Result<libloading::Library, MapError> {
    let file = hold.file.as_ref().ok_or_else(|| {
        MapError::Unverifiable(format!("{} was read with no handle kept", path.display()))
    })?;
    // SAFETY: forwarded; `named` is the file `hold` holds, which no one can
    // write, rename or delete while it is held.
    unsafe {
        map_guarded(path, file, |named| {
            super::image::map_with(named, search, import_dirs, imports)
        })
    }
}

/// Windows: `map` over the path the held `file` names, refused when the
/// module the loader answers for that path, before or after, is not an
/// image of `file`.
///
/// # Safety
///
/// As [`map_read`]; `map` maps the path it is given.
#[cfg(windows)]
unsafe fn map_guarded(
    path: &Path,
    file: &std::fs::File,
    map: impl FnOnce(&Path) -> Result<libloading::Library, MapError>,
) -> Result<libloading::Library, MapError> {
    let named = final_path(file).map_err(|e| {
        MapError::Unverifiable(format!("the held file's path could not be read: {e}"))
    })?;
    if let Some(module) = module::loaded(&named) {
        module::of_file(module, file).map_err(|why| MapError::Unverifiable(stale(path, &why)))?;
    }
    // No module of another file answered that name just now.
    let library = map(&named)?;
    // Another thread may have loaded something under that name since the
    // look above; what the map answered is checked the same way.
    let raw = libloading::os::windows::Library::from(library).into_raw();
    // SAFETY: the handle just given up, taken back once.
    let library = unsafe { libloading::os::windows::Library::from_raw(raw) };
    match module::of_file(raw as usize, file) {
        Ok(()) => Ok(library.into()),
        Err(why) => {
            // The count this map added to a module loaded before it, given
            // back.
            let _ = library.close();
            Err(MapError::Unverifiable(stale(path, &why)))
        }
    }
}

/// Why a held file was not mapped: a module of another file answers for
/// its path.
#[cfg(windows)]
fn stale(path: &Path, why: &str) -> String {
    format!(
        "a module already loaded in this process answers for {}, and it is not an image of the \
         file read ({why}): one loaded earlier from this path, which another file has replaced \
         since; unload it, or load this library from another path",
        path.display()
    )
}

/// Which module the loader answers for a path, and whether it is an image
/// of a given file.
#[cfg(windows)]
mod module {
    use core::ffi::c_void;
    use std::os::windows::ffi::OsStrExt as _;
    use std::os::windows::io::AsRawHandle as _;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut *mut c_void) -> i32;
        fn CreateFileMappingW(
            file: *mut c_void,
            attributes: *mut c_void,
            protect: u32,
            size_high: u32,
            size_low: u32,
            name: *const u16,
        ) -> *mut c_void;
        fn MapViewOfFile(
            section: *mut c_void,
            access: u32,
            offset_high: u32,
            offset_low: u32,
            len: usize,
        ) -> *mut c_void;
        fn UnmapViewOfFile(view: *const c_void) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        /// `STATUS_SUCCESS` (0) when both addresses lie in views of one
        /// file. Compares image views only: a data view never matches.
        fn NtAreMappedFilesTheSame(first: *const c_void, second: *const c_void) -> i32;
    }

    const GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT: u32 = 0x2;
    const PAGE_READONLY: u32 = 0x02;
    const SEC_IMAGE: u32 = 0x0100_0000;
    const FILE_MAP_READ: u32 = 0x0004;

    /// The module the loader answers for `path`, its count unchanged; none
    /// when a load of `path` would map it afresh.
    pub(super) fn loaded(path: &std::path::Path) -> Option<usize> {
        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        wide.push(0);
        let mut module = core::ptr::null_mut();
        // SAFETY: a NUL-terminated name and a writable out pointer; the
        // flag takes no count, so nothing is owed back.
        let found = unsafe {
            GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                wide.as_ptr(),
                &mut module,
            )
        };
        (found != 0 && !module.is_null()).then_some(module as usize)
    }

    /// `Ok` when `module` is an image of `file`, or why it is not shown to
    /// be.
    ///
    /// The file is mapped as an image, read-only, for the comparison and
    /// unmapped after; mapping an image runs none of its code.
    pub(super) fn of_file(module: usize, file: &std::fs::File) -> Result<(), String> {
        // SAFETY: a handle this file owns; no name, no attributes.
        let section = unsafe {
            CreateFileMappingW(
                file.as_raw_handle(),
                core::ptr::null_mut(),
                PAGE_READONLY | SEC_IMAGE,
                0,
                0,
                core::ptr::null(),
            )
        };
        if section.is_null() {
            return Err(format!(
                "the file read could not be mapped as an image to compare: {}",
                std::io::Error::last_os_error()
            ));
        }
        // SAFETY: the section just made; the whole of it, read-only.
        let view = unsafe { MapViewOfFile(section, FILE_MAP_READ, 0, 0, 0) };
        let failed = std::io::Error::last_os_error();
        // SAFETY: the section just made, closed once; a view keeps it.
        unsafe { CloseHandle(section) };
        if view.is_null() {
            return Err(format!(
                "the file read could not be mapped as an image to compare: {failed}"
            ));
        }
        // SAFETY: two addresses; one a view just made, the other read by
        // the kernel, which answers an error for one no view holds.
        let status = unsafe { NtAreMappedFilesTheSame(view, module as *const c_void) };
        // SAFETY: the view just made, unmapped once.
        unsafe { UnmapViewOfFile(view) };
        if status == 0 {
            Ok(())
        } else {
            Err(format!(
                "the module is a view of another file, status {status:#010x}"
            ))
        }
    }
}

/// `Ok` when only this process's own account (or the system and the
/// administrators) can change what the directory at `dir` holds: its owner
/// is one of them, and its access list lets no one else add a file or a
/// directory, delete one, or change the list or the owner; or why not.
#[cfg(windows)]
pub(crate) fn owned_alone(dir: &Path) -> Result<(), String> {
    acl::owned_alone(dir, false)
}

/// `Ok` when no account but this process's own, the system, the
/// administrators and the installer can replace the directory at `dir`,
/// judged for one that sits above the directory being relied on: they own
/// it, and its access list gives no one else the right to delete a child,
/// rewrite the list or take ownership. Adding an entry swaps nothing, so a
/// list that only allows that passes.
#[cfg(windows)]
pub(crate) fn holds_alone(dir: &Path) -> Result<(), String> {
    acl::owned_alone(dir, true)
}

/// Makes the directory `dir` (its parent must exist) with an access list
/// of its own that inherits nothing: full control for this process's
/// account, the system and the administrators, and no one else, as a unix
/// directory made `0700`. One already there is left as it is.
#[cfg(windows)]
pub(crate) fn private_dir(dir: &Path) -> std::io::Result<()> {
    acl::private_dir(dir)
}

#[cfg(windows)]
mod acl {
    use core::ffi::c_void;
    use std::os::windows::ffi::OsStrExt as _;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn GetNamedSecurityInfoW(
            name: *const u16,
            object: u32,
            info: u32,
            owner: *mut *mut c_void,
            group: *mut *mut c_void,
            dacl: *mut *mut c_void,
            sacl: *mut *mut c_void,
            descriptor: *mut *mut c_void,
        ) -> u32;
        fn OpenProcessToken(process: *mut c_void, access: u32, token: *mut *mut c_void) -> i32;
        fn GetTokenInformation(
            token: *mut c_void,
            class: u32,
            info: *mut c_void,
            len: u32,
            needed: *mut u32,
        ) -> i32;
        fn EqualSid(a: *mut c_void, b: *mut c_void) -> i32;
        fn IsWellKnownSid(sid: *mut c_void, kind: u32) -> i32;
        fn GetAce(acl: *mut c_void, index: u32, ace: *mut *mut c_void) -> i32;
        fn ConvertSidToStringSidW(sid: *mut c_void, text: *mut *mut u16) -> i32;
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text: *const u16,
            revision: u32,
            descriptor: *mut *mut c_void,
            size: *mut u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
        fn CreateDirectoryW(path: *const u16, attributes: *const SecurityAttributes) -> i32;
    }

    /// `SECURITY_ATTRIBUTES`.
    #[repr(C)]
    struct SecurityAttributes {
        length: u32,
        descriptor: *mut c_void,
        inherit_handle: i32,
    }

    const SDDL_REVISION_1: u32 = 1;
    const ERROR_ALREADY_EXISTS: i32 = 183;

    pub(super) fn private_dir(dir: &std::path::Path) -> std::io::Result<()> {
        let account = this_account().map_err(std::io::Error::other)?;
        // SAFETY: as in `owned_alone`: the buffer holds a `TOKEN_USER`.
        let me = unsafe { account.as_ptr().cast::<*mut c_void>().read_unaligned() };
        let user = named(me);
        // Protected (`P`): nothing inherited from above. Full control,
        // inherited by what is made inside, for the account, the system and
        // the administrators.
        let text = format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)");
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        wide.push(0);
        let mut descriptor = core::ptr::null_mut();
        // SAFETY: a NUL-terminated SDDL string and writable outs; the
        // descriptor it allocates is freed by `Local`.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                core::ptr::null_mut(),
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error());
        }
        let _descriptor = Local(descriptor);
        let attributes = SecurityAttributes {
            length: size_of::<SecurityAttributes>() as u32,
            descriptor,
            inherit_handle: 0,
        };
        let mut path: Vec<u16> = dir.as_os_str().encode_wide().collect();
        path.push(0);
        // SAFETY: a NUL-terminated path and attributes valid for the call.
        if unsafe { CreateDirectoryW(path.as_ptr(), &attributes) } != 0 {
            return Ok(());
        }
        let failed = std::io::Error::last_os_error();
        if failed.raw_os_error() == Some(ERROR_ALREADY_EXISTS) {
            return Ok(());
        }
        Err(failed)
    }

    const SE_FILE_OBJECT: u32 = 1;
    const OWNER_SECURITY_INFORMATION: u32 = 1;
    const DACL_SECURITY_INFORMATION: u32 = 4;
    const TOKEN_QUERY: u32 = 8;
    const TOKEN_USER: u32 = 1;
    const WIN_LOCAL_SYSTEM_SID: u32 = 22;
    const WIN_BUILTIN_ADMINISTRATORS_SID: u32 = 26;
    const INHERIT_ONLY_ACE: u8 = 0x08;
    /// The deny types: `ACCESS_DENIED`, its object and callback forms.
    const DENIED: [u8; 4] = [1, 6, 10, 12];
    /// The ACE types that are no grant at all: audit and alarm entries,
    /// mandatory labels, resource attributes, scoped policies, trust labels
    /// and access filters.
    const NOT_GRANTS: [u8; 13] = [2, 3, 7, 8, 13, 14, 15, 16, 17, 18, 19, 20, 21];
    /// What lets another account change what a directory holds: add a file
    /// or a directory, delete a child or the directory, rewrite the access
    /// list or the owner, or everything (`GENERIC_ALL`, `GENERIC_WRITE`,
    /// `MAXIMUM_ALLOWED`).
    const CHANGES: u32 = 0x0000_0002 // FILE_ADD_FILE
        | 0x0000_0004 // FILE_ADD_SUBDIRECTORY
        | 0x0000_0040 // FILE_DELETE_CHILD
        | 0x0001_0000 // DELETE
        | 0x0004_0000 // WRITE_DAC
        | 0x0008_0000 // WRITE_OWNER
        | 0x0200_0000 // MAXIMUM_ALLOWED
        | 0x1000_0000 // GENERIC_ALL
        | 0x4000_0000; // GENERIC_WRITE

    /// What lets another account swap a directory below this one for its own
    /// or take this one over: delete a child, rewrite the access list or the
    /// owner, or everything.
    const REPLACES: u32 = 0x0000_0040 // FILE_DELETE_CHILD
        | 0x0001_0000 // DELETE
        | 0x0004_0000 // WRITE_DAC
        | 0x0008_0000 // WRITE_OWNER
        | 0x0200_0000 // MAXIMUM_ALLOWED
        | 0x1000_0000 // GENERIC_ALL
        | 0x4000_0000; // GENERIC_WRITE

    /// Whether `sid` is the TrustedInstaller service account, which owns
    /// the system drive's root: S-1-5-80-956008885-3418522649-1831038044-
    /// 1853292631-2271478464.
    ///
    /// # Safety
    /// `sid` points at a valid SID.
    unsafe fn is_installer(sid: *mut c_void) -> bool {
        const INSTALLER: [u32; 5] = [
            956_008_885,
            3_418_522_649,
            1_831_038_044,
            1_853_292_631,
            2_271_478_464,
        ];
        // `SID`: revision, sub-authority count, a 6-byte authority, then
        // the sub-authorities (80 first).
        let at = sid.cast::<u8>();
        // SAFETY: a valid SID is its 8-byte header plus its sub-authorities.
        unsafe {
            usize::from(*at.add(1)) == 6
                && core::slice::from_raw_parts(at.add(2), 6) == [0, 0, 0, 0, 0, 5]
                && at.add(8).cast::<u32>().read_unaligned() == 80
                && (0..5).all(|i| at.add(12 + 4 * i).cast::<u32>().read_unaligned() == INSTALLER[i])
        }
    }

    /// Owns what `LocalFree` gives back.
    struct Local(*mut c_void);

    impl Drop for Local {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: memory the system allocated for this, freed once.
                unsafe { LocalFree(self.0) };
            }
        }
    }

    /// This process's own account, as its token names it.
    fn this_account() -> Result<Vec<u8>, String> {
        let mut token = core::ptr::null_mut();
        // SAFETY: the process's own pseudo-handle and a writable out.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(format!(
                "this process's account cannot be read: {}",
                std::io::Error::last_os_error()
            ));
        }
        let mut needed = 0u32;
        // SAFETY: a token just opened; a zero length asks for the size.
        unsafe { GetTokenInformation(token, TOKEN_USER, core::ptr::null_mut(), 0, &mut needed) };
        let mut buf = vec![0u8; needed as usize];
        // SAFETY: `needed` writable bytes.
        let read = unsafe {
            GetTokenInformation(
                token,
                TOKEN_USER,
                buf.as_mut_ptr().cast(),
                needed,
                &mut needed,
            )
        };
        let failed = std::io::Error::last_os_error();
        // SAFETY: the token just opened, closed once.
        unsafe { CloseHandle(token) };
        if read == 0 {
            return Err(format!("this process's account cannot be read: {failed}"));
        }
        Ok(buf)
    }

    /// The account `sid` names, as its text (`S-1-5-32-545`).
    fn named(sid: *mut c_void) -> String {
        let mut text = core::ptr::null_mut();
        // SAFETY: a SID the descriptor holds, and a writable out.
        if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
            return "an account".to_string();
        }
        let owned = Local(text.cast());
        let mut len = 0;
        // SAFETY: a NUL-terminated string the system wrote.
        while unsafe { *text.add(len) } != 0 {
            len += 1;
        }
        // SAFETY: `len` units just counted.
        let wide = unsafe { core::slice::from_raw_parts(text, len) };
        let name = String::from_utf16_lossy(wide);
        drop(owned);
        name
    }

    pub(super) fn owned_alone(dir: &std::path::Path, ancestor: bool) -> Result<(), String> {
        let account = this_account()?;
        // `TOKEN_USER` starts with the account's SID pointer.
        // SAFETY: the buffer holds a `TOKEN_USER`, aligned as the system
        // wrote it into a byte buffer; read unaligned.
        let me = unsafe { account.as_ptr().cast::<*mut c_void>().read_unaligned() };
        let trusted = |sid: *mut c_void| {
            // SAFETY: SIDs the system handed over, valid while their
            // descriptor and the token buffer live.
            let known = unsafe {
                EqualSid(sid, me) != 0
                    || IsWellKnownSid(sid, WIN_LOCAL_SYSTEM_SID) != 0
                    || IsWellKnownSid(sid, WIN_BUILTIN_ADMINISTRATORS_SID) != 0
                    || (ancestor && is_installer(sid))
            };
            // OWNER RIGHTS grants to whoever owns the directory, which is
            // judged before any entry is.
            known || named(sid) == "S-1-3-4"
        };
        let changes = if ancestor { REPLACES } else { CHANGES };
        let mut wide: Vec<u16> = dir.as_os_str().encode_wide().collect();
        wide.push(0);
        let (mut owner, mut dacl, mut descriptor) = (
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        );
        // SAFETY: a NUL-terminated name and writable outs; the descriptor
        // it allocates is freed by `Local`, and `owner` and `dacl` point
        // into it.
        let status = unsafe {
            GetNamedSecurityInfoW(
                wide.as_ptr(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &mut owner,
                core::ptr::null_mut(),
                &mut dacl,
                core::ptr::null_mut(),
                &mut descriptor,
            )
        };
        if status != 0 {
            return Err(format!(
                "cannot be read ({})",
                std::io::Error::from_raw_os_error(status as i32)
            ));
        }
        let _descriptor = Local(descriptor);
        if owner.is_null() || !trusted(owner) {
            return Err(format!(
                "is owned by {}, not this process's account",
                named(owner)
            ));
        }
        if dacl.is_null() {
            return Err("has no access list, so every account may write it".to_string());
        }
        // `ACL`: revision, padding, size (u16), then the entry count (u16).
        // SAFETY: a DACL inside the descriptor; its header is 8 bytes.
        let count = unsafe { dacl.cast::<u8>().add(4).cast::<u16>().read_unaligned() };
        for index in 0..u32::from(count) {
            let mut ace = core::ptr::null_mut();
            // SAFETY: an index below the list's own count.
            if unsafe { GetAce(dacl, index, &mut ace) } == 0 || ace.is_null() {
                return Err("has an access list that cannot be read".to_string());
            }
            // `ACE_HEADER`: type, flags, size; then the mask and, for the
            // plain allow type, the SID.
            // SAFETY: an entry `GetAce` answered, at least its header and
            // mask long.
            let (kind, flags, mask) = unsafe {
                let at = ace.cast::<u8>();
                (*at, *at.add(1), at.add(4).cast::<u32>().read_unaligned())
            };
            if flags & INHERIT_ONLY_ACE != 0 || DENIED.contains(&kind) || NOT_GRANTS.contains(&kind)
            {
                continue;
            }
            if mask & changes == 0 {
                continue;
            }
            // The plain allow entry (type 0) and its callback form (9)
            // carry the SID right after the mask; any other grant is
            // taken as one to someone else.
            if matches!(kind, 0 | 9) {
                // SAFETY: the SID starts at offset 8 of these two types.
                let sid = unsafe { ace.cast::<u8>().add(8).cast::<c_void>() };
                if trusted(sid) {
                    continue;
                }
                return Err(format!("lets {} add or remove what it holds", named(sid)));
            }
            return Err(format!(
                "has an access entry of type {kind} granting changes to another account"
            ));
        }
        Ok(())
    }
}

/// The path an open file is at now, as `GetFinalPathNameByHandleW` names
/// it: `\\?\C:\...`.
#[cfg(windows)]
fn final_path(file: &std::fs::File) -> Result<PathBuf, std::io::Error> {
    use std::os::windows::ffi::OsStringExt as _;
    use std::os::windows::io::AsRawHandle as _;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFinalPathNameByHandleW(
            file: *mut core::ffi::c_void,
            path: *mut u16,
            len: u32,
            flags: u32,
        ) -> u32;
    }
    /// `FILE_NAME_NORMALIZED | VOLUME_NAME_DOS`.
    const DOS_NAME: u32 = 0;
    let mut buf = vec![0u16; 512];
    loop {
        let len = u32::try_from(buf.len()).unwrap_or(u32::MAX);
        // SAFETY: a handle this file owns, and `len` writable units.
        let n = unsafe {
            GetFinalPathNameByHandleW(file.as_raw_handle(), buf.as_mut_ptr(), len, DOS_NAME)
        };
        let n = n as usize;
        if n == 0 {
            return Err(std::io::Error::last_os_error());
        }
        if n < buf.len() {
            buf.truncate(n);
            return Ok(PathBuf::from(std::ffi::OsString::from_wide(&buf)));
        }
        // Too small: `n` is the size needed, its terminator included.
        buf.resize(n, 0);
    }
}

/// Linux: the bytes in an anonymous file sealed against every change,
/// mapped through `/proc/self/fd`.
///
/// # Safety
///
/// As [`map_read`].
#[cfg(target_os = "linux")]
unsafe fn map_held(
    path: &Path,
    bytes: &[u8],
    _hold: &Hold,
    _search: crate::library::registry::ImportSearch,
    import_dirs: &[PathBuf],
    imports: &mut Imports<'_>,
) -> Result<libloading::Library, MapError> {
    // What the library needs beside it is read, checked and mapped first,
    // so its own load binds to those.
    // SAFETY: forwarded.
    let _needed = unsafe { imports.preload_needed(path, bytes, import_dirs)? };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "guatiao-library".to_string());
    let sealed = memfd::sealed(&name, bytes).map_err(MapError::Unverifiable)?;
    // SAFETY: forwarded; the copy holds exactly `bytes` and no one can
    // change it.
    unsafe { memfd::map(sealed, Path::new("/proc"), false) }
}

/// Elsewhere a held file is not offered; `set_verify` refuses it first.
///
/// # Safety
///
/// As [`map_read`].
#[cfg(not(any(windows, target_os = "linux")))]
unsafe fn map_held(
    _path: &Path,
    _bytes: &[u8],
    _hold: &Hold,
    _search: crate::library::registry::ImportSearch,
    _import_dirs: &[PathBuf],
    _imports: &mut Imports<'_>,
) -> Result<libloading::Library, MapError> {
    Err(MapError::Unverifiable(
        "a held file is offered on Windows and Linux only".to_string(),
    ))
}

#[cfg(target_os = "linux")]
mod memfd {
    use alloc::collections::BTreeSet;
    use core::ffi::{c_char, c_int, c_uint, c_void};
    use std::io::Write as _;
    use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};

    unsafe extern "C" {
        fn memfd_create(name: *const c_char, flags: c_uint) -> c_int;
        fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    }

    const MFD_CLOEXEC: c_uint = 0x0001;
    const MFD_ALLOW_SEALING: c_uint = 0x0002;
    /// Executable even where `vm.memfd_noexec` would seal it otherwise.
    /// Unknown to kernels before 6.3, which answer `EINVAL`.
    const MFD_EXEC: c_uint = 0x0010;
    const F_ADD_SEALS: c_int = 1033;
    const F_DUPFD_CLOEXEC: c_int = 1030;
    const F_SEAL_SEAL: c_int = 0x0001;
    const F_SEAL_SHRINK: c_int = 0x0002;
    const F_SEAL_GROW: c_int = 0x0004;
    const F_SEAL_WRITE: c_int = 0x0008;
    const EINVAL: i32 = 22;
    const RTLD_LAZY: c_int = 0x0001;
    const RTLD_LOCAL: c_int = 0;
    const RTLD_NOLOAD: c_int = 0x0004;

    /// A new anonymous file holding `bytes`, sealed against writing,
    /// growing, shrinking and further sealing; or why one cannot be made.
    pub(super) fn sealed(name: &str, bytes: &[u8]) -> Result<OwnedFd, String> {
        if !std::path::Path::new("/proc/self/fd").is_dir() {
            return Err(
                "a held file is mapped through /proc/self/fd, and /proc is not mounted".to_string(),
            );
        }
        // A name is at most 249 bytes and holds no NUL.
        let mut name: Vec<u8> = name.bytes().filter(|&b| b != 0).take(200).collect();
        name.push(0);
        let flags = MFD_CLOEXEC | MFD_ALLOW_SEALING;
        // SAFETY: a NUL-terminated name and known flags.
        let mut fd = unsafe { memfd_create(name.as_ptr().cast(), flags | MFD_EXEC) };
        if fd < 0 && std::io::Error::last_os_error().raw_os_error() == Some(EINVAL) {
            // SAFETY: as above.
            fd = unsafe { memfd_create(name.as_ptr().cast(), flags) };
        }
        if fd < 0 {
            return Err(format!(
                "no sealed anonymous file could be made: {}",
                std::io::Error::last_os_error()
            ));
        }
        // SAFETY: a descriptor just made and owned by nothing else.
        let owned = unsafe { OwnedFd::from_raw_fd(fd) };
        let mut file = std::fs::File::from(owned);
        file.write_all(bytes)
            .map_err(|e| format!("the sealed anonymous file could not be written: {e}"))?;
        let seals = F_SEAL_SHRINK | F_SEAL_GROW | F_SEAL_WRITE | F_SEAL_SEAL;
        // SAFETY: an open descriptor and a command taking one int.
        if unsafe { fcntl(file.as_raw_fd(), F_ADD_SEALS, seals) } != 0 {
            return Err(format!(
                "the anonymous file could not be sealed: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(OwnedFd::from(file))
    }

    /// `<proc_root>/self/fd/N` for a descriptor.
    fn named(proc_root: &std::path::Path, fd: c_int) -> std::path::PathBuf {
        proc_root.join(format!("self/fd/{fd}"))
    }

    /// The leading fields of `struct link_map`, public in glibc and musl.
    ///
    /// cbindgen:ignore
    #[repr(C)]
    #[allow(dead_code)]
    struct LinkMap {
        addr: usize,
        name: *const c_char,
        ld: usize,
    }

    unsafe extern "C" {
        fn dlinfo(handle: *mut c_void, request: c_int, info: *mut c_void) -> c_int;
    }

    /// `dlinfo`'s request for the object's `struct link_map`.
    const RTLD_DI_LINKMAP: c_int = 2;

    /// The descriptor numbers a loaded object is named after, as
    /// `<proc_root>/self/fd/N`.
    fn taken(proc_root: &std::path::Path) -> BTreeSet<c_int> {
        use std::os::unix::ffi::OsStrExt as _;
        let mut prefix = proc_root.join("self/fd").as_os_str().as_bytes().to_vec();
        prefix.push(b'/');
        super::super::mapped::loaded_names()
            .iter()
            .filter_map(|name| name.strip_prefix(prefix.as_slice()))
            .filter_map(|rest| core::str::from_utf8(rest).ok()?.parse().ok())
            .collect()
    }

    /// Maps a file through `<proc_root>/self/fd/N`, at a number no library
    /// loaded already answers to, and closes the descriptor: a sealed
    /// anonymous file, or a copy read through and hashed.
    ///
    /// glibc answers a `dlopen` with a library already loaded under the
    /// same name, so a number a closed descriptor had would map that older
    /// library instead. glibc also answers a library already loaded from
    /// the same file under any name (for a copy, the same bytes), and adds
    /// that name to it, where `dl_iterate_phdr` does not show it. So the
    /// descriptor starts at a number no loaded object is listed under, and
    /// each number is asked with `RTLD_NOLOAD` first: an image of this same
    /// file is the answer, anything else passes the number over. The
    /// object the map answers is checked the same way, which covers a
    /// library loaded under the chosen name by another thread meanwhile.
    ///
    /// # Safety
    ///
    /// As [`super::map_read`].
    pub(super) unsafe fn map(
        opened: OwnedFd,
        proc_root: &std::path::Path,
        global: bool,
    ) -> Result<libloading::Library, super::MapError> {
        use libloading::os::unix::Library;
        let taken = taken(proc_root);
        // Names glibc keeps beside a library's first one are not listed;
        // this many more numbers are asked before giving up.
        let limit = taken.len() + 1024;
        // Kept open until the end, so a number passed over is not handed
        // out again meanwhile.
        let mut passed: Vec<OwnedFd> = Vec::new();
        let mut fd = opened;
        loop {
            if !taken.contains(&fd.as_raw_fd()) {
                let path = named(proc_root, fd.as_raw_fd());
                // SAFETY: `RTLD_NOLOAD` maps nothing and runs nothing: it
                // answers a library already loaded under this name, or from
                // this file, or fails.
                match unsafe { Library::open(Some(&path), RTLD_LAZY | RTLD_LOCAL | RTLD_NOLOAD) } {
                    Err(_) => break,
                    Ok(found) => {
                        let raw = found.into_raw();
                        // SAFETY: the handle just given up, taken back once.
                        let found = unsafe { Library::from_raw(raw) };
                        if of_file(raw, &fd, proc_root).is_ok() {
                            // Mapped already from this very file: its
                            // bytes, and nothing of it runs again.
                            return Ok(found.into());
                        }
                        // The count `RTLD_NOLOAD` took on that library,
                        // given back.
                        drop(found);
                    }
                }
            }
            if passed.len() > limit {
                return Err(super::MapError::Unverifiable(
                    "no descriptor number free of a library loaded under its name was found"
                        .to_string(),
                ));
            }
            let mut want = fd.as_raw_fd().saturating_add(1);
            while taken.contains(&want) {
                want = want.saturating_add(1);
            }
            // SAFETY: an open descriptor and a command taking one int; the
            // answer is a new descriptor, the lowest free one from `want`,
            // or -1.
            let next = unsafe { fcntl(fd.as_raw_fd(), F_DUPFD_CLOEXEC, want) };
            if next < 0 {
                return Err(super::MapError::Unverifiable(format!(
                    "the file could not be given another descriptor: {}",
                    std::io::Error::last_os_error()
                )));
            }
            passed.push(fd);
            // SAFETY: a descriptor just made and owned by nothing else.
            fd = unsafe { OwnedFd::from_raw_fd(next) };
        }
        let path = named(proc_root, fd.as_raw_fd());
        // SAFETY: the caller's contract; the descriptor holds exactly the
        // checked bytes.
        let library = unsafe { Library::open(Some(&path), super::needed::flags(global)) }
            .map_err(|e| super::MapError::Open(super::super::image::loader_words(&e)))?;
        let raw = library.into_raw();
        // SAFETY: the handle just given up, taken back once.
        let library = unsafe { Library::from_raw(raw) };
        match of_file(raw, &fd, proc_root) {
            Ok(()) => Ok(library.into()),
            Err(why) => {
                // The count this open added to a library loaded before it,
                // given back.
                let _ = library.close();
                Err(super::MapError::Unverifiable(format!(
                    "the loader answered a library already loaded that is not an image of the \
                     file read ({why})"
                )))
            }
        }
    }

    /// `Ok` when the object `handle` names is mapped from the file `fd` is
    /// open on: the device and inode `<proc_root>/self/maps` shows at its
    /// dynamic section are the file's.
    fn of_file(
        handle: *mut c_void,
        fd: &OwnedFd,
        proc_root: &std::path::Path,
    ) -> Result<(), String> {
        use std::os::unix::fs::MetadataExt as _;
        let mut map: *const LinkMap = core::ptr::null();
        // SAFETY: a handle `dlopen` answered, and a writable pointer.
        let asked = unsafe {
            dlinfo(
                handle,
                RTLD_DI_LINKMAP,
                (&mut map as *mut *const LinkMap).cast(),
            )
        };
        if asked != 0 || map.is_null() {
            return Err("the loader keeps no record of it".to_string());
        }
        // SAFETY: the loader's record of an object this handle holds open.
        let (ld, known) = unsafe { ((*map).ld, (*map).name) };
        let known = if known.is_null() {
            String::new()
        } else {
            // SAFETY: the name the loader keeps, NUL-terminated, while the
            // handle holds the object open.
            unsafe { core::ffi::CStr::from_ptr(known) }
                .to_string_lossy()
                .into_owned()
        };
        let file = std::fs::File::from(fd.try_clone().map_err(|e| e.to_string())?);
        let meta = file.metadata().map_err(|e| e.to_string())?;
        let maps = std::fs::read_to_string(proc_root.join("self/maps"))
            .map_err(|e| format!("its mappings cannot be read: {e}"))?;
        let (major, minor) = split_dev(meta.dev());
        for line in maps.lines() {
            let mut fields = line.split_ascii_whitespace();
            let (Some(range), _, _, Some(dev), Some(inode)) = (
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
            ) else {
                continue;
            };
            let Some((start, end)) = range.split_once('-') else {
                continue;
            };
            let (Ok(start), Ok(end)) = (
                usize::from_str_radix(start, 16),
                usize::from_str_radix(end, 16),
            ) else {
                continue;
            };
            if !(start..end).contains(&ld) {
                continue;
            }
            let same_dev = dev.split_once(':').is_some_and(|(a, b)| {
                u64::from_str_radix(a, 16) == Ok(major) && u64::from_str_radix(b, 16) == Ok(minor)
            });
            return if same_dev && inode.parse::<u64>() == Ok(meta.ino()) {
                Ok(())
            } else {
                Err(format!(
                    "it is {known}, mapped from device {dev}, inode {inode}"
                ))
            };
        }
        Err("no mapping holds it".to_string())
    }

    /// A `st_dev` as the major and minor numbers `/proc/self/maps` shows.
    fn split_dev(dev: u64) -> (u64, u64) {
        let major = ((dev >> 8) & 0xfff) | ((dev >> 32) & !0xfff);
        let minor = (dev & 0xff) | ((dev >> 12) & !0xff);
        (major, minor)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// A copy placed where `/proc` is not mounted: strict, it is refused
    /// naming `copy-by-path`; allowed, it is mapped by its path and the
    /// allowance reported.
    #[cfg_attr(miri, ignore = "Miri cannot map a library")]
    #[test]
    fn a_copy_with_no_proc_is_mapped_by_its_path_only_when_allowed() {
        use crate::library::registry::ImportSearch;
        let library = super::super::test_support::hello_library();
        let bytes = std::fs::read(&library).expect("the fixture reads");
        let digest = crate::library::verify::sha256(&bytes);
        let root =
            std::env::temp_dir().join(format!("guatiao-copy-by-path-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("copies");
        let missing = root.join("no-proc");
        let copying = |allow_by_path| Copying {
            dir: &dir,
            digest: &digest,
            allow_shared: false,
            allow_by_path,
            proc_root: &missing,
        };
        let verify = Verify::new(Placement::Held, |_| Ok(()));

        // SAFETY: a fixture of this repository; nothing is mapped.
        match unsafe {
            map_copy(
                &library,
                &bytes,
                &copying(false),
                ImportSearch::Library,
                &[],
                &mut Imports::new(&verify),
            )
        } {
            Err(MapError::Unverifiable(reason)) => {
                assert!(reason.contains("`copy-by-path`"), "{reason}");
            }
            other => panic!("expected unverifiable, got {other:?}"),
        }
        // SAFETY: a fixture of this repository, mapped and never unmapped.
        let (mapped, _hold, placed) = unsafe {
            map_copy(
                &library,
                &bytes,
                &copying(true),
                ImportSearch::Library,
                &[],
                &mut Imports::new(&verify),
            )
        }
        .expect("allowed, it maps by its path");
        assert_eq!(placed.allowances, [Allowance::CopyByPath]);
        assert!(placed.reused, "the strict try wrote the copy first");
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        let name = library.file_name().expect("a file name");
        assert_eq!(placed.copy, Some(dir.join(hex).join(name)));
        core::mem::forget(mapped);
        let _ = std::fs::remove_dir_all(&root);
    }
}
