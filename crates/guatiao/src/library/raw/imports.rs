// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Windows: which libraries a file imports that the narrow search leaves
//! missing, and mapping each from where a wider search finds it, so that
//! only those come from there.
//!
//! The narrow search (`LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR |
//! LOAD_LIBRARY_SEARCH_DEFAULT_DIRS`) looks beside the file, beside the
//! host's executable, in the system directory and in directories the
//! process added; a library already loaded answers its name. A file it
//! refuses with error 126 is read here (its import table, never mapped),
//! and each direct import none of those places holds is named. Mapping
//! such an import first, by its full path, makes it the one the file's
//! import binds to: a library already loaded answers its name. A library
//! mapped that way forwards exports to others (`python3.dll` to
//! `python3XX.dll`), which are bound only when the file is, under the
//! file's search, so those beside it are mapped first as well.

use std::path::{Path, PathBuf};

use libloading::os::windows::{
    LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
    LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, Library,
};

/// The search every file is opened with first.
pub(super) const NARROW: u32 = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    fn GetWindowsDirectoryW(buffer: *mut u16, size: u32) -> u32;
    fn GetModuleFileNameW(module: *mut core::ffi::c_void, name: *mut u16, size: u32) -> u32;
}

/// A directory one of the two calls answers.
fn system_path(call: unsafe extern "system" fn(*mut u16, u32) -> u32) -> Option<PathBuf> {
    let mut buffer = vec![0u16; 1024];
    // SAFETY: a writable buffer of the length given.
    let len = unsafe { call(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    (len > 0 && len < buffer.len()).then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..len])))
}

/// The libraries `file` names in its import table, each once, in order.
/// Delay-loaded imports are not there, and none for a file that does not
/// parse.
fn direct_imports(file: &Path) -> Vec<String> {
    match std::fs::read(file) {
        Ok(data) => imports_in(&data),
        Err(_) => Vec::new(),
    }
}

/// [`direct_imports`] of a file holding `data`.
fn imports_in(data: &[u8]) -> Vec<String> {
    use object::Object;
    let Ok(parsed) = object::File::parse(data) else {
        return Vec::new();
    };
    let Ok(imports) = parsed.imports() else {
        return Vec::new();
    };
    let mut names: Vec<String> = Vec::new();
    for import in imports.into_iter().flatten() {
        let name = String::from_utf8_lossy(import.library()).into_owned();
        if plain(&name) && !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            names.push(name);
        }
    }
    names
}

/// The libraries the exports of a file holding `data` forward to, by file
/// name, each once.
fn forwarded(data: &[u8]) -> Vec<String> {
    use object::read::pe::{ExportTarget, ImageNtHeaders, PeFile};
    fn targets<Pe: ImageNtHeaders>(data: &[u8]) -> Vec<Vec<u8>> {
        let Ok(pe) = PeFile::<Pe>::parse(data) else {
            return Vec::new();
        };
        let Ok(Some(table)) = pe.export_table() else {
            return Vec::new();
        };
        let Ok(exports) = table.exports() else {
            return Vec::new();
        };
        exports
            .into_iter()
            .filter_map(|e| match e.target {
                ExportTarget::ForwardByName(library, _)
                | ExportTarget::ForwardByOrdinal(library, _) => Some(library.to_vec()),
                ExportTarget::Address(_) => None,
            })
            .collect()
    }
    let found = match object::FileKind::parse(data) {
        Ok(object::FileKind::Pe32) => targets::<object::pe::ImageNtHeaders32>(data),
        Ok(object::FileKind::Pe64) => targets::<object::pe::ImageNtHeaders64>(data),
        _ => Vec::new(),
    };
    let mut names: Vec<String> = Vec::new();
    for library in found {
        let mut name = String::from_utf8_lossy(&library).into_owned();
        if !name.contains('.') {
            name.push_str(".dll");
        }
        if plain(&name) && !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            names.push(name);
        }
    }
    names
}

