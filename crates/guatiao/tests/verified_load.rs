// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Verified loading: the host's check sees exactly the bytes that are
//! mapped, and a refusal maps nothing.
//!
//! `tests/c_consumer/ctor_marker.c` is compiled per test into libraries
//! whose initialiser appends their id to a marker file, so a test can tell
//! whether, and which, code ran. The race probes replace the file from
//! inside the check itself, the latest moment a host could be fooled: what
//! loads must still be the library the check was shown. Each has a
//! positive control making the same swap between a host's own hash and a
//! plain `load_file`, which maps the replacement, so the race is real.

#![cfg(feature = "load")]

#[path = "support/c_compiler.rs"]
mod c_compiler;

#[path = "../../../testing/artifacts.rs"]
mod artifacts;

extern crate alloc;

use alloc::sync::Arc;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use guatiao::library::{
    Declared, LoadError, Loading, Order, Placement, Registry, Role, Skipped, SourceError, Verify,
    Weakening, scan_dir_with,
};
use guatiao::value::convert::TryAsRef;
use guatiao::{List, Map, Status, Str, Value};

/// A fresh directory for one test under cargo's own temporary directory.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("verified-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("build")).expect("a scratch directory");
    dir
}

/// `stem` as this platform names a shared library.
fn library_name(stem: &str) -> String {
    format!(
        "{}{stem}{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    )
}

/// The compiler, or `None` with the skip printed.
fn compiler() -> Option<PathBuf> {
    let found = c_compiler::find();
    if found.is_none() {
        println!(
            "skipped: no C compiler found (tried clang, the default LLVM install path, cc and \
             gcc); these tests compile the library whose initialiser they watch"
        );
    }
    found
}

/// Compiles the marker library with `id`, appending to `marker` when its
/// initialiser runs, declaring `flavour` when given; into `dir/build`.
fn compile(cc: &Path, dir: &Path, id: &str, marker: &Path, flavour: Option<&str>) -> PathBuf {
    compile_with(cc, dir, id, marker, flavour, &[])
}

/// [`compile`], with each of `defines` (`-D<it>`) as well.
fn compile_with(
    cc: &Path,
    dir: &Path,
    id: &str,
    marker: &Path,
    flavour: Option<&str>,
    defines: &[&str],
) -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let out = dir.join("build").join(library_name(id));
    let mut command = c_compiler::command(cc);
    command.args(["-shared", "-std=c11", "-Wall", "-Wextra", "-Werror"]);
    if !cfg!(windows) {
        command.arg("-fPIC");
    }
    command
        .arg(format!(
            "-DMARKER_FILE=\"{}\"",
            marker.to_string_lossy().replace('\\', "/")
        ))
        .arg(format!("-DMARKER_ID=\"{id}\""));
    if let Some(flavour) = flavour {
        command.arg(format!("-DMARKER_FLAVOUR=\"{flavour}\""));
    }
    for define in defines {
        command.arg(format!("-D{define}"));
    }
    let compiled = command
        .arg("-I")
        .arg(manifest.join("include"))
        .arg("-o")
        .arg(&out)
        .arg(manifest.join("tests/c_consumer/ctor_marker.c"))
        .output()
        .expect("the compiler answered --version, so it runs");
    assert!(
        compiled.status.success(),
        "ctor_marker.c did not compile.\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&compiled.stdout),
        String::from_utf8_lossy(&compiled.stderr),
    );
    out
}

