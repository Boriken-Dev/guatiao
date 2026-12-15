// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A source written in C, added by file and refreshed while the host runs.
//!
//! `tests/c_consumer/source_in_c.c` fills a `guatiao_source_info`, exports
//! `guatiao_source` and declares itself a source, and links nothing. This
//! compiles it, adds it to a registry -- from Rust and through the C
//! surface -- and drives its shelf through every change a source can make,
//! counting each open and close on the C side.

#![cfg(all(feature = "provider", feature = "load"))]

use std::path::{Path, PathBuf};

#[path = "support/c_compiler.rs"]
mod c_compiler;

use greeter_kind::Counter;
use guatiao::library::{Registry, ScanRules, Skipped, SourceError};
use guatiao::{Map, Value};

/// Builds the C source into a directory of its own, as `name`: each test
/// maps its own copy, whose statics are its own shelf.
fn build_shelf(cc: &Path, name: &str) -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("c-source");
    std::fs::create_dir_all(&dir).expect("a directory for the shelf");
    let out = dir.join(format!(
        "{}{name}{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    ));
    let compile = c_compiler::command(cc)
        .args(["-shared", "-std=c11", "-Wall", "-Wextra", "-Werror"])
        .args(if cfg!(windows) {
            &[][..]
        } else {
            &["-fPIC"][..]
        })
        .arg("-I")
        .arg(manifest.join("include"))
        .arg("-o")
        .arg(&out)
        .arg(manifest.join("tests/c_consumer/source_in_c.c"))
        .output()
        .expect("the compiler answered --version, so it should run");
    assert!(
        compile.status.success(),
        "the C source did not compile against the header.\nstderr:\n{}",
        String::from_utf8_lossy(&compile.stderr)
    );
    out
}

/// The shelf's controls, from the same image the registry mapped.
struct Shelf {
    image: libloading::Library,
}

impl Shelf {
    fn call(&self, name: &[u8], i: i32) {
        // SAFETY: the signature `source_in_c.c` declares.
        let f: libloading::Symbol<unsafe extern "C" fn(i32)> =
            unsafe { self.image.get(name) }.expect("exported");
        // SAFETY: an index into the shelf.
        unsafe { f(i) }
    }
    fn count(&self, name: &[u8], i: i32) -> i32 {
        // SAFETY: the signature `source_in_c.c` declares.
        let f: libloading::Symbol<unsafe extern "C" fn(i32) -> i32> =
            unsafe { self.image.get(name) }.expect("exported");
        // SAFETY: an index into the shelf.
        unsafe { f(i) }
    }
    fn refuse(&self, refuse: bool) {
        // SAFETY: the signature `source_in_c.c` declares.
        let f: libloading::Symbol<unsafe extern "C" fn(bool)> =
            unsafe { self.image.get(b"shelf_refuse\0") }.expect("exported");
        // SAFETY: a flag.
        unsafe { f(refuse) }
    }
    /// Makes `list` (1) or `notes` (2) fail with words, or neither (0).
    fn break_with(&self, which: i32) {
        self.call(b"shelf_break\0", which);
    }
    fn opened(&self, i: i32) -> i32 {
        self.count(b"shelf_opened\0", i)
    }
    fn closed(&self, i: i32) -> i32 {
        self.count(b"shelf_closed\0", i)
    }
}

fn config(ids: &[&str]) -> Map {
    let mut list = guatiao::List::new();
    for id in ids {
        list.push(*id);
    }
    let mut map = Map::new();
    map.set("ids", list);
    map
}

#[test]
fn a_source_written_in_c_serves_libraries_that_come_and_go() {
    let Some(cc) = c_compiler::find() else {
        println!("skipped: no C compiler found; this is the test that proves a source is a C ABI");
        return;
    };
    let path = build_shelf(&cc, "c_shelf");
    // SAFETY: the file the compiler just wrote; the registry maps the same
    // image, so these controls change what it reads.
    let shelf = Shelf {
        image: unsafe { libloading::Library::new(&path) }.expect("it loads"),
    };

    let mut registry = Registry::new("c-source-tests", "1.0");

    // A scan reports the file as a source and never loads it.
    let scanned = guatiao::library::scan_dir_rules(
        &mut registry,
        path.parent().unwrap(),
        guatiao::library::Order::Ascending,
        &ScanRules::default(),
    )
    .expect("a readable directory");
    assert!(scanned.loaded.is_empty());
    assert_eq!(
        scanned.skipped[0].1,
        Skipped::Source {
            serves: "c-shelf".into()
        }
    );

    // A configuration its declared settings refuse, before it is mapped.
    let refused = registry
        .add_source_file(&path, &Map::new())
        .expect_err("no ids");
    assert!(
        matches!(&refused, SourceError::Invalid { error, .. } if error.to_string().contains("ids")),
        "{refused:?}"
    );

    let name = registry
        .add_source_file(&path, &config(&["shelf_a", "shelf_b"]))
        .expect("the shelf configures");
    assert!(matches!(
        registry.add_source_file(&path, &config(&["shelf_a"])),
        Err(SourceError::Duplicate { .. })
    ));

    // 1. What is on the shelf loads, and is called as the Rust trait.
    let first = registry.refresh();
    let loaded: Vec<&str> = first.loaded.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(loaded, ["shelf_a", "shelf_b"]);
    assert_eq!(first.loaded[0].source, name);
    let counter = registry
        .offer::<dyn Counter>("shelf_a_counter")
        .expect("filed under its id")
        .expect("a counter table");
    let held = counter.default_instance().expect("its ctx is its instance");
    assert_eq!(held.count(), 1);
    assert!(registry.refresh().is_empty(), "nothing changed");

    // 2. A changed stamp serves a new build while the old is held.
    shelf.call(b"shelf_bump\0", 0);
    let changed = registry.refresh();
    assert_eq!(changed.loaded.len(), 1);
    assert_eq!(changed.retired.len(), 1);
    assert_eq!(shelf.opened(0), 2);
    registry.collect();
    assert_eq!(shelf.closed(0), 0, "the old build is held");
    assert_eq!(held.count(), 2, "and still answers");
    drop(counter);
    assert_eq!(registry.collect(), ["shelf_a"]);
    assert_eq!(shelf.closed(0), 1, "closed once nothing held it");

    // 3. A vanished one is retired and closed.
    shelf.call(b"shelf_take\0", 1);
    let gone = registry.refresh();
    assert_eq!(gone.retired[0].id, "shelf_b");
    registry.collect();
    assert_eq!(shelf.closed(1), 1);

    // 3b. A listing or a note that fails says why, in the source's words.
    shelf.break_with(1);
    let locked = registry.refresh();
    assert!(
        locked
            .refused
            .iter()
            .any(|r| r.id.is_none() && r.reason.contains("the shelf is locked, says C")),
        "{locked:?}"
    );
    shelf.break_with(2);
    let silent = registry.refresh();
    assert!(
        silent
            .refused
            .iter()
            .any(|r| r.reason.contains("could not tell its notes")
                && r.reason.contains("the shelf has no notes today, says C")),
        "{silent:?}"
    );
    shelf.break_with(0);

    // 4. A refused open is reported, and nothing loads.
    shelf.refuse(true);
    shelf.call(b"shelf_put\0", 2);
    let refused = registry.refresh();
    assert!(refused.loaded.is_empty());
    assert_eq!(refused.refused[0].id.as_deref(), Some("shelf_c"));
    assert_eq!(refused.refused[0].reason, "the shelf refuses, says C");
    shelf.refuse(false);
    shelf.call(b"shelf_bump\0", 2);
    assert_eq!(registry.refresh().loaded[0].id, "shelf_c");

    // 5. Unloading a served library closes it; every close came once.
    registry.unload("shelf_c").expect("nothing holds it");
    assert_eq!(shelf.closed(2), 1);
    registry
        .unload("shelf_a")
        .expect("nothing holds the new build");
    assert_eq!(
        (shelf.closed(0), shelf.closed(1), shelf.closed(2)),
        (2, 1, 1)
    );
    assert_eq!(
        (shelf.opened(0), shelf.opened(1), shelf.opened(2)),
        (2, 1, 1)
    );
}

/// The same source, driven through the C surface a C or binding host
/// calls: add it by file, refresh, read the answer as a value, its note
/// the first time only.
#[test]
fn the_c_surface_adds_a_source_file_and_refreshes() {
    use guatiao::exports::library::{
        guatiao_registry_add_source_file, guatiao_registry_free, guatiao_registry_new,
        guatiao_registry_refresh, guatiao_registry_source_file_settings,
    };
    use guatiao::library::ProviderError;
    use guatiao::value::convert::TryAsRef;
    use guatiao::{Alloc, Status, Str};

    let Some(cc) = c_compiler::find() else {
        println!("skipped: no C compiler found");
        return;
    };
    let path = build_shelf(&cc, "c_shelf_surface");
    let path_text = path.to_string_lossy().to_string();

    // SAFETY: two views of literal text, and the default allocator.
    let reg =
        unsafe { guatiao_registry_new(Str::new("c-surface"), Str::new("1.0"), core::ptr::null()) };
    assert!(!reg.is_null());
    let mut noting = config(&["shelf_a"]);
    noting.set("note", "the shelf is dusty, says C");
    let config = Value::from(noting);
    let mut err = ProviderError::none();
    // SAFETY: a live registry, readable text, a well-formed value, a
    // writable error.
    let status =
        unsafe { guatiao_registry_add_source_file(reg, Str::new(&path_text), &config, &mut err) };
    assert_eq!(status, Status::GUATIAO_OK, "{}", err.message());

    let alloc = Alloc::rust();
    let mut out = Value::absent();
    // SAFETY: a live registry, the default allocator, a writable slot.
    let status = unsafe { guatiao_registry_refresh(reg, alloc.as_raw(), &mut out) };
    assert_eq!(status, Status::GUATIAO_OK);
    let answer: &Map = TryAsRef::<Map>::try_as_ref(&out).expect("a map");
    let loaded: &guatiao::List = answer
        .get("loaded")
        .and_then(TryAsRef::<guatiao::List>::try_as_ref)
        .expect("a list");
    assert_eq!(loaded.len(), 1);
    let first: &Map = TryAsRef::<Map>::try_as_ref(&loaded[0]).expect("a map");
    assert_eq!(
        first.get("id").and_then(TryAsRef::<str>::try_as_ref),
        Some("shelf_a")
    );
    assert_eq!(
        first.get("key").and_then(TryAsRef::<str>::try_as_ref),
        Some("shelf_a")
    );
    let notes: &guatiao::List = answer
        .get("notes")
        .and_then(TryAsRef::<guatiao::List>::try_as_ref)
        .expect("the shelf's note");
    // The settings given come first (`ids`, `note`), then the shelf's own.
    assert_eq!(notes.len(), 3, "{notes:?}");
    let given: &Map = TryAsRef::<Map>::try_as_ref(&notes[1]).expect("a map");
    assert_eq!(
        given.get("subject").and_then(TryAsRef::<str>::try_as_ref),
        Some("note")
    );
    assert_eq!(
        given.get("text").and_then(TryAsRef::<str>::try_as_ref),
        Some("note = \"the shelf is dusty, says C\" (no default)")
    );
    let mut detail = Map::new();
    detail.set("said", "by C");
    let mut expected = Map::new();
    expected.set("source", path_text.as_str());
    expected.set("subject", "shelf");
    expected.set("text", "the shelf is dusty, says C");
    expected.set("detail", detail);
    assert_eq!(notes[2], Value::from(expected));
    drop(out);

    // The note stays and is not told again: no `notes` at all.
    let mut out = Value::absent();
    // SAFETY: as above.
    let status = unsafe { guatiao_registry_refresh(reg, alloc.as_raw(), &mut out) };
    assert_eq!(status, Status::GUATIAO_OK);
    let answer: &Map = TryAsRef::<Map>::try_as_ref(&out).expect("a map");
    assert!(answer.get("notes").is_none(), "{answer:?}");
    drop(out);

    // What the file declares it accepts, read as data, with the registry's
    // own `import_dirs` beside it.
    let mut schema = Value::absent();
    let mut err = ProviderError::none();
    // SAFETY: a live registry, readable text, the default allocator,
    // writable slots.
    let status = unsafe {
        guatiao_registry_source_file_settings(
            reg,
            Str::new(&path_text),
            alloc.as_raw(),
            &mut schema,
            &mut err,
        )
    };
    assert_eq!(status, Status::GUATIAO_OK, "{}", err.message());
    let root: &Map = TryAsRef::<Map>::try_as_ref(&schema).expect("a schema object");
    let properties: &Map = root
        .get("properties")
        .and_then(TryAsRef::<Map>::try_as_ref)
        .expect("properties");
    let keys: Vec<&str> = properties.iter().map(|e| e.key()).collect();
    assert_eq!(keys, ["ids", "note", "import_dirs"]);
    drop(schema);

    // A configuration that does not fit is refused in words, before the
    // file is mapped.
    let second = build_shelf(&cc, "c_shelf_surface_refused");
    let second_text = second.to_string_lossy().to_string();
    let mut refused_config = Map::new();
    let mut ids = guatiao::List::new();
    ids.push("shelf_z");
    refused_config.set("ids", ids);
    let bad = Value::from(refused_config);
    let mut err = ProviderError::none();
    // SAFETY: as above.
    let status =
        unsafe { guatiao_registry_add_source_file(reg, Str::new(&second_text), &bad, &mut err) };
    assert_eq!(status, Status::GUATIAO_ERR_BAD_VALUE);
    assert!(err.message().contains("does not fit"), "{}", err.message());

    // A file that is no source has no settings to read, and is refused with
    // words when added.
    let mut schema = Value::absent();
    let mut err = ProviderError::none();
    let manifest = env!("CARGO_MANIFEST_DIR");
    let not_one = format!("{manifest}/Cargo.toml");
    // SAFETY: as above.
    let status = unsafe {
        guatiao_registry_source_file_settings(
            reg,
            Str::new(&not_one),
            alloc.as_raw(),
            &mut schema,
            &mut err,
        )
    };
    assert_eq!(status, Status::GUATIAO_ERR_NOT_FOUND);
    assert_eq!(schema.tag(), Ok(guatiao::value::types::Tag::GUATIAO_ABSENT));
    assert!(!err.message().is_empty());

    // A file that is no source is refused with words.
    let mut err = ProviderError::none();
    let manifest = env!("CARGO_MANIFEST_DIR");
    let not_one = format!("{manifest}/Cargo.toml");
    // SAFETY: as above.
    let status =
        unsafe { guatiao_registry_add_source_file(reg, Str::new(&not_one), &config, &mut err) };
    assert_eq!(status, Status::GUATIAO_ERR_NOT_FOUND);
    assert!(!err.message().is_empty());

    // SAFETY: the handle made above, freed once.
    unsafe { guatiao_registry_free(reg) };
}