/// Where the library loaded under `name` was mapped from, if one is.
fn loaded_from(name: &str) -> Option<PathBuf> {
    let handle = Library::open_already_loaded(name).ok()?.into_raw();
    let mut buffer = vec![0u16; 32 * 1024];
    // SAFETY: a module this handle holds loaded, and a buffer of the
    // length given.
    let len = unsafe {
        GetModuleFileNameW(
            handle as *mut core::ffi::c_void,
            buffer.as_mut_ptr(),
            buffer.len() as u32,
        )
    } as usize;
    // SAFETY: the handle `into_raw` gave, given back once to be let go.
    drop(unsafe { Library::from_raw(handle) });
    (len > 0 && len < buffer.len()).then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..len])))
}

/// Whether `name` is a file name and nothing more: a name a file records
/// with a directory or a drive in it would be looked for there instead of
/// where the search goes.
fn plain(name: &str) -> bool {
    !name.is_empty() && !name.contains(['\\', '/', ':'])
}

/// The names under `HKLM\SYSTEM\CurrentControlSet\Control\Session
/// Manager\KnownDLLs`, which the loader answers from the system's own
/// sections before it looks in any directory. Empty when the key cannot be
/// read, so more is shown to a check, never less.
fn known_dlls() -> Vec<String> {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            key: isize,
            sub: *const u16,
            options: u32,
            sam: u32,
            out: *mut isize,
        ) -> i32;
        fn RegEnumValueW(
            key: isize,
            index: u32,
            name: *mut u16,
            name_len: *mut u32,
            reserved: *mut u32,
            kind: *mut u32,
            data: *mut u8,
            data_len: *mut u32,
        ) -> i32;
        fn RegCloseKey(key: isize) -> i32;
    }
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002_u32 as i32 as isize;
    const KEY_READ: u32 = 0x2_0019;
    const REG_SZ: u32 = 1;
    const ERROR_NO_MORE_ITEMS: i32 = 259;
    let sub: Vec<u16> = r"SYSTEM\CurrentControlSet\Control\Session Manager\KnownDLLs"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let mut key = 0isize;
    // SAFETY: a NUL-terminated name and a writable out pointer.
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, sub.as_ptr(), 0, KEY_READ, &mut key) } != 0 {
        return Vec::new();
    }
    let mut names = Vec::new();
    for index in 0..4096 {
        let mut name = [0u16; 256];
        let mut name_len = name.len() as u32;
        let mut data = [0u8; 1024];
        let mut data_len = data.len() as u32;
        let mut kind = 0u32;
        // SAFETY: writable buffers of the lengths given.
        let status = unsafe {
            RegEnumValueW(
                key,
                index,
                name.as_mut_ptr(),
                &mut name_len,
                core::ptr::null_mut(),
                &mut kind,
                data.as_mut_ptr(),
                &mut data_len,
            )
        };
        if status == ERROR_NO_MORE_ITEMS {
            break;
        }
        if status != 0 || kind != REG_SZ {
            continue;
        }
        let units: Vec<u16> = data[..(data_len as usize).min(data.len())]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|&u| u != 0)
            .collect();
        names.push(String::from_utf16_lossy(&units));
    }
    // SAFETY: the key opened above, closed once.
    unsafe { RegCloseKey(key) };
    names
}

/// The file `name` names beside the library, in `dir`, when the narrow
/// search takes it from there: it is a bare file name there, and neither
/// a library already loaded, an API set nor a known DLL answers for it
/// first. The directory is searched before the system's, so a system
/// library's name that is not one of those is taken from it too.
fn beside(dir: &Path, name: &str, known: &[String]) -> Option<PathBuf> {
    if !plain(name) || answered(name) || known.iter().any(|k| k.eq_ignore_ascii_case(name)) {
        return None;
    }
    let file = dir.join(name);
    file.is_file().then_some(file)
}

/// Whether a library of this name is already loaded, or is an API set the
/// system answers itself.
fn answered(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("api-ms-") || lower.starts_with("ext-ms-") {
        return true;
    }
    Library::open_already_loaded(name).is_ok()
}

/// Whether the loader finds `name` beside the host, in a directory the
/// process added or in the system directory, asked for it as data: mapped
/// as a resource, which runs nothing, and let go at once.
fn found_by_loader(name: &str) -> bool {
    // SAFETY: a data file's mapping runs no code of it.
    unsafe {
        Library::load_with_flags(
            name,
            LOAD_LIBRARY_AS_IMAGE_RESOURCE
                | LOAD_LIBRARY_AS_DATAFILE
                | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
        )
    }
    .is_ok()
}