/// The ids whose initialiser ran, in order.
fn ran(marker: &Path) -> Vec<String> {
    std::fs::read_to_string(marker)
        .map(|t| t.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

/// `sha256:` and the hex digest of `bytes`, hashed here.
fn digest_of(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    let mut text = String::from("sha256:");
    for b in sha2::Sha256::digest(bytes) {
        text.push_str(&format!("{b:02x}"));
    }
    text
}

/// A registry checking every file with `check`, held.
fn verifying(
    check: impl Fn(&guatiao::library::Checked<'_>) -> Result<(), String> + Send + Sync + 'static,
) -> Registry {
    let mut registry = Registry::new("verified-load-tests", "1.0");
    registry
        .set_verify(Some(Verify::new(Placement::Held, check)))
        .expect("a held file is offered on Windows and Linux");
    registry
}

/// How a test replaces a library file.
#[derive(Debug, Clone, Copy)]
enum Swap {
    /// Another file renamed over it.
    RenameOver,
    /// Its bytes overwritten through a handle opened for writing.
    WriteInPlace,
}

/// Replaces the file at `path` with the bytes of `replacement`.
fn swap(how: Swap, path: &Path, replacement: &Path) -> std::io::Result<()> {
    match how {
        Swap::RenameOver => {
            let staged = path.with_extension("staged");
            std::fs::copy(replacement, &staged)?;
            std::fs::rename(&staged, path)
        }
        Swap::WriteInPlace => {
            let bytes = std::fs::read(replacement)?;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(path)?;
            file.write_all(&bytes)
        }
    }
}

/// The checked library and its replacement, compiled; `library` in `dir`
/// is a copy of the first.
struct Pair {
    dir: PathBuf,
    marker: PathBuf,
    library: PathBuf,
    replacement: PathBuf,
}

fn pair(cc: &Path, name: &str) -> Pair {
    let dir = scratch(name);
    let marker = dir.join("marker.txt");
    let checked = compile(cc, &dir, "verified_checked", &marker, None);
    let replacement = compile(cc, &dir, "verified_swapped", &marker, None);
    let library = dir.join(library_name("library"));
    std::fs::copy(&checked, &library).expect("a copy of the checked library");
    Pair {
        dir,
        marker,
        library,
        replacement,
    }
}

/// The race probe: the check itself replaces the file before accepting;
/// what loads is still the library it was shown. Windows refuses the
/// replacement outright, since the file is held.
fn the_checked_bytes_load_after(how: Swap, name: &str) {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, name);
    let attempt: Arc<Mutex<Option<std::io::Result<()>>>> = Arc::new(Mutex::new(None));
    let seen = Arc::clone(&attempt);
    let replacement = p.replacement.clone();
    let mut registry = verifying(move |checked| {
        let done = swap(how, checked.path, &replacement);
        *seen.lock().unwrap() = Some(done);
        Ok(())
    });
    let loaded = registry
        .load_file(&p.library)
        .expect("the check accepted it")
        .loaded()
        .expect("a library with one provider")
        .id
        .clone();
    let attempt = attempt.lock().unwrap().take().expect("the check ran");
    if cfg!(windows) {
        let e = attempt.expect_err("a held file cannot be replaced while it is held");
        println!("{how:?} inside the check was refused: {e}");
    } else {
        attempt.expect("nothing stops the replacement on disk here");
        assert_eq!(
            std::fs::read(&p.library).unwrap(),
            std::fs::read(&p.replacement).unwrap(),
            "the file on disk is the replacement now"
        );
    }
    assert_eq!(
        loaded, "verified_checked",
        "{how:?}: the checked bytes mapped"
    );
    assert_eq!(ran(&p.marker), ["verified_checked"]);
    let _ = std::fs::remove_dir_all(&p.dir);
}

#[test]
fn a_file_renamed_over_inside_the_check_still_maps_the_checked_bytes() {
    the_checked_bytes_load_after(Swap::RenameOver, "race-rename");
}

#[test]
fn a_file_written_in_place_inside_the_check_still_maps_the_checked_bytes() {
    the_checked_bytes_load_after(Swap::WriteInPlace, "race-write");
}

/// The positive control: a host hashing the file itself and then calling
/// a plain `load_file` maps whatever replaced it in between.
#[test]
fn without_verified_loading_the_same_swap_maps_the_replacement() {
    let Some(cc) = compiler() else { return };
    for how in [Swap::RenameOver, Swap::WriteInPlace] {
        let p = pair(&cc, &format!("control-{how:?}"));
        let checked = digest_of(&std::fs::read(&p.library).unwrap());
        swap(how, &p.library, &p.replacement).expect("nothing holds the file");
        let mut registry = Registry::new("verified-load-control", "1.0");
        let loaded = registry
            .load_file(&p.library)
            .expect("a library")
            .loaded()
            .expect("one provider");
        assert_eq!(
            loaded.id, "verified_swapped",
            "{how:?}: the host hashed one file and the loader mapped another"
        );
        assert_ne!(loaded.digest().unwrap().unwrap(), checked);
        assert_eq!(ran(&p.marker), ["verified_swapped"]);
    }
}

#[test]
fn a_refusing_check_maps_nothing_and_an_accepting_one_loads() {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "refuse-accept");
    let bytes = std::fs::read(&p.library).unwrap();
    let digest = digest_of(&bytes);

    let shown: Arc<Mutex<Vec<Shown>>> = Arc::default();
    let record = Arc::clone(&shown);
    let mut refusing = verifying(move |checked| {
        record.lock().unwrap().push((
            checked.path.to_path_buf(),
            checked.bytes.to_vec(),
            *checked.sha256,
            checked.role,
        ));
        Err("not a library this host pins".to_string())
    });
    match refusing.load_file(&p.library) {
        Err(LoadError::Refused {
            path,
            sha256,
            reason,
        }) => {
            assert_eq!(path, p.library);
            assert_eq!(sha256, digest);
            assert_eq!(reason, "not a library this host pins");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert!(ran(&p.marker).is_empty(), "no initialiser ran");
    assert!(refusing.loaded().is_empty());
    {
        let shown = shown.lock().unwrap();
        let (path, seen, sha, role) = &shown[0];
        assert_eq!(path, &p.library);
        assert_eq!(seen, &bytes, "the check was shown every byte");
        assert_eq!(format!("sha256:{}", hex(sha)), digest);
        assert_eq!(*role, Role::Library);
    }

    let mut accepting = verifying(|_| Ok(()));
    assert!(accepting.verifies());
    let loaded = accepting
        .load_file(&p.library)
        .expect("accepted")
        .loaded()
        .expect("one provider");
    assert_eq!(loaded.id, "verified_checked");
    let verified = loaded.verified().expect("loaded under a check");
    assert_eq!(verified.sha256, digest);
    assert_eq!(verified.copy, None);
    assert!(!verified.reused);
    assert!(
        verified.weakened.is_empty(),
        "a strict load weakened nothing"
    );
    assert_eq!(loaded.digest().unwrap(), Some(digest));
    assert_eq!(
        ran(&p.marker),
        ["verified_checked"],
        "the control: it ran once"
    );
}

/// What one call of a check was shown: the path, the bytes, the digest
/// and the role.
type Shown = (PathBuf, Vec<u8>, [u8; 32], Role);

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn a_registry_without_a_check_loads_and_reports_as_before() {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "unset");
    let mut registry = Registry::new("verified-load-unset", "1.0");
    assert!(!registry.verifies());
    let loaded = registry
        .load_file(&p.library)
        .expect("a library")
        .loaded()
        .expect("one provider");
    assert!(loaded.verified().is_none());
    assert_eq!(
        loaded.digest().unwrap(),
        Some(digest_of(&std::fs::read(&p.library).unwrap())),
        "the digest is read from the file, as before"
    );
}

#[test]
fn a_digest_already_loaded_is_skipped_before_the_check() {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "dedup");
    let twin = p.dir.join(library_name("twin"));
    std::fs::copy(&p.library, &twin).unwrap();
    let calls = Arc::new(Mutex::new(0usize));
    let count = Arc::clone(&calls);
    let mut registry = verifying(move |_| {
        *count.lock().unwrap() += 1;
        Ok(())
    });
    registry.load_file(&p.library).expect("the first loads");
    match registry.load_file(&twin).expect("an answer") {
        Loading::Skipped(Skipped::AlreadyLoaded { from }) => assert_eq!(from, p.library),
        other => panic!("expected already-loaded, got {other:?}"),
    }
    assert_eq!(*calls.lock().unwrap(), 1, "the twin was never checked");
    assert_eq!(ran(&p.marker), ["verified_checked"]);
}

/// Strict, a file another handle has open for writing cannot be held and
/// is refused naming `unheld`; allowed, it loads reporting the weakening.
/// The platform's loader itself will not map a file open for writing, so
/// the check lets the writer go before it accepts.
#[cfg(windows)]
#[test]
fn a_file_open_for_writing_is_unverifiable_unless_unheld_is_allowed() {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "unheld");
    let writer = std::fs::OpenOptions::new()
        .write(true)
        .open(&p.library)
        .unwrap();

    let mut strict = verifying(|_| Ok(()));
    match strict.load_file(&p.library) {
        Err(LoadError::Unverifiable { reason, .. }) => {
            assert!(reason.contains("`unheld`"), "{reason}");
        }
        other => panic!("expected unverifiable, got {other:?}"),
    }
    assert!(ran(&p.marker).is_empty());

    let writer = Arc::new(Mutex::new(Some(writer)));
    let release = Arc::clone(&writer);
    let mut registry = Registry::new("verified-load-unheld", "1.0");
    registry
        .set_verify(Some(
            Verify::new(Placement::Held, move |_| {
                release.lock().unwrap().take();
                Ok(())
            })
            .allow(Weakening::Unheld),
        ))
        .unwrap();
    let loaded = registry
        .load_file(&p.library)
        .expect("allowed unheld")
        .loaded()
        .expect("one provider");
    assert_eq!(
        loaded.verified().unwrap().weakened,
        [Weakening::Unheld],
        "the weakening that applied is reported"
    );
    assert!(writer.lock().unwrap().is_none());
    assert_eq!(ran(&p.marker), ["verified_checked"]);
}

