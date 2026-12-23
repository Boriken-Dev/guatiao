// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Hosts in Rust and in C of `record_kind`, over its libraries in Rust
//! (`record_words`) and in C (`record_kind/c/record_words.c`): the words of
//! a text arrive as spans the library owns, outlive the object that wrote
//! them, and go back through the library's own table from another thread.
//! From the first span on, the library refuses to unload; the host's word
//! (`unload_unchecked`) is what unloads it.

use std::path::{Path, PathBuf};
use std::process::Command;

use guatiao::Status;
use guatiao::library::{Registry, UnloadError};
use record_kind::{Span, Spans, Splitter};

#[path = "../../../testing/artifacts.rs"]
mod artifacts;
#[path = "../../../crates/guatiao/tests/support/c_compiler.rs"]
mod c_compiler;

/// A library under test: its file, its library key, its provider's key.
struct Library {
    file: PathBuf,
    key: &'static str,
    provider: &'static str,
}

fn rust_library() -> Library {
    Library {
        file: artifacts::library("record_words")
            .expect("record_words is a dev-dependency, built beside this test"),
        key: "record_words",
        provider: "record_words_words",
    }
}

/// The C library, compiled from its source against the committed headers
/// into a file named for `test`, or `None` with no C compiler. A file of
/// its own per test: a library through which records crossed stays mapped
/// for the life of the process, and its file cannot be written again.
fn c_library(test: &str) -> Option<Library> {
    let Some(cc) = c_compiler::find() else {
        println!("skipped: no C compiler found (tried clang, the LLVM install path, cc, gcc)");
        return None;
    };
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "{}record_words_c_{test}{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    ));
    let mut compile = c_compiler::command(&cc);
    compile.args(["-shared", "-std=c11", "-Wall", "-Wextra", "-Werror"]);
    if !cfg!(windows) {
        compile.arg("-fPIC");
    }
    let compiled = compile
        .args(includes())
        .arg("-o")
        .arg(&out)
        .arg(kind_dir().join("c/record_words.c"))
        .output()
        .expect("the compiler answered --version");
    assert!(
        compiled.status.success(),
        "the C library did not compile:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    Some(Library {
        file: out,
        key: "record_words_c",
        provider: "c_words",
    })
}

fn kind_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../record_kind")
}

/// `-I` for guatiao's header and the kind's.
fn includes() -> Vec<std::ffi::OsString> {
    let guatiao = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/guatiao/include");
    let mut args = Vec::new();
    for dir in [guatiao, kind_dir().join("include")] {
        args.push("-I".into());
        args.push(dir.into_os_string());
    }
    args
}

/// The words, out of `spans`, `size` at a time.
fn words(spans: &mut guatiao::library::Object<dyn Spans>, size: usize) -> Vec<Span> {
    let mut all = Vec::new();
    loop {
        let mut batch: Vec<Span> = (0..size).map(|_| Span::default()).collect();
        let n = spans
            .next(&mut batch)
            .expect("a fallible slot that does not fail");
        if n == 0 {
            return all;
        }
        all.extend(batch.drain(..n as usize));
    }
}

fn text(span: &Span) -> &str {
    core::str::from_utf8(span.bytes()).expect("a word of the text")
}

/// How many spans `library` has taken back.
fn released(registry: &Registry, library: &Library) -> u64 {
    let offer = registry
        .offer::<dyn Splitter>(library.provider)
        .expect("filed under its key")
        .expect("the table validates");
    offer
        .default_instance()
        .expect("its ctx is its instance")
        .released()
}

