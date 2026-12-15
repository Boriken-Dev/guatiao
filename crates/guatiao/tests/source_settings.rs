// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A source file's declared settings: read as data before the file is
//! mapped, checked against the configuration it is added with, and
//! reported where they differ from their defaults.
//!
//! `tests/c_consumer/source_probe.c` serves nothing and appends a line to a
//! marker file when its initialiser runs and when its entry point runs, so
//! each test can tell how far the file's code went.

#![cfg(all(feature = "provider", feature = "load"))]

extern crate alloc;

use std::path::{Path, PathBuf};

#[path = "support/c_compiler.rs"]
mod c_compiler;

use guatiao::library::{Registry, SourceError};
use guatiao::value::convert::TryAsRef;
use guatiao::{List, Map, Value};

/// What a probe file is built with.
struct Probe {
    /// The settings declaration's bytes; `None` declares no settings.
    settings: Option<Vec<u8>>,
    /// Whether it declares `source=`.
    source: bool,
}

impl Probe {
    fn with(settings: &str) -> Probe {
        Probe {
            settings: Some(settings.as_bytes().to_vec()),
            source: true,
        }
    }
}

/// `bytes` as a C string literal.
fn c_literal(bytes: &[u8]) -> String {
    let mut out = String::from("\"");
    for &b in bytes {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7e => out.push(b as char),
            _ => out.push_str(&format!("\\x{b:02x}\"\"")),
        }
    }
    out.push('"');
    out
}