/// Linux holds the bytes in a sealed copy, so a writer elsewhere changes
/// nothing: the load is strict and weakens nothing.
#[cfg(not(windows))]
#[test]
fn a_file_open_for_writing_loads_strictly_from_its_sealed_copy() {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "unheld");
    let _writer = std::fs::OpenOptions::new()
        .write(true)
        .open(&p.library)
        .unwrap();
    let mut registry = verifying(|_| Ok(()));
    let loaded = registry
        .load_file(&p.library)
        .expect("held through its copy")
        .loaded()
        .expect("one provider");
    assert!(loaded.verified().unwrap().weakened.is_empty());
}

/// A scanned file replaced between its probe and its read: the filter
/// runs in that window, so it is where the test replaces it. Strict, the
/// changed declaration is refused naming `changed-declaration`; allowed,
/// the filter runs again on what the bytes declare and the file loads.
#[test]
fn a_scanned_file_that_changes_its_declaration_is_unverifiable_unless_allowed() {
    let Some(cc) = compiler() else { return };
    let dir = scratch("declaration");
    let marker = dir.join("marker.txt");
    let a = compile(&cc, &dir, "verified_a", &marker, Some("a"));
    let b = compile(&cc, &dir, "verified_b", &marker, Some("b"));
    let scanned = dir.join("scan");
    std::fs::create_dir_all(&scanned).unwrap();
    let file = scanned.join(library_name("marker"));

    std::fs::copy(&a, &file).unwrap();
    let mut strict = verifying(|_| Ok(()));
    let mut calls = 0;
    let report = scan_dir_with(&mut strict, &scanned, Order::Ascending, |declared| {
        calls += 1;
        assert!(declared.has("flavour", "a"), "{declared:?}");
        swap(Swap::RenameOver, &file, &b).expect("nothing holds it during a probe");
        Ok(())
    })
    .expect("the directory is readable");
    assert_eq!(calls, 1);
    assert!(report.loaded.is_empty(), "{report:?}");
    match &report.failed[..] {
        [(path, LoadError::Unverifiable { reason, .. })] => {
            assert_eq!(path, &file);
            assert!(reason.contains("`changed-declaration`"), "{reason}");
        }
        other => panic!("expected one unverifiable file, got {other:?}"),
    }
    assert!(ran(&marker).is_empty());

    std::fs::copy(&a, &file).unwrap();
    let mut registry = Registry::new("verified-load-declaration", "1.0");
    registry
        .set_verify(Some(
            Verify::new(Placement::Held, |_| Ok(())).allow(Weakening::ChangedDeclaration),
        ))
        .unwrap();
    let mut seen: Vec<String> = Vec::new();
    let report = scan_dir_with(
        &mut registry,
        &scanned,
        Order::Ascending,
        |declared: &Declared| {
            let flavour = declared.values("flavour").next().unwrap_or("").to_string();
            if seen.is_empty() {
                swap(Swap::RenameOver, &file, &b).expect("nothing holds it during a probe");
            }
            seen.push(flavour);
            Ok(())
        },
    )
    .expect("the directory is readable");
    assert_eq!(
        seen,
        ["a", "b"],
        "the filter ran again on the bytes' declaration"
    );
    assert_eq!(report.loaded.len(), 1, "{report:?}");
    let loaded = registry.loaded().last().unwrap();
    assert_eq!(loaded.id, "verified_b", "the bytes read are what loaded");
    assert_eq!(
        loaded.verified().unwrap().weakened,
        [Weakening::ChangedDeclaration]
    );
    assert_eq!(ran(&marker), ["verified_b"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A real Rust library and a derived one load through a held file, their
/// descriptors read under their image's checks.
#[test]
fn rust_libraries_load_through_a_held_file() {
    for stem in ["hello_library", "derived_greeter"] {
        let path = artifacts::library(stem).expect("built as a dev-dependency");
        let mut registry = verifying(|_| Ok(()));
        let loaded = registry
            .load_file(&path)
            .expect("accepted")
            .loaded()
            .expect("it offers providers");
        assert!(loaded.providers > 0, "{stem}");
        assert!(loaded.verified().is_some());
    }
}

/// How an earlier mapping of a file was left in the process with nothing
/// holding the file.
#[derive(Debug, Clone, Copy)]
enum Left {
    /// Loaded by a verifying registry that was then dropped.
    DroppedRegistry,
    /// Its entry point declined the host, so it was kept mapped unrecorded.
    Declined,
    /// Passed over: a library of the same key was already loaded.
    PassedOver,
    /// Loaded by a registry with no check, by its plain path.
    Unverified,
}

/// Leaves a mapping of the file at `p.library` in the process, as `how`
/// says, with nothing holding the file. Answers the id that mapping has.
fn leave_mapped(how: Left, cc: &Path, p: &Pair) -> &'static str {
    match how {
        Left::DroppedRegistry => {
            let mut first = verifying(|_| Ok(()));
            first.load_file(&p.library).unwrap().loaded().unwrap();
            drop(first);
            "verified_checked"
        }
        Left::Declined => {
            let declining = compile_with(
                cc,
                &p.dir,
                "verified_declining",
                &p.marker,
                None,
                &["MARKER_DECLINES"],
            );
            std::fs::copy(&declining, &p.library).unwrap();
            let mut first = verifying(|_| Ok(()));
            assert!(matches!(
                first.load_file(&p.library).unwrap(),
                Loading::Skipped(Skipped::DeclinedThisHost)
            ));
            "verified_declining"
        }
        Left::PassedOver => {
            // The same id built twice: two files, one key.
            let twin = compile(cc, &p.dir, "verified_checked", &p.marker, Some("twin"));
            let mut first = verifying(|_| Ok(()));
            first.load_file(&twin).unwrap().loaded().unwrap();
            assert!(matches!(
                first.load_file(&p.library).unwrap(),
                Loading::Skipped(Skipped::AlreadyLoaded { .. })
            ));
            "verified_checked"
        }
        Left::Unverified => {
            let mut first = Registry::new("verified-load-unverified", "1.0");
            first.load_file(&p.library).unwrap().loaded().unwrap();
            drop(first);
            "verified_checked"
        }
    }
}

/// A module mapped from a path earlier keeps answering for that path on
/// Windows after its file is renamed away and another put there; a
/// verified load of the new file must not be answered with it. Windows
/// refuses it when the module answers the path the held file names;
/// Linux maps the new bytes through their sealed copy. A plain path loaded
/// earlier is a name the held path does not match, so the new file maps
/// there too.
#[test]
fn a_module_left_mapped_under_the_path_never_answers_for_another_file() {
    let Some(cc) = compiler() else { return };
    for how in [
        Left::DroppedRegistry,
        Left::Declined,
        Left::PassedOver,
        Left::Unverified,
    ] {
        let p = pair(&cc, &format!("left-{how:?}"));
        let old = leave_mapped(how, &cc, &p);
        let before = ran(&p.marker);
        assert_eq!(before.last().map(String::as_str), Some(old), "{how:?}");
        std::fs::rename(&p.library, p.library.with_extension("old"))
            .expect("nothing holds a file once its mapping is left behind");
        std::fs::copy(&p.replacement, &p.library).unwrap();
        let replacement = digest_of(&std::fs::read(&p.library).unwrap());

        let shown: Arc<Mutex<Vec<String>>> = Arc::default();
        let record = Arc::clone(&shown);
        let mut registry = verifying(move |checked| {
            record
                .lock()
                .unwrap()
                .push(format!("sha256:{}", hex(checked.sha256)));
            Ok(())
        });
        let answer = registry.load_file(&p.library);
        assert_eq!(
            *shown.lock().unwrap(),
            core::slice::from_ref(&replacement),
            "{how:?}"
        );
        let refused = cfg!(windows) && !matches!(how, Left::Unverified);
        if refused {
            match answer {
                Err(LoadError::Unverifiable { path, reason }) => {
                    assert_eq!(path, p.library);
                    assert!(reason.contains("already loaded"), "{how:?}: {reason}");
                }
                other => panic!("{how:?}: expected unverifiable, got {other:?}"),
            }
            assert_eq!(ran(&p.marker), before, "{how:?}: nothing new ran");
            assert!(registry.loaded().is_empty());
        } else {
            let loaded = answer
                .unwrap_or_else(|e| panic!("{how:?}: {e}"))
                .loaded()
                .unwrap_or_else(|| panic!("{how:?}: the replacement offers a provider"));
            assert_eq!(loaded.id, "verified_swapped", "{how:?}: the bytes checked");
            assert_eq!(loaded.verified().unwrap().sha256, replacement);
            assert_eq!(
                ran(&p.marker).last().map(String::as_str),
                Some("verified_swapped")
            );
        }
    }
}

/// A module that is an image of the held file itself is the bytes read,
/// so it is answered: a second registry loading a file the first still
/// holds, and a registry loading a file whose earlier mapping was left
/// behind unchanged.
#[test]
fn a_module_of_the_held_file_itself_is_answered() {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "same-file");
    let mut first = verifying(|_| Ok(()));
    first.load_file(&p.library).unwrap().loaded().unwrap();
    let mut second = verifying(|_| Ok(()));
    let loaded = second
        .load_file(&p.library)
        .expect("the same file, held by both")
        .loaded()
        .expect("one provider");
    assert_eq!(loaded.id, "verified_checked");
    drop(second);
    drop(first);
    let mut third = verifying(|_| Ok(()));
    let loaded = third
        .load_file(&p.library)
        .expect("the file its mapping was made from, unchanged")
        .loaded()
        .expect("one provider");
    assert_eq!(loaded.id, "verified_checked");
    // One image on Windows; a sealed copy per load on Linux.
    let times = if cfg!(windows) { 1 } else { 3 };
    assert_eq!(ran(&p.marker), vec!["verified_checked"; times]);
}

/// Every library held on Linux keeps the name `/proc/self/fd/N` it was
/// mapped under, and those names pile up over a process's life: a load
/// still finds a number no loaded library is named after, however many
/// there are.
#[cfg(target_os = "linux")]
#[test]
fn many_held_libraries_each_find_a_descriptor_name_of_their_own() {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "many-held");
    let mut registries = Vec::new();
    for n in 0..100 {
        let mut registry = verifying(|_| Ok(()));
        let loaded = registry
            .load_file(&p.library)
            .unwrap_or_else(|e| panic!("load {n}: {e}"))
            .loaded()
            .expect("one provider");
        assert_eq!(loaded.id, "verified_checked");
        registries.push(registry);
    }
    assert_eq!(ran(&p.marker).len(), 100, "a sealed copy per load");
}

