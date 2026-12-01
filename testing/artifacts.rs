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