/// Builds the probe as `name` and answers it with its marker file.
fn build(cc: &Path, name: &str, probe: &Probe) -> (PathBuf, PathBuf) {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("source-settings")
        .join(name);
    std::fs::create_dir_all(&dir).expect("a directory for the probe");
    let out = dir.join(format!(
        "{}{name}{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    ));
    let marker = dir.join("marks.txt");
    let _ = std::fs::remove_file(&marker);
    let mut command = c_compiler::command(cc);
    command.args(["-shared", "-std=c11", "-Wall", "-Wextra", "-Werror"]);
    if !cfg!(windows) {
        command.arg("-fPIC");
    }
    command.arg(format!(
        "-DMARKER_FILE=\"{}\"",
        marker.to_string_lossy().replace('\\', "/")
    ));
    if let Some(text) = &probe.settings {
        let header = dir.join("settings.h");
        std::fs::write(
            &header,
            format!("#define SETTINGS_TEXT {}\n", c_literal(text)),
        )
        .expect("the settings header");
        command.arg(format!(
            "-DSETTINGS_HEADER=\"{}\"",
            header.to_string_lossy().replace('\\', "/")
        ));
    }
    if !probe.source {
        command.arg("-DNOT_A_SOURCE");
    }
    let compiled = command
        .arg("-I")
        .arg(manifest.join("include"))
        .arg("-o")
        .arg(&out)
        .arg(manifest.join("tests/c_consumer/source_probe.c"))
        .output()
        .expect("the compiler answered --version, so it should run");
    assert!(
        compiled.status.success(),
        "source_probe.c did not compile.\nstderr:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    (out, marker)
}

/// The marks the file's code left, in order.
fn marks(marker: &Path) -> Vec<String> {
    std::fs::read_to_string(marker)
        .map(|t| t.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

const SCHEMA: &str = r#"{"type":"object","properties":{
    "n":{"type":"integer","minimum":1},
    "quick":{"type":"boolean","default":false,"description":"The probe skips its checks."},
    "secret":{"type":"string","x-sensitive":true,"writeOnly":true}
  },"additionalProperties":false}"#;

fn config(entries: &[(&str, Value)]) -> Map {
    let mut map = Map::new();
    for (k, v) in entries {
        map.set(k, v.clone());
    }
    map
}

fn property_names(schema: &Value) -> Vec<String> {
    let root: &Map = TryAsRef::try_as_ref(schema).expect("a schema object");
    let properties: &Map = root
        .get("properties")
        .and_then(TryAsRef::try_as_ref)
        .expect("properties");
    properties.iter().map(|e| e.key().to_string()).collect()
}

macro_rules! compiler {
    () => {
        match c_compiler::find() {
            Some(cc) => cc,
            None => {
                println!("skipped: no C compiler found");
                return;
            }
        }
    };
}

#[test]
fn the_declared_schema_is_read_as_data_and_carries_the_registrys_import_dirs() {
    let cc = compiler!();
    let (path, marker) = build(&cc, "probe_read", &Probe::with(SCHEMA));
    let registry = Registry::new("source-settings", "1.0");
    let schema = registry.source_file_settings(&path).expect("declared");
    assert_eq!(
        property_names(&schema),
        ["n", "quick", "secret", "import_dirs"]
    );
    assert!(marks(&marker).is_empty(), "nothing of the file ran");
}

#[test]
fn a_configuration_that_does_not_fit_is_refused_before_the_file_is_mapped() {
    let cc = compiler!();
    let (path, marker) = build(&cc, "probe_refuse", &Probe::with(SCHEMA));
    let mut registry = Registry::new("source-settings", "1.0");

    let wrong_type = registry
        .add_source_file(&path, &config(&[("n", Value::from("many"))]))
        .expect_err("a text for an integer");
    assert!(
        matches!(&wrong_type, SourceError::Invalid { error, .. } if error.to_string().contains("'n'")),
        "{wrong_type:?}"
    );
    assert_eq!(wrong_type.status(), guatiao::Status::GUATIAO_ERR_BAD_VALUE);
    let unknown = registry
        .add_source_file(&path, &config(&[("m", Value::from(1))]))
        .expect_err("a key it does not declare");
    assert!(
        matches!(&unknown, SourceError::Invalid { error, .. } if error.to_string().contains("'m'")),
        "{unknown:?}"
    );
    assert!(marks(&marker).is_empty(), "a refusal maps nothing");

    // `import_dirs` is the registry's: not the schema's to know, and not
    // refused as an unknown key.
    let mut dirs = List::new();
    dirs.push("beside");
    let name = registry
        .add_source_file(
            &path,
            &config(&[("n", Value::from(2)), ("import_dirs", Value::from(dirs))]),
        )
        .expect("it fits");
    assert_eq!(registry.sources(), [name]);
    assert_eq!(marks(&marker), ["mapped", "entered"]);
}

#[test]
fn a_malformed_import_dirs_is_still_a_config_error() {
    let cc = compiler!();
    let (path, marker) = build(&cc, "probe_dirs", &Probe::with(SCHEMA));
    let mut registry = Registry::new("source-settings", "1.0");
    let refused = registry
        .add_source_file(&path, &config(&[("import_dirs", Value::from("x"))]))
        .expect_err("not a list");
    assert!(matches!(refused, SourceError::Config { .. }), "{refused:?}");
    assert!(marks(&marker).is_empty());
}

#[test]
fn a_declaration_that_cannot_be_used_is_refused_with_nothing_mapped() {
    let cc = compiler!();
    let registry_with = || Registry::new("source-settings", "1.0");
    let at_cap = format!(r#"{{"description":"{}"}}"#, "a".repeat(64 * 1024 - 18));
    assert_eq!(at_cap.len(), 64 * 1024);
    let past_cap = format!(r#"{{"description":"{}"}}"#, "a".repeat(64 * 1024 - 17));
    let cases: [(&str, Vec<u8>, Option<&str>); 6] = [
        ("probe_not_json", b"not json".to_vec(), Some("not JSON")),
        (
            "probe_not_object",
            b"[1]".to_vec(),
            Some("not a JSON Schema"),
        ),
        (
            "probe_not_utf8",
            b"{\"a\":\"\xff\"}".to_vec(),
            Some("not UTF-8"),
        ),
        (
            "probe_import_dirs",
            br#"{"properties":{"import_dirs":{"type":"array"}}}"#.to_vec(),
            Some("import_dirs"),
        ),
        ("probe_at_cap", at_cap.into_bytes(), None),
        (
            "probe_past_cap",
            past_cap.into_bytes(),
            Some("not terminated"),
        ),
    ];
    for (name, text, why) in cases {
        let probe = Probe {
            settings: Some(text),
            source: true,
        };
        let (path, marker) = build(&cc, name, &probe);
        let mut registry = registry_with();
        let read = registry.source_file_settings(&path);
        let added = registry.add_source_file(&path, &Map::new());
        match why {
            Some(why) => {
                for refused in [read.map(drop), added.map(drop)] {
                    assert!(
                        matches!(&refused, Err(SourceError::Settings { why: w, .. }) if w.contains(why)),
                        "{name}: {refused:?}"
                    );
                }
                assert!(marks(&marker).is_empty(), "{name}: nothing of it ran");
            }
            None => {
                // The cap itself is not a refusal.
                assert!(read.is_ok(), "{name}: {read:?}");
                assert!(added.is_ok(), "{name}: {added:?}");
            }
        }
    }
}

#[test]
fn a_file_that_declares_no_settings_is_refused_with_nothing_mapped() {
    let cc = compiler!();
    let (path, marker) = build(
        &cc,
        "probe_none",
        &Probe {
            settings: None,
            source: true,
        },
    );
    let mut registry = Registry::new("source-settings", "1.0");
    let read = registry.source_file_settings(&path);
    let added = registry.add_source_file(&path, &Map::new());
    for refused in [read.map(drop), added.map(drop)] {
        match refused {
            Err(e @ SourceError::Settings { .. }) => {
                assert!(e.to_string().contains("declares no settings"), "{e}");
                assert_eq!(e.status(), guatiao::Status::GUATIAO_ERR_BAD_VALUE);
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }
    assert!(marks(&marker).is_empty(), "nothing of it ran");
}

#[test]
fn a_file_that_is_no_source_has_no_settings_to_read() {
    let cc = compiler!();
    let (path, _) = build(
        &cc,
        "probe_not_source",
        &Probe {
            settings: Some(SCHEMA.as_bytes().to_vec()),
            source: false,
        },
    );
    let registry = Registry::new("source-settings", "1.0");
    let refused = registry
        .source_file_settings(&path)
        .expect_err("no source=");
    assert!(
        matches!(refused, SourceError::NotASource { .. }),
        "{refused:?}"
    );
    let missing = registry
        .source_file_settings(&path.with_file_name("nowhere"))
        .expect_err("no such file");
    assert!(matches!(missing, SourceError::Open { .. }), "{missing:?}");
}

#[test]
fn adding_a_library_that_is_no_source_says_so_not_that_it_lacks_settings() {
    let cc = compiler!();
    let (path, _) = build(
        &cc,
        "probe_plain_library",
        &Probe {
            settings: None,
            source: false,
        },
    );
    let mut registry = Registry::new("source-settings", "1.0");
    let refused = registry
        .add_source_file(&path, &Map::new())
        .expect_err("no source=");
    assert!(
        matches!(refused, SourceError::NotASource { .. }),
        "{refused:?}"
    );
    assert_eq!(refused.status(), guatiao::Status::GUATIAO_ERR_WRONG_KIND);
}

#[test]
fn a_setting_given_at_other_than_its_default_is_told_once_with_the_first_refresh() {
    let cc = compiler!();
    let (path, _) = build(&cc, "probe_differs", &Probe::with(SCHEMA));
    let mut registry = Registry::new("source-settings", "1.0");
    let name = registry
        .add_source_file(
            &path,
            &config(&[
                ("quick", Value::from(true)),
                ("secret", Value::from("hunter2")),
            ]),
        )
        .expect("it fits");

    let first = registry.refresh();
    let told: Vec<(&str, &str, &str)> = first
        .notes
        .iter()
        .map(|(source, note)| (source.as_str(), note.subject(), note.text()))
        .collect();
    assert_eq!(
        told,
        [
            (name.as_str(), "quick", "quick = true (default: false)"),
            (
                name.as_str(),
                "secret",
                "secret = \"[secret]\" (no default)"
            ),
        ]
    );
    let detail = first.notes[0].1.detail();
    let text = |key: &str| -> String {
        let value: &guatiao::Text =
            TryAsRef::try_as_ref(detail.get(key).expect("keyed")).expect("text");
        value.to_string()
    };
    assert_eq!(text("setting"), "quick");
    assert_eq!(text("value"), "true");
    assert_eq!(text("default"), "false");
    let secret = &first.notes[1].1;
    assert!(secret.detail().get("default").is_none());
    assert!(
        !secret.text().contains("hunter2"),
        "a secret is never shown"
    );
    assert!(registry.refresh().notes.is_empty(), "told once");

    // The defaults, given or not, say nothing.
    let (other, _) = build(&cc, "probe_defaults", &Probe::with(SCHEMA));
    registry
        .add_source_file(&other, &config(&[("quick", Value::from(false))]))
        .expect("it fits");
    assert!(registry.refresh().notes.is_empty());
}

/// Under the registry's check the settings come from the bytes the check
/// was shown, and a refused configuration still maps nothing.
#[cfg(any(windows, target_os = "linux"))]
#[test]
fn under_a_check_the_settings_are_read_from_the_checked_bytes() {
    use alloc::sync::Arc;
    use core::sync::atomic::{AtomicUsize, Ordering};
    use guatiao::library::{Placement, Verify};

    let cc = compiler!();
    let (path, marker) = build(&cc, "probe_verified", &Probe::with(SCHEMA));
    let seen = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&seen);
    let mut registry = Registry::new("source-settings", "1.0");
    registry
        .set_verify(Some(Verify::new(Placement::Held, move |_| {
            counted.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })))
        .expect("offered on Windows and Linux");

    let schema = registry.source_file_settings(&path).expect("declared");
    assert_eq!(
        property_names(&schema),
        ["n", "quick", "secret", "import_dirs"]
    );
    assert_eq!(seen.load(Ordering::SeqCst), 1);

    let refused = registry
        .add_source_file(&path, &config(&[("n", Value::from(0))]))
        .expect_err("below the minimum");
    assert!(
        matches!(refused, SourceError::Invalid { .. }),
        "{refused:?}"
    );
    assert!(marks(&marker).is_empty(), "nothing was mapped");
    registry
        .add_source_file(&path, &config(&[("n", Value::from(1))]))
        .expect("it fits");
    assert_eq!(marks(&marker), ["mapped", "entered"]);

    let mut refusing = Registry::new("source-settings", "1.0");
    refusing
        .set_verify(Some(Verify::new(Placement::Held, |_| {
            Err("not this one".to_string())
        })))
        .expect("offered on Windows and Linux");
    let denied = refusing.source_file_settings(&path).expect_err("refused");
    assert!(
        matches!(denied, SourceError::CheckRefused { .. }),
        "{denied:?}"
    );
}