#[test]
fn a_source_file_is_checked_as_a_source() {
    let path = artifacts::library("source_library").expect("built as a dev-dependency");
    let mut refusing = verifying(|checked| {
        assert_eq!(checked.role, Role::Source);
        Err("no source of mine".to_string())
    });
    match refusing.add_source_file(&path, &Map::new()) {
        Err(SourceError::CheckRefused { sha256, reason, .. }) => {
            assert_eq!(sha256, digest_of(&std::fs::read(&path).unwrap()));
            assert_eq!(reason, "no source of mine");
        }
        other => panic!("expected the check's refusal, got {other:?}"),
    }
    assert!(refusing.sources().is_empty());

    let roles: Arc<Mutex<Vec<Role>>> = Arc::default();
    let record = Arc::clone(&roles);
    let mut accepting = verifying(move |checked| {
        record.lock().unwrap().push(checked.role);
        Ok(())
    });
    let mut greetings = Map::new();
    greetings.set("hello", "hi");
    let mut config = Map::new();
    config.set("greetings", greetings);
    accepting.add_source_file(&path, &config).expect("accepted");
    assert_eq!(*roles.lock().unwrap(), [Role::Source]);
    assert_eq!(accepting.sources().len(), 1);
}

#[test]
fn a_copy_is_not_offered_yet_and_nothing_changes() {
    let mut registry = Registry::new("verified-load-copy", "1.0");
    let refused = registry.set_verify(Some(Verify::new(
        Placement::Copy(PathBuf::from("copies")),
        |_| Ok(()),
    )));
    assert!(refused.is_err());
    assert!(!registry.verifies());
}

