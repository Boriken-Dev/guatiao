// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A source written in Rust and exported with `guatiao::source!`
//! (`examples/source_library`), added by file from a Rust host and from a
//! host written in C.

#![cfg(all(feature = "provider", feature = "load"))]

use std::path::PathBuf;
use std::process::Command;

#[path = "support/c_compiler.rs"]
mod c_compiler;

use greeter_kind::Greeter;
use guatiao::library::{Registry, SourceError};
use guatiao::value::convert::TryAsRef;
use guatiao::{Map, Status};

#[path = "../../../testing/artifacts.rs"]
mod artifacts;

/// A library built beside this test binary, as a dev-dependency.
fn beside(base: &str) -> Option<(PathBuf, PathBuf)> {
    let path = artifacts::library(base)?;
    Some((path.parent()?.to_path_buf(), path))
}

fn config(greetings: &[(&str, &str)]) -> Map {
    let mut words = Map::new();
    for (id, word) in greetings {
        words.set(id, *word);
    }
    let mut config = Map::new();
    config.set("greetings", words);
    config
}

#[test]
fn a_rust_host_adds_a_source_written_in_rust() {
    let (dir, source) = beside("source_library").expect("built as a dev-dependency");
    let mut scanner = Registry::new("scanner", "1.0");
    let report = guatiao::library::scan_dir(&mut scanner, &dir).expect("a readable directory");
    assert!(
        report.skipped.iter().any(|(path, why)| path == &source
            && matches!(why, guatiao::library::Skipped::Source { serves } if serves == "greeters")),
        "a scan names it a source and never loads it: {report:?}"
    );

    let mut registry = Registry::new("rust-host", "1.0");
    registry
        .add_source_file(&source, &config(&[("hi", "hello"), ("yo", "hey")]))
        .expect("the source starts");
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let mut ids: Vec<&str> = changed.loaded.iter().map(|s| s.id.as_str()).collect();
    ids.sort();
    assert_eq!(ids, ["hi", "yo"]);

    let greeter = registry
        .offer::<dyn Greeter>("yo_greeter")
        .expect("served")
        .expect("as the trait")
        .shared()
        .expect("an instance");
    let answer = greeter.greet("bo").expect("greeted");
    assert_eq!(
        answer.get("greeting").and_then(TryAsRef::<str>::try_as_ref),
        Some("hey, bo")
    );
    assert_eq!(greeter.greet("").unwrap_err().message(), "nobody to greet");
    drop(greeter);

    // Retired, then closed once nothing holds it: the parts go back.
    registry.retire("hi").expect("served");
    registry.collect();
    assert!(registry.provider("hi_greeter").is_none());
    assert!(
        registry.refresh().is_empty(),
        "nothing changed on the shelf"
    );
}

/// Its notes cross the `source!` glue's table: told by the first refresh,
/// with their detail, and not again while they stay.
#[test]
fn a_source_written_in_rust_tells_its_note_once() {
    let (_, source) = beside("source_library").expect("built as a dev-dependency");
    let mut registry = Registry::new("rust-host", "1.0");
    let mut noting = config(&[("hi", "hello")]);
    noting.set("note", "the shelf is dusty, says Rust");
    let name = registry
        .add_source_file(&source, &noting)
        .expect("the source starts");
    let first = registry.refresh();
    // The settings given come first (`greetings`, `note`), then the
    // source's own.
    assert_eq!(first.notes.len(), 3, "{first:?}");
    assert_eq!(first.notes[1].1.subject(), "note");
    assert_eq!(
        first.notes[1].1.text(),
        "note = \"the shelf is dusty, says Rust\" (no default)"
    );
    let (from, note) = &first.notes[2];
    assert_eq!(from, &name);
    assert_eq!(
        (note.subject(), note.text()),
        ("", "the shelf is dusty, says Rust")
    );
    let mut detail = Map::new();
    detail.set("said", "by Rust");
    assert_eq!(note.detail(), &detail);
    assert!(registry.refresh().notes.is_empty(), "told once");
}

