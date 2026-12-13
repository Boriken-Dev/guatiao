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

use std::io::Read as _;
use std::path::{Path, PathBuf};

/// A file this registry read, and what keeps it from changing until it is
/// mapped.
#[derive(Debug)]
pub(crate) struct ReadFile {
    /// Every byte, read through `hold` where there is one.
    pub(crate) bytes: Vec<u8>,
    /// The hold, or `None` when the host allowed reading the file unheld.
    hold: Option<Hold>,
}

impl ReadFile {
    /// Whether it was read with no hold.
    pub(crate) fn unheld(&self) -> bool {
        self.hold.is_none()
    }
}

/// What keeps a held file as it was read: on Windows its handle, opened
/// sharing nothing but reading. Nothing elsewhere, where the bytes are
/// mapped from a sealed copy instead.
#[derive(Debug, Default)]
pub(crate) struct Hold {
    #[cfg(windows)]
    file: Option<std::fs::File>,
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
    /// `/proc`.
    Unverifiable(String),
    /// The loader refused the bytes, in its own words.
    Open(String),
}

/// Reads the file at `path` in full under a hold; with `allow_unheld`, a
/// file that cannot be held is read without one.
pub(crate) fn read(path: &Path, allow_unheld: bool) -> Result<ReadFile, ReadError> {
    let (mut file, hold) = open_held(path, allow_unheld)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(ReadError::Io)?;
    let hold = hold.map(|mut hold| {
        hold.keep(file);
        hold
    });
    Ok(ReadFile { bytes, hold })
}

/// The file opened sharing only reads, and its hold; or, refused because
/// another handle writes it and `allow_unheld` says so, opened plainly.
#[cfg(windows)]
fn open_held(path: &Path, allow_unheld: bool) -> Result<(std::fs::File, Option<Hold>), ReadError> {
    use std::os::windows::fs::OpenOptionsExt as _;
    const FILE_SHARE_READ: u32 = 1;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    match std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
    {
        Ok(file) => Ok((file, Some(Hold::default()))),
        Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => {
            if !allow_unheld {
                return Err(ReadError::Unheld(format!(
                    "it cannot be held while it is read and mapped: another handle has it open \
                     for writing or mapped writable ({e}); allow `unheld` to load it with no hold"
                )));
            }
            std::fs::File::open(path)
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
    std::fs::File::open(path)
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
    host: super::Host,
    search: crate::library::registry::ImportSearch,
) -> Result<super::Opened, MapError> {
    // SAFETY: naming a file is choosing to run it, and the host's check
    // accepted these bytes.
    let (library, hold) = unsafe { map_read(path, &mut read, search, &[])? };
    let bytes = &read.bytes;
    // SAFETY: forwarded; `library` was just mapped from `bytes`.
    Ok(unsafe {
        super::image::enter(library, hold, host, |entry_at| {
            super::mapped::place(path, entry_at, |_| {
                crate::library::scan::layout_bytes(bytes)
            })
        })
    })
}

/// Maps `read`, the file at `path`: the path its handle names on Windows,
/// a sealed copy of its bytes on Linux; by `path` itself when it was read
/// unheld. Hands back the loader's handle and the hold to keep with it.
///
/// # Safety
///
/// As [`super::image::open`]: mapping the bytes runs their initialisers.
pub(crate) unsafe fn map_read(
    path: &Path,
    read: &mut ReadFile,
    search: crate::library::registry::ImportSearch,
    import_dirs: &[PathBuf],
) -> Result<(libloading::Library, Hold), MapError> {
    let Some(hold) = read.hold.take() else {
        // SAFETY: forwarded.
        let library =
            unsafe { super::image::map(path, search, import_dirs) }.map_err(MapError::Open)?;
        return Ok((library, Hold::default()));
    };
    // SAFETY: forwarded.
    let library = unsafe { map_held(path, &read.bytes, &hold, search, import_dirs)? };
    Ok((library, hold))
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
) -> Result<libloading::Library, MapError> {
    let file = hold.file.as_ref().ok_or_else(|| {
        MapError::Unverifiable(format!("{} was read with no handle kept", path.display()))
    })?;
    let named = final_path(file).map_err(|e| {
        MapError::Unverifiable(format!("the held file's path could not be read: {e}"))
    })?;
    if let Some(module) = module::loaded(&named) {
        module::of_file(module, file).map_err(|why| MapError::Unverifiable(stale(path, &why)))?;
    }
    // SAFETY: forwarded; `named` is the file `hold` holds, which no one can
    // write, rename or delete while it is held, and no module of another
    // file answered that name just now.
    let library =
        unsafe { super::image::map(&named, search, import_dirs) }.map_err(MapError::Open)?;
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
    _import_dirs: &[PathBuf],
) -> Result<libloading::Library, MapError> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "guatiao-library".to_string());
    let sealed = memfd::sealed(&name, bytes).map_err(MapError::Unverifiable)?;
    // SAFETY: forwarded; the copy holds exactly `bytes` and no one can
    // change it.
    unsafe { memfd::map(sealed) }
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
) -> Result<libloading::Library, MapError> {
    Err(MapError::Unverifiable(
        "a held file is offered on Windows and Linux only".to_string(),
    ))
}