// --- the C surface ------------------------------------------------------

use guatiao::exports::library::{
    GUATIAO_PLACEMENT_COPY, GUATIAO_PLACEMENT_HELD, GUATIAO_ROLE_LIBRARY,
    GUATIAO_VERIFY_ALLOW_UNHELD, VerifyChecked, VerifySettings, guatiao_registry_free,
    guatiao_registry_load_file, guatiao_registry_new, guatiao_registry_set_verify,
};
use guatiao::library::ProviderError;

/// What a C check saw and how often it was released.
#[derive(Default)]
struct Seen {
    refuse: bool,
    calls: usize,
    role: u32,
    len: usize,
    digest_matches: bool,
    released: usize,
}

unsafe extern "C" fn c_check(
    ctx: *mut core::ffi::c_void,
    checked: *const VerifyChecked<'static>,
    err: *mut ProviderError,
) -> Status {
    // SAFETY: the test's own `Seen`, and the registry's promise of a
    // `guatiao_checked` valid for the call.
    let (seen, checked) = unsafe { (&mut *ctx.cast::<Seen>(), &*checked) };
    seen.calls += 1;
    seen.role = checked.role;
    seen.len = checked.len;
    // SAFETY: `len` bytes and 32 bytes, as the struct says.
    let (bytes, sha) = unsafe {
        (
            core::slice::from_raw_parts(checked.bytes, checked.len),
            core::slice::from_raw_parts(checked.sha256, 32),
        )
    };
    seen.digest_matches = digest_of(bytes) == format!("sha256:{}", hex(sha))
        && core::str::from_utf8(checked.path.into()).is_ok();
    if seen.refuse {
        // SAFETY: writable, as the registry promises.
        unsafe {
            err.write(ProviderError::new(
                Status::GUATIAO_ERR_BAD_VALUE,
                "not pinned",
            ))
        };
        return Status::GUATIAO_ERR_BAD_VALUE;
    }
    Status::GUATIAO_OK
}

