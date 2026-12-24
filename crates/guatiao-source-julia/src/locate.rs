// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Finding the Julia to run: libjulia, its `bin` directory and its system
//! image, checked before anything is loaded, since a libjulia that cannot
//! start ends the process rather than answering.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A Julia installation, found and checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Install {
    /// libjulia.
    pub(crate) library: PathBuf,
    /// `Sys.BINDIR`: where the `julia` program is.
    pub(crate) bindir: PathBuf,
}

/// libjulia's file names, most specific first.
const LIBRARY_NAMES: &[&str] = if cfg!(windows) {
    &["libjulia.dll"]
} else if cfg!(target_os = "macos") {
    &["libjulia.1.dylib", "libjulia.dylib"]
} else {
    &["libjulia.so.1", "libjulia.so"]
};

/// `path` with its links and `..` resolved, or as it is. On Windows without
/// the `\\\\?\\` the system answers with: Julia joins its own directories to
/// the path libjulia was loaded from with `/` and `..`, which that form
/// takes literally.
fn resolved(path: PathBuf) -> PathBuf {
    match std::fs::canonicalize(&path) {
        Ok(real) => plain(real),
        Err(_) => path,
    }
}

fn plain(path: PathBuf) -> PathBuf {
    if !cfg!(windows) {
        return path;
    }
    let Some(text) = path.to_str() else {
        return path;
    };
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{share}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(drive) if drive.as_bytes().get(1) == Some(&b':') => PathBuf::from(drive),
        _ => path,
    }
}

/// The installation `named` names: libjulia itself, or a directory holding
/// it, its `bin` or its `lib`. Answers why not in words naming the path.
pub(crate) fn named(named: &Path) -> Result<Install, String> {
    let library = if named.is_file() {
        named.to_path_buf()
    } else if named.is_dir() {
        let dirs = [
            named.to_path_buf(),
            named.join("bin"),
            named.join("lib"),
            named.join("..").join("lib"),
        ];
        dirs.iter()
            .flat_map(|dir| LIBRARY_NAMES.iter().map(move |name| dir.join(name)))
            .find(|candidate| candidate.is_file())
            .ok_or_else(|| {
                format!(
                    "{} holds no {}, in itself, its `bin` or its `lib`",
                    named.display(),
                    LIBRARY_NAMES.join(" or ")
                )
            })?
    } else {
        return Err(format!("{} names no file or directory", named.display()));
    };
    let library = resolved(library);
    checked(library)
}

/// The installation whose `bin` directory is `bindir`.
pub(crate) fn from_bindir(bindir: &Path) -> Result<Install, String> {
    let lib = if cfg!(windows) {
        bindir.to_path_buf()
    } else {
        bindir.join("..").join("lib")
    };
    let library = LIBRARY_NAMES
        .iter()
        .map(|name| lib.join(name))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| format!("{} holds no {}", lib.display(), LIBRARY_NAMES.join(" or ")))?;
    let library = resolved(library);
    checked(library)
}

/// The installation the `julia` on `PATH` runs, by its own `Sys.BINDIR`.
/// Starts that program once.
pub(crate) fn on_path() -> Result<Install, String> {
    let mut julia = Command::new("julia");
    julia
        .args([
            "--startup-file=no",
            "--history-file=no",
            "-e",
            "print(Sys.BINDIR)",
        ])
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: a host with no console would open one.
        julia.creation_flags(0x0800_0000);
    }
    let ran = julia
        .output()
        .map_err(|e| format!("no `julia` runs from PATH ({e})"))?;
    if !ran.status.success() {
        return Err(format!(
            "the `julia` on PATH did not say where it is ({}): {}",
            ran.status,
            String::from_utf8_lossy(&ran.stderr).trim()
        ));
    }
    let bindir = String::from_utf8_lossy(&ran.stdout).trim().to_string();
    from_bindir(Path::new(&bindir))
}

/// libjulia at `library`, with its `bin` directory and system image found
/// and its architecture this process's.
fn checked(library: PathBuf) -> Result<Install, String> {
    if let Some(built) = architecture(&library)
        && built != std::env::consts::ARCH
    {
        return Err(format!(
            "{} is built for {built}, and this process is {}: run a Julia built for {}",
            library.display(),
            std::env::consts::ARCH,
            std::env::consts::ARCH
        ));
    }
    let dir = library.parent().map(Path::to_path_buf).unwrap_or_default();
    // Windows keeps libjulia in `bin`, elsewhere in `lib` beside it.
    let (bindir, libdir) = if cfg!(windows) {
        (dir.clone(), dir.join("..").join("lib"))
    } else {
        (dir.join("..").join("bin"), dir.clone())
    };
    let image = libdir
        .join("julia")
        .join(format!("sys{}", std::env::consts::DLL_SUFFIX));
    if !image.is_file() {
        return Err(format!(
            "{} has no system image at {}: it is not a Julia installation this source can start",
            library.display(),
            image.display()
        ));
    }
    let bindir = resolved(bindir);
    Ok(Install { library, bindir })
}