fn a_rust_host_takes_spans_from(library: &Library) {
    let mut registry = Registry::new("record-host", env!("CARGO_PKG_VERSION"));
    let loaded = registry.load_file(&library.file).expect("the file loads");
    assert_eq!(
        loaded.loaded().expect("its entry accepted this host").id,
        library.key
    );
    let before = released(&registry, library);

    let offer = registry
        .offer::<dyn Splitter>(library.provider)
        .expect("filed under its key")
        .expect("the table validates");
    let splitter = offer.default_instance().expect("its ctx is its instance");
    let mut object = splitter.split(" one two  three four five ").expect("split");

    // A slot holding a span is released by the next write over it.
    let mut held = [Span::default(), Span::default()];
    assert_eq!(object.next(&mut held).expect("next"), 2);
    assert_eq!([text(&held[0]), text(&held[1])], ["one", "two"]);
    assert_eq!(object.next(&mut held).expect("next"), 2);
    assert_eq!([text(&held[0]), text(&held[1])], ["three", "four"]);
    assert_eq!(splitter.released() - before, 2, "one and two went back");
    let mut spans = words(&mut object, 3);
    spans.extend(held);
    assert_eq!(
        spans.iter().map(text).collect::<Vec<_>>(),
        ["five", "three", "four"]
    );

    // The object and every handle go; the spans are still out.
    drop(object);
    drop(offer);
    let refused = registry.unload(library.key).expect_err("spans are out");
    assert!(
        matches!(
            refused,
            UnloadError::Refused {
                status: Status::GUATIAO_ERR_BUSY,
                ..
            }
        ),
        "{refused:?}"
    );

    // Released on another thread, through the library's own code.
    std::thread::spawn(move || drop(spans))
        .join()
        .expect("released");
    assert_eq!(released(&registry, library) - before, 5);

    // Records crossed: busy for good, until the host gives its word.
    let refused = registry.unload(library.key).expect_err("records crossed");
    assert!(
        matches!(
            refused,
            UnloadError::Refused {
                status: Status::GUATIAO_ERR_BUSY,
                ..
            }
        ),
        "{refused:?}"
    );
    // Retired, it is not collected either: the same image, through a
    // registry of its own, which leaves it mapped.
    let mut other = Registry::new("record-host-other", env!("CARGO_PKG_VERSION"));
    other
        .load_file(&library.file)
        .expect("the file loads again");
    other.retire(library.key).expect("retired");
    assert_eq!(other.collect(), Vec::<String>::new(), "records crossed");
    drop(other);
    // SAFETY: every span went back, the object is destroyed and no
    // handle taken from the library is held; it runs no thread.
    unsafe { registry.unload_unchecked(library.key) }.expect("the host's word");
    assert!(registry.loaded().is_empty());
}

#[test]
fn a_rust_host_takes_spans_from_a_rust_library() {
    a_rust_host_takes_spans_from(&rust_library());
}

#[test]
fn a_rust_host_takes_spans_from_a_c_library() {
    if let Some(library) = c_library("rust_host") {
        a_rust_host_takes_spans_from(&library);
    }
}

/// Builds `c/host.c` beside guatiao's shared library, which it links.
fn c_host(cc: &Path) -> Option<(PathBuf, PathBuf)> {
    let Some(dll) = artifacts::library_exporting(
        "guatiao",
        &["guatiao_registry_new", "guatiao_registry_load_file"],
    ) else {
        println!(
            "skipped: no guatiao shared library with the registry beside this test; \
             `cargo build -p guatiao --features load` builds one"
        );
        return None;
    };
    let dir = dll.parent().expect("a file in a directory").to_path_buf();
    let out = dir.join(format!("record_host_c{}", std::env::consts::EXE_SUFFIX));
    let mut compile = c_compiler::command(cc);
    compile
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror"])
        .args(includes())
        .arg("-o")
        .arg(&out)
        .arg(kind_dir().join("c/host.c"));
    if cfg!(windows) {
        compile.arg(dll.with_extension("dll.lib"));
    } else {
        compile.arg(format!("-L{}", dir.display())).args([
            "-lguatiao",
            "-lpthread",
            "-Wl,-rpath,$ORIGIN",
        ]);
    }
    let compiled = compile.output().expect("the compiler runs");
    assert!(
        compiled.status.success(),
        "the C host did not compile or link:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    Some((out, dir))
}

fn a_c_host_takes_spans_from(host: &Path, dir: &Path, library: &Library) {
    let run = Command::new(host)
        .arg(&library.file)
        .arg(library.key)
        .arg(library.provider)
        .current_dir(dir)
        .output()
        .expect("the host was just built");
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success() && stdout.contains("all checks passed"),
        "the C host failed over {}:\n{stdout}\n{}",
        library.file.display(),
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn a_c_host_takes_spans_from_a_rust_library_and_a_c_one() {
    let Some(cc) = c_compiler::find() else {
        println!("skipped: no C compiler found (tried clang, the LLVM install path, cc, gcc)");
        return;
    };
    let Some((host, dir)) = c_host(&cc) else {
        return;
    };
    a_c_host_takes_spans_from(&host, &dir, &rust_library());
    let c = c_library("c_host").expect("a compiler was found");
    a_c_host_takes_spans_from(&host, &dir, &c);
}