unsafe extern "C" fn c_release(ctx: *mut core::ffi::c_void) {
    // SAFETY: the test's own `Seen`.
    unsafe { (*ctx.cast::<Seen>()).released += 1 };
}

fn c_settings<'a>(seen: &mut Seen, placement: u32, allow: u32, dir: &'a str) -> VerifySettings<'a> {
    VerifySettings {
        struct_size: size_of::<VerifySettings<'_>>() as u32,
        placement,
        allow,
        dir: Str::new(dir),
        ctx: (seen as *mut Seen).cast(),
        check: Some(c_check),
        release: Some(c_release),
    }
}

fn c_registry() -> *mut guatiao::exports::library::HostRegistry {
    // SAFETY: the names are readable for the call.
    let reg = unsafe {
        guatiao_registry_new(
            Str::new("verified-c"),
            Str::new("1.0"),
            guatiao::Alloc::rust().as_raw(),
        )
    };
    assert!(!reg.is_null());
    reg
}

#[test]
fn the_c_setting_refuses_what_it_cannot_take_and_releases_once() {
    let reg = c_registry();
    let mut seen = Seen::default();

    // SAFETY: every call below hands a live registry (or null on purpose)
    // and a settings struct readable for its size.
    unsafe {
        let held = c_settings(&mut seen, GUATIAO_PLACEMENT_HELD, 0, "");
        assert_eq!(
            guatiao_registry_set_verify(core::ptr::null_mut(), &held),
            Status::GUATIAO_ERR_NULL
        );
        let mut no_check = held;
        no_check.check = None;
        assert_eq!(
            guatiao_registry_set_verify(reg, &no_check),
            Status::GUATIAO_ERR_NULL
        );
        let mut short = held;
        short.struct_size = 8;
        assert_eq!(
            guatiao_registry_set_verify(reg, &short),
            Status::GUATIAO_ERR_BAD_VALUE
        );
        let mut placement = held;
        placement.placement = 7;
        assert_eq!(
            guatiao_registry_set_verify(reg, &placement),
            Status::GUATIAO_ERR_BAD_VALUE
        );
        let mut allow = held;
        allow.allow = 16;
        assert_eq!(
            guatiao_registry_set_verify(reg, &allow),
            Status::GUATIAO_ERR_BAD_VALUE
        );
        let empty_dir = c_settings(&mut seen, GUATIAO_PLACEMENT_COPY, 0, "");
        assert_eq!(
            guatiao_registry_set_verify(reg, &empty_dir),
            Status::GUATIAO_ERR_BAD_VALUE
        );
        let copy = c_settings(&mut seen, GUATIAO_PLACEMENT_COPY, 0, "copies");
        assert_eq!(
            guatiao_registry_set_verify(reg, &copy),
            Status::GUATIAO_ERR_UNSUPPORTED
        );
        assert_eq!(seen.released, 0, "a refused setting is never released");

        assert_eq!(guatiao_registry_set_verify(reg, &held), Status::GUATIAO_OK);
        let mut second = Seen::default();
        let replacing = c_settings(&mut second, GUATIAO_PLACEMENT_HELD, 0, "");
        assert_eq!(
            guatiao_registry_set_verify(reg, &replacing),
            Status::GUATIAO_OK
        );
        assert_eq!(seen.released, 1, "replaced, the first is released");
        assert_eq!(
            guatiao_registry_set_verify(reg, core::ptr::null()),
            Status::GUATIAO_OK
        );
        assert_eq!(second.released, 1, "cleared, the second is released");
        assert_eq!(
            guatiao_registry_set_verify(reg, core::ptr::null()),
            Status::GUATIAO_OK
        );

        let mut third = Seen::default();
        let kept = c_settings(&mut third, GUATIAO_PLACEMENT_HELD, 0, "");
        assert_eq!(guatiao_registry_set_verify(reg, &kept), Status::GUATIAO_OK);
        guatiao_registry_free(reg);
        assert_eq!(third.released, 1, "freed with the registry");
        assert_eq!((seen.released, second.released), (1, 1), "each once");
    }
}

