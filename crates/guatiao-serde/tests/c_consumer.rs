// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A C program that loads and dumps a value in three formats.
//!
//! Everything else in this crate's suite drives the API from Rust. This
//! one does not: it compiles C against the committed header, links the
//! artifact, and runs it — which is the only way to find out whether the
//! exported surface is actually usable by the audience it exists for.
//!
//! # Skipping
//!
//! With no C compiler, or with the shared libraries not built, this
//! prints a stated skip and passes. A missing toolchain is an environment
//! fact; failing over it would make the suite red where nothing is wrong.
//! The header-drift check below never skips.

#![cfg(all(feature = "json", feature = "toml", feature = "yaml"))]

use std::path::PathBuf;
use std::process::Command;

#[path = "../../guatiao/tests/support/c_compiler.rs"]
mod c_compiler;

#[path = "../../../testing/artifacts.rs"]
mod artifacts;

/// What the C program calls from the serde library: this cargo keeps a build per feature set, and only one with
/// every format has them all.
const SERDE_EXPORTS: &[&str] = &[
    "guatiao_json_emit",
    "guatiao_json_parse_ex",
    "guatiao_toml_emit",
    "guatiao_toml_parse_ex",
    "guatiao_yaml_emit",
    "guatiao_yaml_parse",
    "guatiao_yaml_parse_ex",
];

/// The directory holding a built shared library, and that library.
///
/// `cargo test` does not build a cdylib for the package under test, so
/// this answers `None` rather than panicking and the caller states the
/// skip.
fn shared_library(stem: &str, names: &[&str]) -> Option<(PathBuf, PathBuf)> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("libraries");
    let path = artifacts::staged_exporting(stem, &dir, names)?;
    Some((dir, path))
}

/// **The committed header is what this build rendered.**
///
/// Without this, an edit to the Rust that nobody regenerated ships a
/// header describing a different ABI — and the consumer who finds out is
/// somebody else's.
///
/// Never skips.
#[test]
#[cfg(feature = "c-header")]
fn the_committed_header_is_what_this_build_rendered() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let committed = std::fs::read_to_string(manifest.join("include/guatiao_serde.h"))
        .expect("the header is committed");
    let fresh = std::fs::read_to_string(env!("GUATIAO_SERDE_GENERATED_HEADER"))
        .expect("build.rs rendered one");

    assert_eq!(
        first_difference(&committed, &fresh),
        None,
        "the committed header is not what this build renders. Regenerate it:\n  \
         GUATIAO_WRITE_HEADER=1 cargo build -p guatiao-serde \
         --features c-header,json,toml,yaml"
    );
}

#[cfg(feature = "c-header")]
fn first_difference(a: &str, b: &str) -> Option<String> {
    for (n, (x, y)) in a.lines().zip(b.lines()).enumerate() {
        if x != y {
            return Some(format!("line {}: committed {x:?} vs fresh {y:?}", n + 1));
        }
    }
    (a.lines().count() != b.lines().count()).then(|| {
        format!(
            "a different number of lines: committed {}, fresh {}",
            a.lines().count(),
            b.lines().count()
        )
    })
}

/// A C program loads and dumps a value in three formats.
#[test]
fn a_c_program_loads_and_dumps_a_value() {
    compile_and_run("serde_consumer", "guatiao_serde_consumer");
}

/// A C program reads JSON into its own struct and writes TOML from it,
/// with no value in between.
#[test]
fn a_c_program_reads_and_writes_its_own_struct() {
    compile_and_run("visit_consumer", "guatiao_visit_consumer");
}

/// Compiles `tests/c_consumer/<source>.c` against the committed headers,
/// links both libraries, runs it, and checks it reported success.
fn compile_and_run(source: &str, exe: &str) {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let source = manifest.join(format!("tests/c_consumer/{source}.c"));
    assert!(
        source.exists(),
        "the C source is missing: {}",
        source.display()
    );

    let Some(cc) = c_compiler::find() else {
        println!(
            "skipped: no C compiler found (tried clang, the default LLVM install path, cc and gcc)."
        );
        return;
    };
    // Two libraries: the value model's and this crate's. The header
    // includes `guatiao.h`, so both include directories are needed too.
    let (Some((dir, ours)), Some((_, core))) = (
        shared_library("guatiao_serde", SERDE_EXPORTS),
        shared_library("guatiao", &[]),
    ) else {
        println!(
            "skipped: no shared library beside this test binary exports what the C program \
             calls. `cargo test` does not build a cdylib for the package under test; \
             run `cargo build --workspace --all-features` first."
        );
        return;
    };

    let out = dir.join(if cfg!(windows) {
        format!("{exe}.exe")
    } else {
        exe.to_string()
    });

    let mut compile = c_compiler::command(&cc);
    if cfg!(feature = "exact-numbers") {
        // What the library under test was built with: the C program checks
        // that a number keeps its spelling only when it was.
        compile.arg("-DEXACT_NUMBERS");
    }
    compile
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror"])
        // The TOML and YAML declarations are guarded, because a library
        // built without those features does not export them. This test
        // runs only with all three on (see the `cfg` at the top), so it
        // says so the way any consumer would.
        .args(["-DGUATIAO_SERDE_TOML", "-DGUATIAO_SERDE_YAML"])
        .arg("-I")
        .arg(manifest.join("include"))
        .arg("-I")
        .arg(manifest.join("../guatiao/include"))
        .arg("-o")
        .arg(&out)
        .arg(&source);
    if cfg!(windows) {
        compile
            .arg(ours.with_extension("dll.lib"))
            .arg(core.with_extension("dll.lib"));
    } else {
        compile
            .arg(format!("-L{}", dir.display()))
            .arg("-lguatiao_serde")
            .arg("-lguatiao")
            .arg("-Wl,-rpath,$ORIGIN");
    }

    let compiled = compile.output().expect("the compiler runs");
    assert!(
        compiled.status.success(),
        "the C consumer did not compile or link.\nIf the compile succeeded and \
         the LINK failed, a symbol is missing from the artifact — which is the \
         thing this test exists to catch.\nstderr:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );

    let run = Command::new(&out)
        .current_dir(&dir)
        .output()
        .expect("the consumer was just built");
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "the C consumer failed its own checks.\nstdout:\n{stdout}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        stdout.contains("all checks passed"),
        "the consumer exited 0 without reporting success.\nstdout:\n{stdout}"
    );
    println!("{}", stdout.trim());
}

/// The name search wants every name, not some.
#[test]
fn the_name_search_wants_every_name() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("name_search");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("exports.bin");
    std::fs::write(&file, b"\0guatiao_json_emit\0guatiao_toml_emit\0").unwrap();
    assert!(artifacts::file_holds_all(&file, &["guatiao_json_emit"]));
    assert!(artifacts::file_holds_all(
        &file,
        &["guatiao_json_emit", "guatiao_toml_emit"]
    ));
    assert!(!artifacts::file_holds_all(
        &file,
        &["guatiao_json_emit", "guatiao_yaml_emit"]
    ));
}
