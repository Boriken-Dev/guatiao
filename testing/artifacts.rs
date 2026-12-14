//! Finds the libraries and programs cargo built for a test, wherever this cargo puts them.
//!
//! Included by the tests that need one with `#[path = "..."] mod artifacts;`. Cargo before 1.100 leaves a
//! dependency's artifact in the profile's `deps/` (and the workspace's own beside it); 1.100 keeps the test binary
//! and the artifacts in a folder of their package under `build/`. The profile folder is the first ancestor of the
//! test binary with a `deps/` or `examples/` folder.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

/// The profile folder (`target/debug`) the running test binary was built into.
pub fn profile_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .skip(1)
        .find(|dir| dir.join("deps").is_dir() || dir.join("examples").is_dir())
        .map(Path::to_path_buf)
}

/// The newest file called exactly `file` in the profile folder, its `deps/`, `examples/` or anywhere under `build/`.
pub fn find(file: &str) -> Option<PathBuf> {
    find_all(file).into_iter().next()
}

/// Every file called exactly `file` where `find` looks, the newest first.
pub fn find_all(file: &str) -> Vec<PathBuf> {
    let Some(profile) = profile_dir() else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = [profile.join(file), profile.join("deps").join(file)]
        .into_iter()
        .chain([profile.join("examples").join(file)])
        .filter(|p| p.is_file())
        .collect();
    let mut folders = vec![profile.join("build")];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                folders.push(entry.path());
            } else if entry.file_name() == file {
                found.push(entry.path());
            }
        }
    }
    found.sort_by_key(|p| core::cmp::Reverse(modified(p)));
    found
}

fn modified(path: &Path) -> Option<std::time::SystemTime> {
    path.metadata().and_then(|meta| meta.modified()).ok()
}

/// The shared library cargo built for the crate or example `stem` (`stem` as in `lib<stem>.so`).
pub fn library(stem: &str) -> Option<PathBuf> {
    find(&format!(
        "{}{stem}{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    ))
}

/// The program cargo built for the binary or example `stem`.
pub fn program(stem: &str) -> Option<PathBuf> {
    find(&format!("{stem}{}", std::env::consts::EXE_SUFFIX))
}

/// The newest shared library for `stem` whose file holds every one of `names`. An export's name appears as bytes in
/// a `.dll`'s export table, a `.so`'s dynamic symbol table and a `.dylib`'s symbol table, so a byte search tells a
/// build with a feature on from one without it (this cargo keeps one build per feature set).
pub fn library_exporting(stem: &str, names: &[&str]) -> Option<PathBuf> {
    let file = format!(
        "{}{stem}{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );
    find_all(&file)
        .into_iter()
        .find(|path| file_holds_all(path, names))
}

/// Whether the file at `path` contains every one of `names` as bytes.
pub fn file_holds_all(path: &Path, names: &[&str]) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    names.iter().all(|name| {
        let name = name.as_bytes();
        !name.is_empty() && bytes.windows(name.len()).any(|w| w == name)
    })
}

/// `library(stem)` copied into `dir` (with its import library on Windows), so that programs linked against several
/// of them find each beside the program. A copy already there with the same contents is kept: tests in one process
/// stage the same files.
pub fn staged(stem: &str, dir: &Path) -> Option<PathBuf> {
    stage(library(stem)?, dir)
}

/// Like `staged`, of the newest build exporting every one of `names`; `None` when no build does.
pub fn staged_exporting(stem: &str, dir: &Path, names: &[&str]) -> Option<PathBuf> {
    stage(library_exporting(stem, names)?, dir)
}

fn stage(source: PathBuf, dir: &Path) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let mut files = vec![source.clone()];
    files.push(source.with_extension("dll.lib"));
    for file in files.into_iter().filter(|f| f.is_file()) {
        let target = dir.join(file.file_name()?);
        let same = target.is_file()
            && matches!(
                (std::fs::read(&target), std::fs::read(&file)),
                (Ok(a), Ok(b)) if a == b
            );
        if !same {
            let unique = format!(
                "{}.{:?}.tmp",
                file.file_name()?.to_string_lossy(),
                std::thread::current().id()
            );
            let part = dir.join(unique);
            std::fs::copy(&file, &part).ok()?;
            if std::fs::rename(&part, &target).is_err() {
                let _ = std::fs::remove_file(&part);
            }
        }
    }
    Some(dir.join(source.file_name()?))
}