/// Loads `path` through the C surface and answers the report.
fn c_load(reg: *mut guatiao::exports::library::HostRegistry, path: &Path) -> Value {
    let path = path.to_string_lossy();
    let mut answer = Value::absent();
    // SAFETY: a live registry, a readable path, a writable answer.
    let status = unsafe {
        guatiao_registry_load_file(
            reg,
            Str::new(&path),
            guatiao::Alloc::rust().as_raw(),
            &mut answer,
        )
    };
    assert_eq!(status, Status::GUATIAO_OK);
    answer
}

fn text<'a>(map: &'a Map, key: &str) -> &'a str {
    map.get(key)
        .and_then(|v| TryAsRef::<str>::try_as_ref(v))
        .unwrap_or_else(|| panic!("no text `{key}` in the report"))
}

#[test]
fn a_c_check_refuses_and_accepts_and_the_report_says_so() {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "c-check");
    let digest = digest_of(&std::fs::read(&p.library).unwrap());

    let reg = c_registry();
    let mut refusing = Seen {
        refuse: true,
        ..Seen::default()
    };
    let settings = c_settings(&mut refusing, GUATIAO_PLACEMENT_HELD, 0, "");
    // SAFETY: a live registry and readable settings.
    assert_eq!(
        unsafe { guatiao_registry_set_verify(reg, &settings) },
        Status::GUATIAO_OK
    );
    let answer = c_load(reg, &p.library);
    let report: &Map = TryAsRef::try_as_ref(&answer).expect("a map");
    assert!(text(report, "failed").contains("not pinned"));
    assert_eq!(text(report, "digest"), digest);
    assert!(ran(&p.marker).is_empty(), "nothing ran");
    assert_eq!(refusing.calls, 1);
    assert_eq!(refusing.role, GUATIAO_ROLE_LIBRARY);
    assert_eq!(refusing.len, std::fs::read(&p.library).unwrap().len());
    assert!(refusing.digest_matches);

    let mut accepting = Seen::default();
    let settings = c_settings(
        &mut accepting,
        GUATIAO_PLACEMENT_HELD,
        GUATIAO_VERIFY_ALLOW_UNHELD,
        "",
    );
    // SAFETY: as above.
    assert_eq!(
        unsafe { guatiao_registry_set_verify(reg, &settings) },
        Status::GUATIAO_OK
    );
    let answer = c_load(reg, &p.library);
    let report: &Map = TryAsRef::try_as_ref(&answer).expect("a map");
    let loaded: &Map = report
        .get("loaded")
        .and_then(|v| TryAsRef::try_as_ref(v))
        .expect("it loaded");
    let verified: &Map = loaded
        .get("verified")
        .and_then(|v| TryAsRef::try_as_ref(v))
        .expect("a verified load says so");
    assert_eq!(text(verified, "digest"), digest);
    assert!(verified.get("copy").is_none());
    let weakened: &List = verified
        .get("weakened")
        .and_then(|v| TryAsRef::try_as_ref(v))
        .expect("the weakenings, empty");
    assert!(weakened.is_empty(), "allowed, but nothing needed it");
    assert_eq!(ran(&p.marker), ["verified_checked"]);
    drop(answer);
    // SAFETY: live and used nowhere else.
    unsafe { guatiao_registry_free(reg) };
    assert_eq!((refusing.released, accepting.released), (1, 1));
}