#[cfg(target_os = "linux")]
mod memfd {
    use core::ffi::{c_char, c_int, c_uint};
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
    /// How many descriptor numbers are tried before giving up on finding
    /// one no loaded library is named after.
    const TRIES: usize = 64;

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

    /// `/proc/self/fd/N` for a descriptor.
    fn named(fd: c_int) -> std::path::PathBuf {
        std::path::PathBuf::from(format!("/proc/self/fd/{fd}"))
    }

    /// Maps the sealed file through `/proc/self/fd/N`, at a number no
    /// library loaded already is named after, and closes the descriptor.
    ///
    /// glibc answers a `dlopen` with a library already loaded under the
    /// same name, so a number a closed descriptor had would map that older
    /// library instead. Such a number is passed over for a higher one.
    ///
    /// # Safety
    ///
    /// As [`super::map_read`].
    pub(super) unsafe fn map(sealed: OwnedFd) -> Result<libloading::Library, super::MapError> {
        use libloading::os::unix::Library;
        let mut passed: Vec<OwnedFd> = Vec::new();
        let mut fd = sealed;
        for _ in 0..TRIES {
            let path = named(fd.as_raw_fd());
            // SAFETY: `RTLD_NOLOAD` maps nothing and runs nothing: it
            // answers a library already loaded under this name, or fails.
            match unsafe { Library::open(Some(&path), RTLD_LAZY | RTLD_LOCAL | RTLD_NOLOAD) } {
                Err(_) => {
                    // SAFETY: the caller's contract; the descriptor holds
                    // exactly the checked bytes and is sealed.
                    let mapped = unsafe { Library::open(Some(&path), RTLD_LAZY | RTLD_LOCAL) }
                        .map_err(|e| super::MapError::Open(super::super::image::loader_words(&e)));
                    return mapped.map(Into::into);
                }
                Ok(taken) => {
                    // The count `RTLD_NOLOAD` took on that library, given
                    // back.
                    drop(taken);
                    // SAFETY: an open descriptor and a command taking one
                    // int; the answer is a new descriptor or -1.
                    let next =
                        unsafe { fcntl(fd.as_raw_fd(), F_DUPFD_CLOEXEC, fd.as_raw_fd() + 1) };
                    if next < 0 {
                        return Err(super::MapError::Unverifiable(format!(
                            "the sealed file could not be given another descriptor: {}",
                            std::io::Error::last_os_error()
                        )));
                    }
                    // Kept open until the end, so the number is not handed
                    // out again meanwhile.
                    passed.push(fd);
                    // SAFETY: a descriptor just made and owned by nothing
                    // else.
                    fd = unsafe { OwnedFd::from_raw_fd(next) };
                }
            }
        }
        Err(super::MapError::Unverifiable(format!(
            "no descriptor number in {TRIES} tries was free of a library loaded under its name"
        )))
    }
}