/// A source that cannot list, or cannot tell its notes, says why through
/// the table: the registry's refusal carries its words, not a status alone.
#[test]
fn a_source_failing_to_list_or_to_tell_its_notes_says_why() {
    let (_, source) = beside("source_library").expect("built as a dev-dependency");
    let mut listing = config(&[("hi", "hello")]);
    listing.set("fail_list", "the shelf is locked, says Rust");
    let mut noting = config(&[("hi", "hello")]);
    noting.set("fail_notes", "no notes today, says Rust");
    for (config, words) in [
        (listing, "the shelf is locked, says Rust"),
        (noting, "no notes today, says Rust"),
    ] {
        let mut registry = Registry::new("rust-host", "1.0");
        registry
            .add_source_file(&source, &config)
            .expect("the source starts");
        let changed = registry.refresh();
        assert!(
            changed.refused.iter().any(|r| r.reason.contains(words)),
            "{words}: {changed:?}"
        );
    }
}

/// The settings the source declares are read from the file as data and a
/// configuration that does not fit is refused by them, with nothing of the
/// file's code run.
#[test]
fn the_declared_settings_refuse_a_configuration_before_the_source_sees_it() {
    let (_, source) = beside("source_library").expect("built as a dev-dependency");
    let mut registry = Registry::new("rust-host", "1.0");

    let schema = registry.source_file_settings(&source).expect("declared");
    let root: &Map = TryAsRef::try_as_ref(&schema).expect("a schema object");
    let properties: &Map = root
        .get("properties")
        .and_then(TryAsRef::try_as_ref)
        .expect("properties");
    let keys: Vec<&str> = properties.iter().map(|e| e.key()).collect();
    assert_eq!(
        keys,
        [
            "greetings",
            "note",
            "fail_list",
            "fail_notes",
            "import_dirs"
        ]
    );

    let missing = registry.add_source_file(&source, &Map::new()).unwrap_err();
    assert!(
        matches!(&missing, SourceError::Invalid { error, .. } if error.to_string().contains("greetings")),
        "{missing:?}"
    );
    assert_eq!(missing.status(), Status::GUATIAO_ERR_BAD_VALUE);

    let mut empty_words = config(&[("hi", "hello")]);
    empty_words.set("note", "");
    let refused = registry.add_source_file(&source, &empty_words).unwrap_err();
    assert!(
        matches!(&refused, SourceError::Invalid { error, .. } if error.to_string().contains("note")),
        "{refused:?}"
    );

    let mut unknown = config(&[("hi", "hello")]);
    unknown.set("loud", true);
    let refused = registry.add_source_file(&source, &unknown).unwrap_err();
    assert!(
        matches!(&refused, SourceError::Invalid { error, .. } if error.to_string().contains("loud")),
        "{refused:?}"
    );
}

#[test]
fn a_c_host_adds_a_source_written_in_rust() {
    let Some(cc) = c_compiler::find() else {
        println!("skipped: no C compiler found");
        return;
    };
    let Some(core) = artifacts::library_exporting(
        "guatiao",
        &[
            "guatiao_registry_new",
            "guatiao_registry_add_source_file",
            "guatiao_registry_refresh",
            "guatiao_registry_provider_table",
        ],
    ) else {
        println!("skipped: no guatiao shared library beside this test binary has the registry");
        return;
    };
    let dir = core.parent().expect("in a directory").to_path_buf();
    let (_, source) = beside("source_library").expect("built as a dev-dependency");
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let out = dir.join(if cfg!(windows) {
        "guatiao_source_host.exe"
    } else {
        "guatiao_source_host"
    });
    let mut compile = c_compiler::command(&cc);
    compile
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror"])
        .arg("-I")
        .arg(manifest.join("include"))
        .arg("-I")
        .arg(manifest.join("../../examples/greeter_kind/include"))
        .arg("-o")
        .arg(&out)
        .arg(manifest.join("tests/c_consumer/source_host.c"));
    if cfg!(windows) {
        compile.arg(core.with_extension("dll.lib"));
    } else {
        compile
            .arg(format!("-L{}", dir.display()))
            .arg("-lguatiao")
            .arg("-Wl,-rpath,$ORIGIN");
    }
    let compiled = compile.output().expect("the compiler runs");
    assert!(
        compiled.status.success(),
        "the C host did not build:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out)
        .arg(&source)
        .current_dir(&dir)
        .output()
        .expect("the host was just built");
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success() && stdout.contains("all checks passed"),
        "stdout:\n{stdout}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
}