/// What `file` imports directly that is not already loaded, not beside it
/// and not where the loader's default directories (the host's, those the
/// process added, the system's) hold it.
pub(super) fn missing(file: &Path) -> Vec<String> {
    let mut places: Vec<PathBuf> = Vec::new();
    places.extend(file.parent().map(Path::to_path_buf));
    places.extend(
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf)),
    );
    places.extend(system_path(GetSystemDirectoryW));
    direct_imports(file)
        .into_iter()
        .filter(|name| {
            !answered(name)
                && !places.iter().any(|dir| dir.join(name).is_file())
                && !found_by_loader(name)
        })
        .collect()
}

/// Where a missing import is looked for, in order: `dirs`, then, `wide`,
/// where Windows' standard search goes after the system directory: the
/// 16-bit system directory, the Windows directory, the current directory
/// and `PATH`.
pub(super) fn places(dirs: &[PathBuf], wide: bool) -> Vec<PathBuf> {
    let mut places = dirs.to_vec();
    if wide {
        if let Some(windows) = system_path(GetWindowsDirectoryW) {
            places.push(windows.join("System"));
            places.push(windows);
        }
        places.extend(std::env::current_dir().ok());
        if let Some(path) = std::env::var_os("PATH") {
            places.extend(std::env::split_paths(&path).filter(|p| p.is_absolute()));
        }
    }
    places
}

/// Why the missing imports could not be mapped first.
pub(super) enum Preload {
    /// None of the places holds these.
    Unfound(Vec<String>),
    /// The loader refused one, in its words.
    Refused(String),
    /// Verified loading refused one, or could not verify it.
    Verify(super::verify::MapError),
}

/// How each file mapped first is read and mapped: plainly, or held and
/// shown to the registry's check.
pub(super) trait Preloader {
    /// The directory the library being mapped came from, when what the
    /// narrow search takes from it is to be read and mapped through this
    /// preloader too (a check is set); none otherwise.
    fn beside(&self) -> Option<&Path> {
        None
    }

    /// The bytes of `file`, which is mapped once every file is read; an
    /// error stops the load before anything is mapped.
    fn read(&mut self, file: &Path) -> Result<Vec<u8>, Preload>;

    /// Maps `file`, read before.
    ///
    /// # Safety
    ///
    /// As [`preload`].
    unsafe fn map(&mut self, file: &Path) -> Result<Library, Preload>;
}

/// Each file read by its path and mapped by it, under the narrow search.
pub(super) struct Plain;

impl Preloader for Plain {
    fn read(&mut self, file: &Path) -> Result<Vec<u8>, Preload> {
        // Unreadable, it forwards to nothing; the map says why it fails.
        Ok(std::fs::read(file).unwrap_or_default())
    }

    unsafe fn map(&mut self, file: &Path) -> Result<Library, Preload> {
        // SAFETY: the caller's contract.
        unsafe { Library::load_with_flags(file, NARROW) }.map_err(|e| {
            Preload::Refused(format!(
                "{}: {}",
                file.display(),
                super::image::loader_words(&e)
            ))
        })
    }
}

