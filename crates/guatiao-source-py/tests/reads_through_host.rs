// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A library's own files are read through its host and nowhere else: no
//! file under `src/` reads one by its path (`Manifest::read_file`, which is
//! `Host::read_file`, is the read), so the bytes the host's check is shown
//! are the bytes interpreted.

use std::path::{Path, PathBuf};

/// What reads a whole file by its path.
const READS: [&str; 8] = [
    "read_bytes(",
    "read_text(",
    "with open(",
    "= open(",
    "fs::read(",
    "fs::read_to_string(",
    "File::open(",
    "OpenOptions",
];

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("src/ lists") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs" || e == "py") {
            found.push(path);
        }
    }
}

#[test]
fn no_library_file_is_read_but_through_the_host() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    assert!(!files.is_empty(), "src/ holds the crate");
    let mut reads = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).expect("a source file");
        for (n, line) in text.lines().enumerate() {
            if READS.iter().any(|r| line.contains(r)) && !line.contains("/proc/") {
                reads.push(format!("{}:{}: {}", file.display(), n + 1, line.trim()));
            }
        }
    }
    assert!(
        reads.is_empty(),
        "read a library's file through `Manifest::read_file`:\n{}",
        reads.join("\n")
    );
}