/// The architecture a library file is built for, in `std::env::consts::ARCH`'s
/// words, read from its header: `None` when the header is not one this reads.
pub(crate) fn architecture(path: &Path) -> Option<&'static str> {
    use std::io::Read;
    let mut head = vec![0u8; 4096];
    let mut file = std::fs::File::open(path).ok()?;
    let read = file.read(&mut head).ok()?;
    head.truncate(read);
    header_architecture(&head)
}

fn header_architecture(head: &[u8]) -> Option<&'static str> {
    let u16_at = |at: usize| {
        head.get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    };
    let u32_at = |at: usize| {
        head.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if head.starts_with(b"\x7fELF") {
        // Little-endian ELF: `e_machine` at 18.
        return match u16_at(18)? {
            0x3e => Some("x86_64"),
            0xb7 => Some("aarch64"),
            0x28 => Some("arm"),
            0x03 => Some("x86"),
            0xf3 => Some("riscv64"),
            0x15 => Some("powerpc64"),
            _ => None,
        };
    }
    if head.starts_with(b"MZ") {
        let pe = u32_at(0x3c)? as usize;
        if head.get(pe..pe + 4)? != b"PE\0\0" {
            return None;
        }
        return match u16_at(pe + 4)? {
            0x8664 => Some("x86_64"),
            0xaa64 => Some("aarch64"),
            0x014c => Some("x86"),
            _ => None,
        };
    }
    // 64-bit Mach-O, little-endian; a universal file holds several.
    if u32_at(0)? == 0xfeed_facf {
        return match u32_at(4)? {
            0x0100_0007 => Some("x86_64"),
            0x0100_000c => Some("aarch64"),
            _ => None,
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn elf(machine: u16) -> Vec<u8> {
        let mut head = b"\x7fELF\x02\x01\x01".to_vec();
        head.resize(18, 0);
        head.extend_from_slice(&machine.to_le_bytes());
        head
    }

    fn pe(machine: u16) -> Vec<u8> {
        let mut head = b"MZ".to_vec();
        head.resize(0x3c, 0);
        head.extend_from_slice(&0x80u32.to_le_bytes());
        head.resize(0x80, 0);
        head.extend_from_slice(b"PE\0\0");
        head.extend_from_slice(&machine.to_le_bytes());
        head
    }

    #[test]
    fn a_header_names_its_architecture() {
        assert_eq!(header_architecture(&elf(0x3e)), Some("x86_64"));
        assert_eq!(header_architecture(&elf(0xb7)), Some("aarch64"));
        assert_eq!(header_architecture(&pe(0x8664)), Some("x86_64"));
        assert_eq!(header_architecture(&pe(0xaa64)), Some("aarch64"));
        assert_eq!(header_architecture(b"#!/bin/sh"), None);
        assert_eq!(header_architecture(b"MZ"), None);
    }

    #[cfg(windows)]
    #[test]
    fn a_resolved_path_is_one_julia_can_join_to() {
        assert_eq!(
            plain(PathBuf::from(r"\\?\C:\julia\bin")),
            PathBuf::from(r"C:\julia\bin")
        );
        assert_eq!(
            plain(PathBuf::from(r"\\?\UNC\host\share\bin")),
            PathBuf::from(r"\\host\share\bin")
        );
        let dir = resolved(std::env::temp_dir());
        assert!(
            !dir.display().to_string().starts_with(r"\\?"),
            "{}",
            dir.display()
        );
    }

    #[test]
    fn a_path_holding_no_julia_is_refused_in_words_naming_it() {
        let dir = std::env::temp_dir().join("guatiao-source-julia-no-julia");
        std::fs::create_dir_all(&dir).unwrap();
        let why = named(&dir).unwrap_err();
        assert!(why.contains("holds no libjulia"), "{why}");
        let why = named(&dir.join("missing")).unwrap_err();
        assert!(why.contains("names no file or directory"), "{why}");
    }
}