/// Maps each of `missing` from the first of `places` holding it, by its
/// full path and under the narrow search, and what each forwards to from
/// beside it; nothing is mapped unless every one is found and read. What a
/// library `file` imports that is already loaded forwards to is mapped
/// from beside it too, as another thread may be mapping it now. Every file
/// is read through `preloader` before the first is mapped, so a refusal
/// maps none of them. The handles answered keep them mapped; dropped, they
/// are let go.
///
/// # Safety
///
/// Mapping runs a library's initialisers: the caller names files it is
/// willing to run, and these are what such a file imports.
pub(super) unsafe fn preload(
    file: &Path,
    missing: &[String],
    places: &[PathBuf],
    preloader: &mut dyn Preloader,
) -> Result<Vec<Library>, Preload> {
    let mut files = Vec::new();
    for name in direct_imports(file) {
        let Some(loaded) = loaded_from(&name) else {
            continue;
        };
        let Some(dir) = loaded.parent() else {
            continue;
        };
        let bytes = std::fs::read(&loaded).unwrap_or_default();
        for target in forwarded(&bytes) {
            let beside = dir.join(&target);
            if !answered(&target) && beside.is_file() {
                files.push(beside);
            }
        }
    }
    let mut unfound = Vec::new();
    for name in missing {
        match places
            .iter()
            .map(|dir| dir.join(name))
            .find(|f| f.is_file())
        {
            Some(file) => files.push(file),
            None => unfound.push(name.clone()),
        }
    }
    if !unfound.is_empty() {
        return Err(Preload::Unfound(unfound));
    }
    let mut order: Vec<PathBuf> = Vec::new();
    while let Some(file) = files.pop() {
        if order.contains(&file) {
            continue;
        }
        let bytes = preloader.read(&file)?;
        if let Some(dir) = file.parent() {
            for name in forwarded(&bytes) {
                let beside = dir.join(&name);
                if !answered(&name) && beside.is_file() {
                    files.push(beside);
                }
            }
        }
        order.push(file);
    }
    // What a file forwards to first, so a library beside it that it also
    // imports is the one read here when the loader looks for it.
    let mut mapped = Vec::new();
    for file in order.iter().rev() {
        // SAFETY: the caller's contract.
        mapped.push(unsafe { preloader.map(file)? });
    }
    Ok(mapped)
}

/// How deep a chain of imports beside the library is followed; a longer
/// one is refused rather than left to the loader.
const MAX_DEPTH: usize = 64;

/// Maps what the narrow search would take from `dir`, beside the library
/// `root`, for each of its imports and, in turn, theirs and the libraries
/// their exports forward to: each read through `preloader` as it is
/// found, so every one is read (and checked) before the first is mapped,
/// then mapped by its full path, what a file needs before it. A library
/// already loaded, an API set and a known DLL answer for themselves and
/// are not followed. The handles answered keep them mapped.
///
/// # Safety
///
/// As [`preload`].
pub(super) unsafe fn preload_beside(
    root: &Path,
    dir: &Path,
    preloader: &mut dyn Preloader,
) -> Result<Vec<Library>, Preload> {
    // Unreadable, the walk cannot say what the loader would take beside
    // it: the load is refused rather than left to it.
    let bytes =
        std::fs::read(root).map_err(|e| Preload::Refused(format!("{}: {e}", root.display())))?;
    let known = known_dlls();
    let mut seen: Vec<String> = Vec::new();
    let mut order: Vec<PathBuf> = Vec::new();
    collect(
        dir, &bytes, &known, preloader, &mut seen, &mut order, MAX_DEPTH,
    )?;
    let mut mapped = Vec::new();
    for file in &order {
        // SAFETY: the caller's contract.
        mapped.push(unsafe { preloader.map(file)? });
    }
    Ok(mapped)
}

/// The files beside `dir` that `bytes` needs, each read once through
/// `preloader`, in the order each can be mapped: what a file needs first.
fn collect(
    dir: &Path,
    bytes: &[u8],
    known: &[String],
    preloader: &mut dyn Preloader,
    seen: &mut Vec<String>,
    order: &mut Vec<PathBuf>,
    depth: usize,
) -> Result<(), Preload> {
    for name in imports_in(bytes).into_iter().chain(forwarded(bytes)) {
        let Some(file) = beside(dir, &name, known) else {
            continue;
        };
        let key = file.to_string_lossy().to_lowercase();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        if depth == 0 {
            return Err(Preload::Refused(format!(
                "{}: imports beside the library are nested more than {MAX_DEPTH} deep",
                file.display()
            )));
        }
        let read = preloader.read(&file)?;
        collect(dir, &read, known, preloader, seen, order, depth - 1)?;
        order.push(file);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn only_a_bare_file_name_is_looked_for() {
        assert!(plain("python3.dll"));
        assert!(plain("api-ms-win-crt-runtime-l1-1-0.dll"));
        for name in [
            "",
            r"C:\evil\x.dll",
            "..\\x.dll",
            "sub/x.dll",
            "D:x.dll",
            r"\\host\share\x.dll",
        ] {
            assert!(!plain(name), "{name}");
        }
    }
}
