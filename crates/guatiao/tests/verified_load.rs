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
    Allowance, Declared, LoadError, Loading, Order, Placement, Registry, Role, Skipped,
    SourceError, Verify, scan_dir_with,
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
    verifying_as(Placement::Held, check)
}

/// Whether this platform offers `Placement::Held`. Elsewhere (macOS,
/// FreeBSD) the loader maps by path only, so a test that wants "the file
/// held" gets a copy, which that platform maps by its path and reports as
/// `Allowance::CopyByPath`.
const HELD_OFFERED: bool = cfg!(any(windows, target_os = "linux"));

/// What a strict load reports as allowances: nothing where the placement
/// can be mapped by descriptor or by a held handle, `CopyByPath` where a
/// copy can only be mapped by its path.
fn strict_allowances() -> Vec<Allowance> {
    if cfg!(any(windows, target_os = "linux")) {
        Vec::new()
    } else {
        vec![Allowance::CopyByPath]
    }
}

/// A copy directory of its own, for a placement that stands in for `Held`.
fn stand_in_copies() -> PathBuf {
    use core::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "verified-stand-in-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

/// `Placement::Held` where it is offered, else a copy in a fresh directory.
fn held_or_copy() -> Placement {
    if HELD_OFFERED {
        Placement::Held
    } else {
        Placement::Copy(stand_in_copies())
    }
}

/// A registry checking every file with `check`, placed as `placement`
/// (`Held` becomes `held_or_copy()`).
fn verifying_as(
    placement: Placement,
    check: impl Fn(&guatiao::library::Checked<'_>) -> Result<(), String> + Send + Sync + 'static,
) -> Registry {
    let placement = if placement == Placement::Held {
        held_or_copy()
    } else {
        placement
    };
    let mut registry = Registry::new("verified-load-tests", "1.0");
    registry
        .set_verify(Some(Verify::new(placement, check)))
        .expect("offered here");
    registry
}

/// The hex digest of `bytes`, as a copy's directory is named.
fn hex_of(bytes: &[u8]) -> String {
    digest_of(bytes)["sha256:".len()..].to_string()
}

/// A copy of `bytes` made by hand where a load would keep one, named
/// `name`: `<dir>/<hex>/<name>`.
fn plant_copy(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let inner = dir.join(hex_of(bytes));
    std::fs::create_dir_all(&inner).unwrap();
    let path = inner.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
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

/// The race probe, held and copied: the check itself replaces the file
/// before accepting; what loads is still the library it was shown. A held
/// file on Windows refuses the replacement outright; a copied one is never
/// held, so the replacement succeeds and the copy holds the bytes checked.
fn the_checked_bytes_load_after(how: Swap, name: &str) {
    let Some(cc) = compiler() else { return };
    for copied in [false, true] {
        let p = pair(
            &cc,
            &format!("{name}-{}", if copied { "copy" } else { "held" }),
        );
        let placement = if copied {
            Placement::Copy(p.dir.join("copies"))
        } else {
            Placement::Held
        };
        let attempt: Arc<Mutex<Option<std::io::Result<()>>>> = Arc::new(Mutex::new(None));
        let seen = Arc::clone(&attempt);
        let replacement = p.replacement.clone();
        let mut registry = verifying_as(placement, move |checked| {
            let done = swap(how, checked.path, &replacement);
            *seen.lock().unwrap() = Some(done);
            Ok(())
        });
        let loaded = registry
            .load_file(&p.library)
            .expect("the check accepted it")
            .loaded()
            .expect("a library with one provider");
        let attempt = attempt.lock().unwrap().take().expect("the check ran");
        if cfg!(windows) && !copied {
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
            loaded.id, "verified_checked",
            "{how:?}, copied {copied}: the checked bytes mapped"
        );
        if copied {
            let copy = loaded.verified().unwrap().copy.clone().expect("a copy");
            assert_eq!(
                std::fs::read(&copy).unwrap(),
                std::fs::read(p.dir.join("build").join(library_name("verified_checked"))).unwrap(),
                "the copy holds the bytes checked"
            );
        }
        assert_eq!(ran(&p.marker), ["verified_checked"]);
        drop(registry);
        let _ = std::fs::remove_dir_all(&p.dir);
    }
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
    assert_eq!(verified.copy.is_some(), !HELD_OFFERED);
    assert!(!verified.reused);
    assert_eq!(
        verified.allowances,
        strict_allowances(),
        "a strict load allowances only what its placement implies"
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
/// is refused naming `unheld`; allowed, it loads reporting the allowance.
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
            .allow(Allowance::Unheld),
        ))
        .unwrap();
    let loaded = registry
        .load_file(&p.library)
        .expect("allowed unheld")
        .loaded()
        .expect("one provider");
    assert_eq!(
        loaded.verified().unwrap().allowances,
        [Allowance::Unheld],
        "the allowance that applied is reported"
    );
    assert!(writer.lock().unwrap().is_none());
    assert_eq!(ran(&p.marker), ["verified_checked"]);
}

/// Linux holds the bytes in a sealed copy, so a writer elsewhere changes
/// nothing: the load takes no allowance.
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
    assert_eq!(loaded.verified().unwrap().allowances, strict_allowances());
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
            Verify::new(held_or_copy(), |_| Ok(())).allow(Allowance::ChangedDeclaration),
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
    let mut want = vec![Allowance::ChangedDeclaration];
    want.extend(strict_allowances());
    assert_eq!(loaded.verified().unwrap().allowances, want);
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

// --- copies kept by digest ---------------------------------------------

/// A copy is written once at `<dir>/<hex>/<name>`, and a second registry
/// loading the same bytes maps it without writing it; an older copy in the
/// directory is never removed by a load.
#[test]
fn a_copy_is_written_once_and_reused_by_a_second_registry() {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "copy-reuse");
    let dir = p.dir.join("copies");
    let old = plant_copy(&dir, "old.dll", b"an older library's bytes");
    let bytes = std::fs::read(&p.library).unwrap();
    let expected = dir.join(hex_of(&bytes)).join(library_name("library"));

    let mut first = verifying_as(Placement::Copy(dir.clone()), |_| Ok(()));
    let loaded = first.load_file(&p.library).unwrap().loaded().unwrap();
    let verified = loaded.verified().unwrap();
    assert_eq!(verified.copy.as_deref(), Some(expected.as_path()));
    assert!(!verified.reused, "written by this load");
    assert_eq!(verified.allowances, strict_allowances());
    assert_eq!(std::fs::read(&expected).unwrap(), bytes);
    let written = std::fs::metadata(&expected).unwrap().modified().unwrap();

    let mut second = verifying_as(Placement::Copy(dir.clone()), |_| Ok(()));
    let loaded = second.load_file(&p.library).unwrap().loaded().unwrap();
    assert_eq!(loaded.id, "verified_checked");
    let verified = loaded.verified().unwrap();
    assert_eq!(verified.copy.as_deref(), Some(expected.as_path()));
    assert!(verified.reused, "the first load's copy, mapped as it was");
    assert_eq!(
        std::fs::metadata(&expected).unwrap().modified().unwrap(),
        written,
        "not written again"
    );

    let mut kept = guatiao::library::verified::copies(&dir).unwrap();
    kept.sort_by(|a, b| a.path.cmp(&b.path));
    let mut paths: Vec<&Path> = kept.iter().map(|k| k.path.as_path()).collect();
    paths.sort();
    let mut want = vec![old.as_path(), expected.as_path()];
    want.sort();
    assert_eq!(paths, want, "the older copy is still there");
    let this = kept.iter().find(|k| k.path == expected).unwrap();
    assert_eq!(this.sha256, digest_of(&bytes));
    assert_eq!(this.name, library_name("library"));
}

/// A copy whose bytes differ from its name is replaced by the bytes
/// checked; on Windows one a process holds cannot be, and the load is
/// unverifiable.
#[test]
fn a_copy_that_differs_from_its_name_is_replaced() {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "copy-replace");
    let dir = p.dir.join("copies");
    let bytes = std::fs::read(&p.library).unwrap();
    let path = dir.join(hex_of(&bytes)).join(library_name("library"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::copy(&p.replacement, &path).unwrap();

    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        let holder = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        let mut strict = verifying_as(Placement::Copy(dir.clone()), |_| Ok(()));
        match strict.load_file(&p.library) {
            Err(LoadError::Unverifiable { reason, .. }) => {
                assert!(reason.contains("cannot be replaced"), "{reason}");
            }
            other => panic!("expected unverifiable, got {other:?}"),
        }
        drop(holder);
        assert!(ran(&p.marker).is_empty(), "nothing ran");
    }

    let mut registry = verifying_as(Placement::Copy(dir.clone()), |_| Ok(()));
    let loaded = registry.load_file(&p.library).unwrap().loaded().unwrap();
    assert_eq!(loaded.id, "verified_checked", "the bytes checked");
    assert!(!loaded.verified().unwrap().reused);
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "replaced");
    assert_eq!(ran(&p.marker), ["verified_checked"]);
}

/// A copy is made from the bytes read, so the original is never held: a
/// file another handle has open for writing loads strictly.
#[test]
fn a_copy_needs_no_hold_on_the_original() {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "copy-unheld");
    let _writer = std::fs::OpenOptions::new()
        .write(true)
        .open(&p.library)
        .unwrap();
    let mut registry = verifying_as(Placement::Copy(p.dir.join("copies")), |_| Ok(()));
    let loaded = registry
        .load_file(&p.library)
        .expect("copied from the bytes read")
        .loaded()
        .expect("one provider");
    assert_eq!(loaded.verified().unwrap().allowances, strict_allowances());
}

/// `copies` lists exactly the copies a directory holds, and
/// `remove_copies` removes those `keep` lets go and nothing else.
#[test]
fn removing_copies_keeps_what_keep_says_and_nothing_else_goes() {
    use guatiao::library::verified::{copies, remove_copies};
    let dir = scratch("copy-removal").join("copies");
    let a = plant_copy(&dir, "a.dll", b"library a");
    let b = plant_copy(&dir, "b.dll", b"library b");
    let c = plant_copy(&dir, "c.dll", b"library c");
    // What is not a copy: a file being written, a directory not named by a
    // digest, a file at the top.
    let writing = c.parent().unwrap().join(".c.dll.1-2-0.tmp");
    std::fs::write(&writing, b"half").unwrap();
    std::fs::create_dir_all(dir.join("notes")).unwrap();
    std::fs::write(dir.join("notes").join("n.dll"), b"n").unwrap();
    std::fs::write(dir.join("top.dll"), b"t").unwrap();

    let mut listed: Vec<(PathBuf, String, String)> = copies(&dir)
        .unwrap()
        .into_iter()
        .map(|k| (k.path, k.sha256, k.name))
        .collect();
    listed.sort();
    let mut want = vec![
        (a.clone(), digest_of(b"library a"), "a.dll".to_string()),
        (b.clone(), digest_of(b"library b"), "b.dll".to_string()),
        (c.clone(), digest_of(b"library c"), "c.dll".to_string()),
    ];
    want.sort();
    assert_eq!(listed, want);

    let all_kept = remove_copies(&dir, |_| true).unwrap();
    assert!(all_kept.removed.is_empty() && all_kept.held.is_empty());
    assert_eq!(copies(&dir).unwrap().len(), 3, "nothing removed unasked");

    let mut asked = Vec::new();
    let removal = remove_copies(&dir, |k| {
        asked.push(k.name.clone());
        k.name == "b.dll"
    })
    .unwrap();
    asked.sort();
    assert_eq!(asked, ["a.dll", "b.dll", "c.dll"]);
    let mut removed = removal.removed.clone();
    removed.sort();
    let mut gone = vec![a.clone(), c.clone()];
    gone.sort();
    assert_eq!(removed, gone);
    assert!(removal.held.is_empty(), "{:?}", removal.held);
    assert!(
        !a.parent().unwrap().exists(),
        "an emptied digest directory goes"
    );
    assert!(
        writing.exists(),
        "a file being written stays, and its directory"
    );
    assert!(b.exists());
    assert!(dir.join("notes").join("n.dll").exists() && dir.join("top.dll").exists());
    assert!(remove_copies(&dir.join("missing"), |_| false).is_err());
}

/// On Windows a copy this process maps cannot be removed, and is reported
/// held with the system's reason.
#[cfg(windows)]
#[test]
fn a_copy_this_process_maps_is_reported_held() {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "copy-held");
    let dir = p.dir.join("copies");
    let mut registry = verifying_as(Placement::Copy(dir.clone()), |_| Ok(()));
    let copy = registry.load_file(&p.library).unwrap().loaded().unwrap();
    let copy = copy.verified().unwrap().copy.clone().unwrap();
    let removal = guatiao::library::verified::remove_copies(&dir, |_| false).unwrap();
    assert!(removal.removed.is_empty());
    assert_eq!(removal.held.len(), 1);
    assert_eq!(removal.held[0].0, copy);
    assert!(copy.exists());
}

/// What the child process of
/// [`a_copy_is_reused_by_another_process_and_held_there_on_windows`] is
/// told: `library|dir|wait`.
const CHILD: &str = "GUATIAO_VERIFIED_LOAD_CHILD";

/// Runs only as the child of the test below: loads the library through a
/// copy, prints what verified loading reported, and with `wait` keeps it
/// loaded until its standard input closes.
#[test]
fn a_child_process_loads_through_a_copy() {
    let Ok(told) = std::env::var(CHILD) else {
        return;
    };
    let mut parts = told.split('|');
    let (library, dir, wait) = (
        parts.next().unwrap(),
        parts.next().unwrap(),
        parts.next() == Some("wait"),
    );
    let mut registry = verifying_as(Placement::Copy(PathBuf::from(dir)), |_| Ok(()));
    let loaded = registry
        .load_file(Path::new(library))
        .unwrap()
        .loaded()
        .unwrap();
    let verified = loaded.verified().unwrap();
    println!(
        "child-loaded reused={} copy={}",
        verified.reused,
        verified.copy.as_ref().unwrap().display()
    );
    std::io::stdout().flush().unwrap();
    if wait {
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
    }
}

/// Starts this test binary as a child loading `library` through a copy in
/// `dir`; answers the child, its report line once it has loaded.
fn child(library: &Path, dir: &Path, wait: bool) -> (std::process::Child, String) {
    use std::io::BufRead as _;
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "a_child_process_loads_through_a_copy",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(
            CHILD,
            format!(
                "{}|{}|{}",
                library.display(),
                dir.display(),
                if wait { "wait" } else { "" }
            ),
        )
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("the test binary starts");
    let stdout = child.stdout.take().unwrap();
    let mut lines = std::io::BufReader::new(stdout).lines();
    let report = lines
        .by_ref()
        .map_while(Result::ok)
        .find(|l| l.contains("child-loaded"))
        .expect("the child loaded");
    // The rest is drained so the child never blocks writing it.
    std::thread::spawn(move || lines.for_each(drop));
    (child, report)
}

/// A copy one process wrote is reused by another without writing it; on
/// Windows, a copy another process maps cannot be removed and is reported
/// held, and once that process is gone it can.
#[test]
fn a_copy_is_reused_by_another_process_and_held_there_on_windows() {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "copy-process");
    let dir = p.dir.join("copies");
    let (mut writer, report) = child(&p.library, &dir, false);
    assert!(report.contains("reused=false"), "{report}");
    assert!(writer.wait().unwrap().success());
    let copy = guatiao::library::verified::copies(&dir).unwrap();
    assert_eq!(copy.len(), 1);
    let copy = copy[0].path.clone();
    let written = std::fs::metadata(&copy).unwrap().modified().unwrap();

    let (mut reader, report) = child(&p.library, &dir, true);
    assert!(report.contains("reused=true"), "{report}");
    assert_eq!(
        std::fs::metadata(&copy).unwrap().modified().unwrap(),
        written,
        "not written again"
    );
    let removal = guatiao::library::verified::remove_copies(&dir, |_| false).unwrap();
    if cfg!(windows) {
        assert!(removal.removed.is_empty(), "{removal:?}");
        assert_eq!(removal.held.len(), 1, "{removal:?}");
        assert_eq!(removal.held[0].0, copy);
        println!("held by the other process: {}", removal.held[0].1);
    } else {
        // Mapped through its descriptor: removing the name changes nothing
        // for the process that maps it.
        assert_eq!(removal.removed, core::slice::from_ref(&copy));
    }
    drop(reader.stdin.take());
    assert!(reader.wait().unwrap().success());
    if cfg!(windows) {
        let removal = guatiao::library::verified::remove_copies(&dir, |_| false).unwrap();
        assert_eq!(removal.removed, core::slice::from_ref(&copy), "{removal:?}");
    }
    assert!(!copy.exists());
}

/// On unix a copy directory another account can write is refused naming
/// `shared-copy-dir`; allowed, the copy loads reporting it.
#[cfg(unix)]
#[test]
fn a_shared_copy_directory_is_unverifiable_unless_allowed() {
    use std::os::unix::fs::PermissionsExt as _;
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "copy-shared");
    let dir = p.dir.join("copies");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();

    let mut strict = verifying_as(Placement::Copy(dir.clone()), |_| Ok(()));
    match strict.load_file(&p.library) {
        Err(LoadError::Unverifiable { reason, .. }) => {
            assert!(reason.contains("`shared-copy-dir`"), "{reason}");
        }
        other => panic!("expected unverifiable, got {other:?}"),
    }
    assert!(ran(&p.marker).is_empty());

    let mut registry = Registry::new("verified-load-shared", "1.0");
    registry
        .set_verify(Some(
            Verify::new(Placement::Copy(dir), |_| Ok(())).allow(Allowance::SharedCopyDir),
        ))
        .unwrap();
    let loaded = registry.load_file(&p.library).unwrap().loaded().unwrap();
    let mut want = vec![Allowance::SharedCopyDir];
    want.extend(strict_allowances());
    assert_eq!(loaded.verified().unwrap().allowances, want);
    assert_eq!(ran(&p.marker), ["verified_checked"]);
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
        flags: 0,
    }
}

/// The C placement and directory standing for "held": `HELD` where it is
/// offered, else a copy in a directory of its own, which that platform
/// maps by its path.
fn c_held(name: &str) -> (u32, String) {
    if HELD_OFFERED {
        (GUATIAO_PLACEMENT_HELD, String::new())
    } else {
        let dir = scratch(name).join("copies");
        (GUATIAO_PLACEMENT_COPY, dir.to_string_lossy().into_owned())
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
        let (placement_held, dir_held) = c_held("c-setting");
        let held = c_settings(&mut seen, placement_held, 0, &dir_held);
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
        let mut flags = held;
        flags.flags = 2;
        assert_eq!(
            guatiao_registry_set_verify(reg, &flags),
            Status::GUATIAO_ERR_BAD_VALUE
        );
        let empty_dir = c_settings(&mut seen, GUATIAO_PLACEMENT_COPY, 0, "");
        assert_eq!(
            guatiao_registry_set_verify(reg, &empty_dir),
            Status::GUATIAO_ERR_BAD_VALUE
        );
        assert_eq!(seen.released, 0, "a refused setting is never released");

        if !HELD_OFFERED {
            let mut refused = Seen::default();
            let unoffered = c_settings(&mut refused, GUATIAO_PLACEMENT_HELD, 0, "");
            assert_eq!(
                guatiao_registry_set_verify(reg, &unoffered),
                Status::GUATIAO_ERR_UNSUPPORTED
            );
            assert_eq!(refused.released, 0, "a refused setting is never released");
        }

        let mut copying = Seen::default();
        let copy = c_settings(&mut copying, GUATIAO_PLACEMENT_COPY, 0, "copies");
        assert_eq!(guatiao_registry_set_verify(reg, &copy), Status::GUATIAO_OK);
        assert_eq!(
            guatiao_registry_set_verify(reg, core::ptr::null()),
            Status::GUATIAO_OK
        );
        assert_eq!(copying.released, 1, "a copy is offered, then cleared");

        assert_eq!(guatiao_registry_set_verify(reg, &held), Status::GUATIAO_OK);
        let mut second = Seen::default();
        let replacing = c_settings(&mut second, placement_held, 0, &dir_held);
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
        let kept = c_settings(&mut third, placement_held, 0, &dir_held);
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
    let (placement_held, dir_held) = c_held("c-check-copies");
    let settings = c_settings(&mut refusing, placement_held, 0, &dir_held);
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
        placement_held,
        GUATIAO_VERIFY_ALLOW_UNHELD,
        &dir_held,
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
    assert_eq!(verified.get("copy").is_some(), !HELD_OFFERED);
    let allowances: &List = verified
        .get("allowances")
        .and_then(|v| TryAsRef::try_as_ref(v))
        .expect("the allowances");
    assert_eq!(
        allowances.len(),
        strict_allowances().len(),
        "allowed, but nothing needed it"
    );
    assert_eq!(ran(&p.marker), ["verified_checked"]);
    drop(answer);
    // SAFETY: live and used nowhere else.
    unsafe { guatiao_registry_free(reg) };
    assert_eq!((refusing.released, accepting.released), (1, 1));
}

use guatiao::exports::library::{guatiao_verified_copies, guatiao_verified_remove};

/// Keeps the copy whose `name` is the C string `ctx` names.
unsafe extern "C" fn keep_named(ctx: *mut core::ffi::c_void, copy: *const Value) -> bool {
    // SAFETY: the test's own name, and the copy's map valid for the call.
    let (name, copy) = unsafe { (&*ctx.cast::<String>(), &*copy) };
    let map: &Map = TryAsRef::try_as_ref(copy).expect("a copy is a map");
    text(map, "name") == name
}

#[test]
fn the_c_copies_are_listed_and_removed_as_keep_says_and_a_copy_load_reports_one() {
    let dir = scratch("c-copies").join("copies");
    plant_copy(&dir, "a.dll", b"library a");
    let b = plant_copy(&dir, "b.dll", b"library b");
    let dir_text = dir.to_string_lossy().into_owned();
    let alloc = guatiao::Alloc::rust().as_raw();

    let mut listed = Value::absent();
    // SAFETY: a readable name, the crate's allocator, a writable answer.
    let status = unsafe { guatiao_verified_copies(Str::new(&dir_text), alloc, &mut listed) };
    assert_eq!(status, Status::GUATIAO_OK);
    let list: &List = TryAsRef::try_as_ref(&listed).expect("a list");
    assert_eq!(list.len(), 2);
    for copy in list.iter() {
        let map: &Map = TryAsRef::try_as_ref(copy).expect("a map");
        let name = text(map, "name");
        let bytes: &[u8] = if name == "a.dll" {
            b"library a"
        } else {
            b"library b"
        };
        assert_eq!(text(map, "digest"), digest_of(bytes));
        assert!(text(map, "path").ends_with(name));
        assert!(text(map, "modified").ends_with('Z'), "an RFC 3339 instant");
    }

    let mut out = Value::absent();
    let keep = String::from("a.dll");
    // SAFETY: as above; `keep_named` reads `keep` for the call.
    unsafe {
        assert_eq!(
            guatiao_verified_remove(
                Str::new(&dir_text),
                None,
                core::ptr::null_mut(),
                alloc,
                &mut out
            ),
            Status::GUATIAO_ERR_NULL,
            "nothing is removed unasked"
        );
        assert_eq!(
            guatiao_verified_remove(
                Str::new(""),
                Some(keep_named),
                (&keep as *const String).cast_mut().cast(),
                alloc,
                &mut out
            ),
            Status::GUATIAO_ERR_BAD_VALUE
        );
        let missing = dir.join("missing").to_string_lossy().into_owned();
        assert_eq!(
            guatiao_verified_copies(Str::new(&missing), alloc, &mut out),
            Status::GUATIAO_ERR_NOT_FOUND
        );
        assert_eq!(
            guatiao_verified_remove(
                Str::new(&dir_text),
                Some(keep_named),
                (&keep as *const String).cast_mut().cast(),
                alloc,
                &mut out
            ),
            Status::GUATIAO_OK
        );
    }
    let report: &Map = TryAsRef::try_as_ref(&out).expect("a map");
    let removed: &List = report
        .get("removed")
        .and_then(|v| TryAsRef::try_as_ref(v))
        .expect("removed");
    let removed: Vec<&str> = removed
        .iter()
        .map(|v| TryAsRef::<str>::try_as_ref(v).unwrap())
        .collect();
    assert_eq!(removed, [b.to_string_lossy()]);
    let held: &List = report
        .get("held")
        .and_then(|v| TryAsRef::try_as_ref(v))
        .expect("held");
    assert!(held.is_empty());

    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "c-copy-load");
    let reg = c_registry();
    let mut seen = Seen::default();
    let copies = p.dir.join("copies").to_string_lossy().into_owned();
    let settings = c_settings(&mut seen, GUATIAO_PLACEMENT_COPY, 0, &copies);
    // SAFETY: a live registry and readable settings.
    assert_eq!(
        unsafe { guatiao_registry_set_verify(reg, &settings) },
        Status::GUATIAO_OK
    );
    let answer = c_load(reg, &p.library);
    let report: &Map = TryAsRef::try_as_ref(&answer).expect("a map");
    let verified: &Map = report
        .get("loaded")
        .and_then(|v| TryAsRef::<Map>::try_as_ref(v))
        .and_then(|l| l.get("verified"))
        .and_then(|v| TryAsRef::try_as_ref(v))
        .expect("a verified load says so");
    let bytes = std::fs::read(&p.library).unwrap();
    assert!(
        text(verified, "copy").contains(&hex_of(&bytes)),
        "the copy is named by its digest"
    );
    assert_eq!(verified.get("reused"), Some(&Value::from(false)));
    drop(answer);
    // SAFETY: live and used nowhere else.
    unsafe { guatiao_registry_free(reg) };
}

/// A source reads a library's own files through its host: plainly with no
/// `Verify`; with one, the check is shown each file as `Role::File` and the
/// bytes answered are the ones it was shown, even when the file is replaced
/// from inside the check; a refusal is `GUATIAO_ERR_REFUSED` in the check's
/// words, and nothing is answered once the registry is gone.
#[test]
fn a_library_reads_its_own_files_through_the_host_and_its_check() {
    let dir = scratch("read-file");
    let script = dir.join("lib.script");
    std::fs::write(&script, b"checked").unwrap();
    let mut registry = Registry::new("verified-host", "1.0");
    let host = registry.host();

    assert_eq!(
        &host.read_file(&script).expect("read plainly")[..],
        b"checked"
    );
    let missing = host
        .read_file(&dir.join("absent.script"))
        .expect_err("no such file");
    assert_eq!(missing.status, Status::GUATIAO_ERR_NOT_FOUND);
    assert!(!missing.message().is_empty(), "the system's words");

    type Shown = (Role, PathBuf, Vec<u8>, [u8; 32]);
    let seen: Arc<Mutex<Vec<Shown>>> = Arc::default();
    let shown = Arc::clone(&seen);
    let check = move |c: &guatiao::library::Checked<'_>| {
        shown
            .lock()
            .unwrap()
            .push((c.role, c.path.to_path_buf(), c.bytes.to_vec(), *c.sha256));
        // Replaced from inside the check: the bytes read are answered.
        std::fs::write(c.path, b"swapped").unwrap();
        if c.path.ends_with("refused.script") {
            Err("refused.script is not pinned".to_string())
        } else {
            Ok(())
        }
    };
    registry
        .set_verify(Some(Verify::new(
            Placement::Copy(dir.join("copies")),
            check,
        )))
        .expect("a copy is offered everywhere");
    assert_eq!(&host.read_file(&script).expect("checked")[..], b"checked");
    {
        let seen = seen.lock().unwrap();
        let (role, path, bytes, digest) = &seen[0];
        assert_eq!(*role, Role::File);
        assert_eq!(path, &script);
        assert_eq!(bytes, b"checked");
        assert_eq!(
            hex_of(b"checked"),
            digest
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
    }
    assert_eq!(
        std::fs::read(&script).unwrap(),
        b"swapped",
        "the swap happened"
    );

    let refused_file = dir.join("refused.script");
    std::fs::write(&refused_file, b"anything").unwrap();
    let refused = host.read_file(&refused_file).expect_err("refused");
    assert_eq!(refused.status, Status::GUATIAO_ERR_REFUSED);
    assert_eq!(refused.message(), "refused.script is not pinned");

    // A host scoped to some kinds reads through the same setting.
    let scoped = registry.host_scoped(&["greeter"]);
    assert_eq!(
        scoped.read_file(&refused_file).expect_err("refused").status,
        Status::GUATIAO_ERR_REFUSED
    );

    registry.set_verify(None).expect("off again");
    assert_eq!(
        &host.read_file(&refused_file).expect("plain again")[..],
        b"swapped"
    );
    drop(registry);
    assert_eq!(
        host.read_file(&script).expect_err("gone").status,
        Status::GUATIAO_ERR_GONE
    );
}

/// The raw `read_file` slot: a null `out` asks whether the host checks
/// what it reads and reads nothing; a null allocator and a path that is
/// not UTF-8 are refused, and `out` is written ABSENT first.
#[test]
fn the_read_file_slot_refuses_what_it_cannot_take() {
    let dir = scratch("read-file-slot");
    let file = dir.join("f.bin");
    std::fs::write(&file, [1u8, 2, 3]).unwrap();
    let mut registry = Registry::new("verified-host", "1.0");
    let host = registry.host();
    // SAFETY: a live block's descriptor, whose `services` is the table.
    let services = unsafe { *(*host.as_raw()).services };
    let read = services.read_file.expect("the slot is filled");
    let path = file.to_string_lossy().into_owned();
    let alloc = guatiao::value::alloc::Alloc::rust().as_raw();
    let mut err = guatiao::library::ProviderError::none();
    // SAFETY: the host's own slot; a null `out` is the case under test.
    let status = unsafe {
        read(
            services.ctx,
            Str::new(&path),
            alloc,
            core::ptr::null_mut(),
            &mut err,
        )
    };
    assert_eq!(status, Status::GUATIAO_ERR_NOT_FOUND, "no check is set");
    assert_eq!(host.checks_files(), Ok(false));
    let shown = Arc::new(Mutex::new(0usize));
    let counted = Arc::clone(&shown);
    registry
        .set_verify(Some(Verify::new(
            Placement::Copy(dir.join("copies")),
            move |_| {
                *counted.lock().unwrap() += 1;
                Ok(())
            },
        )))
        .unwrap();
    // SAFETY: as above.
    let status = unsafe {
        read(
            services.ctx,
            Str::new(""),
            core::ptr::null(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        )
    };
    assert_eq!(status, Status::GUATIAO_OK, "a check is set");
    assert_eq!(host.checks_files(), Ok(true));
    assert_eq!(*shown.lock().unwrap(), 0, "asking reads and shows nothing");
    registry.set_verify(None).unwrap();
    let mut out = Value::from(true);
    // SAFETY: as above, with a null allocator.
    let status = unsafe {
        read(
            services.ctx,
            Str::new(&path),
            core::ptr::null(),
            &mut out,
            &mut err,
        )
    };
    assert_eq!(status, Status::GUATIAO_ERR_ALLOC);
    assert_eq!(
        out.tag(),
        Ok(guatiao::Tag::GUATIAO_ABSENT),
        "out is written absent first"
    );
    let bad = [0xffu8, 0xfe];
    // SAFETY: as above; the path's bytes are not UTF-8.
    let status = unsafe {
        read(
            services.ctx,
            Str::from_raw_parts(bad.as_ptr(), bad.len()),
            alloc,
            &mut out,
            &mut err,
        )
    };
    assert_eq!(status, Status::GUATIAO_ERR_BAD_VALUE);
    // SAFETY: as above, every argument valid.
    let status = unsafe { read(services.ctx, Str::new(&path), alloc, &mut out, &mut err) };
    assert_eq!(status, Status::GUATIAO_OK);
    assert_eq!(TryAsRef::<[u8]>::try_as_ref(&out), Some(&[1u8, 2, 3][..]));
}

// --- the check's threads, and calls back into the registry --------------

use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use guatiao::exports::library::{
    GUATIAO_VERIFY_SAME_THREAD, HostRegistry, guatiao_registry_host, guatiao_registry_libraries,
};

/// What a C check shared with the threads that read: how many calls are
/// inside it now and at most, which threads called and released it, and
/// whether a call waits to be let go.
#[derive(Default)]
struct Threads {
    inside: AtomicUsize,
    most: AtomicUsize,
    calls: AtomicUsize,
    released: AtomicUsize,
    wait_for: AtomicUsize,
    hold: AtomicBool,
    callers: Mutex<Vec<std::thread::ThreadId>>,
    releaser: Mutex<Option<std::thread::ThreadId>>,
}

unsafe extern "C" fn threads_check(
    ctx: *mut core::ffi::c_void,
    _checked: *const VerifyChecked<'static>,
    _err: *mut ProviderError,
) -> Status {
    // SAFETY: the test's own `Threads`, alive until `release`.
    let t = unsafe { &*ctx.cast::<Threads>() };
    t.callers.lock().unwrap().push(std::thread::current().id());
    t.calls.fetch_add(1, Ordering::SeqCst);
    let now = t.inside.fetch_add(1, Ordering::SeqCst) + 1;
    t.most.fetch_max(now, Ordering::SeqCst);
    let until = std::time::Instant::now() + core::time::Duration::from_secs(10);
    // Waits for the others it was told to expect, or to be let go.
    while (t.most.load(Ordering::SeqCst) < t.wait_for.load(Ordering::SeqCst)
        || t.hold.load(Ordering::SeqCst))
        && std::time::Instant::now() < until
    {
        std::thread::yield_now();
    }
    t.inside.fetch_sub(1, Ordering::SeqCst);
    Status::GUATIAO_OK
}

unsafe extern "C" fn threads_release(ctx: *mut core::ffi::c_void) {
    // SAFETY: as above.
    let t = unsafe { &*ctx.cast::<Threads>() };
    *t.releaser.lock().unwrap() = Some(std::thread::current().id());
    t.released.fetch_add(1, Ordering::SeqCst);
}

fn threads_settings(t: &Threads, flags: u32) -> VerifySettings<'static> {
    VerifySettings {
        struct_size: size_of::<VerifySettings<'_>>() as u32,
        placement: GUATIAO_PLACEMENT_COPY,
        allow: 0,
        dir: Str::new("copies"),
        ctx: (t as *const Threads).cast_mut().cast(),
        check: Some(threads_check),
        release: Some(threads_release),
        flags,
    }
}

/// The host block of a C registry, as a library holds it.
fn c_host(reg: *mut HostRegistry) -> guatiao::library::Host {
    // SAFETY: a live registry; its block lives for the process.
    unsafe { guatiao::library::Host::from_raw(guatiao_registry_host(reg)) }.expect("a host")
}

/// A C host's check is called on whichever thread a source reads on, two
/// at once, and its `release` waits for the last read: it comes after
/// `guatiao_registry_set_verify` returned, on the reading thread.
#[test]
fn a_c_check_is_called_on_the_reading_threads_at_once_and_released_after_the_last() {
    let dir = scratch("c-threads");
    let file = dir.join("lib.script");
    std::fs::write(&file, b"script").unwrap();
    let reg = c_registry();
    let host = c_host(reg);
    let t = Box::leak(Box::new(Threads::default()));
    t.wait_for.store(2, Ordering::SeqCst);
    let settings = threads_settings(t, 0);
    // SAFETY: a live registry and readable settings; `t` outlives it.
    assert_eq!(
        unsafe { guatiao_registry_set_verify(reg, &settings) },
        Status::GUATIAO_OK
    );
    let readers: Vec<_> = (0..2)
        .map(|_| {
            let file = file.clone();
            std::thread::spawn(move || host.read_file(&file).map(|b| b.to_vec()))
        })
        .collect();
    let ids: Vec<_> = readers.iter().map(|r| r.thread().id()).collect();
    for reader in readers {
        assert_eq!(reader.join().unwrap().expect("accepted"), b"script");
    }
    assert_eq!(
        t.most.load(Ordering::SeqCst),
        2,
        "two calls were inside at once"
    );
    assert!(
        t.callers.lock().unwrap().iter().all(|c| ids.contains(c)),
        "each call came on its reader's thread"
    );

    // A read inside the check holds the setting past its clearing.
    t.wait_for.store(0, Ordering::SeqCst);
    t.hold.store(true, Ordering::SeqCst);
    let reader = {
        let file = file.clone();
        std::thread::spawn(move || host.read_file(&file).map(|b| b.to_vec()))
    };
    let reading = reader.thread().id();
    while t.inside.load(Ordering::SeqCst) == 0 {
        std::thread::yield_now();
    }
    // SAFETY: a live registry.
    assert_eq!(
        unsafe { guatiao_registry_set_verify(reg, core::ptr::null()) },
        Status::GUATIAO_OK
    );
    assert_eq!(
        t.released.load(Ordering::SeqCst),
        0,
        "cleared while a read is inside the check: not released yet"
    );
    t.hold.store(false, Ordering::SeqCst);
    assert_eq!(reader.join().unwrap().expect("accepted"), b"script");
    assert_eq!(t.released.load(Ordering::SeqCst), 1);
    assert_eq!(
        *t.releaser.lock().unwrap(),
        Some(reading),
        "released by the read that held it last"
    );
    // SAFETY: live and used nowhere else.
    unsafe { guatiao_registry_free(reg) };
}

/// Under `GUATIAO_VERIFY_SAME_THREAD` a read on another thread is refused
/// in words without the check being called, the setting is let go on the
/// host's thread, and that thread moves with the host's calls.
#[test]
fn a_same_thread_check_refuses_every_other_thread_and_follows_the_hosts_calls() {
    let dir = scratch("c-same-thread");
    let file = dir.join("lib.script");
    std::fs::write(&file, b"script").unwrap();
    let reg = c_registry();
    let host = c_host(reg);
    let t = Box::leak(Box::new(Threads::default()));
    let settings = threads_settings(t, GUATIAO_VERIFY_SAME_THREAD);
    // SAFETY: a live registry and readable settings; `t` outlives it.
    assert_eq!(
        unsafe { guatiao_registry_set_verify(reg, &settings) },
        Status::GUATIAO_OK
    );
    let elsewhere = {
        let file = file.clone();
        std::thread::spawn(move || host.read_file(&file).map(|b| b.to_vec()))
            .join()
            .unwrap()
    };
    let refused = elsewhere.expect_err("another thread");
    assert_eq!(refused.status, Status::GUATIAO_ERR_REFUSED);
    assert!(
        refused.message().contains("own thread"),
        "{}",
        refused.message()
    );
    assert_eq!(
        t.calls.load(Ordering::SeqCst),
        0,
        "the check was never called"
    );
    assert_eq!(
        &host.read_file(&file).expect("its own thread")[..],
        b"script"
    );
    assert_eq!(t.calls.load(Ordering::SeqCst), 1);

    // The host calls its registry from another thread now: that thread is
    // the check's, and the first is not.
    let reg_at = reg as usize;
    let moved = {
        let file = file.clone();
        std::thread::spawn(move || {
            let reg = reg_at as *mut HostRegistry;
            let mut out = Value::absent();
            // SAFETY: a live registry, used by this thread alone meanwhile.
            let status = unsafe {
                guatiao_registry_libraries(reg, guatiao::Alloc::rust().as_raw(), &mut out)
            };
            assert_eq!(status, Status::GUATIAO_OK);
            host.read_file(&file).map(|b| b.to_vec())
        })
        .join()
        .unwrap()
    };
    assert_eq!(moved.expect("the host's thread now"), b"script");
    assert_eq!(
        host.read_file(&file)
            .expect_err("no longer its thread")
            .status,
        Status::GUATIAO_ERR_REFUSED
    );
    let mut out = Value::absent();
    // SAFETY: a live registry.
    unsafe { guatiao_registry_libraries(reg, guatiao::Alloc::rust().as_raw(), &mut out) };
    assert_eq!(&host.read_file(&file).expect("back here")[..], b"script");

    // SAFETY: a live registry.
    assert_eq!(
        unsafe { guatiao_registry_set_verify(reg, core::ptr::null()) },
        Status::GUATIAO_OK
    );
    assert_eq!(t.released.load(Ordering::SeqCst), 1, "released at once");
    assert_eq!(
        *t.releaser.lock().unwrap(),
        Some(std::thread::current().id()),
        "on the host's thread"
    );
    // SAFETY: live and used nowhere else.
    unsafe { guatiao_registry_free(reg) };
}

/// What a check and a release calling their own registry were answered.
struct Reentry {
    reg: *mut HostRegistry,
    from_check: Mutex<Vec<Status>>,
    from_release: Mutex<Vec<Status>>,
}

unsafe extern "C" fn reentering_check(
    ctx: *mut core::ffi::c_void,
    _checked: *const VerifyChecked<'static>,
    _err: *mut ProviderError,
) -> Status {
    // SAFETY: the test's own `Reentry`.
    let r = unsafe { &*ctx.cast::<Reentry>() };
    let mut out = Value::absent();
    // SAFETY: the registry is live; the call is the case under test.
    let listed =
        unsafe { guatiao_registry_libraries(r.reg, guatiao::Alloc::rust().as_raw(), &mut out) };
    // SAFETY: as above.
    let cleared = unsafe { guatiao_registry_set_verify(r.reg, core::ptr::null()) };
    r.from_check.lock().unwrap().extend([listed, cleared]);
    Status::GUATIAO_OK
}

unsafe extern "C" fn reentering_release(ctx: *mut core::ffi::c_void) {
    // SAFETY: as above.
    let r = unsafe { &*ctx.cast::<Reentry>() };
    let mut out = Value::absent();
    // SAFETY: as above.
    let listed =
        unsafe { guatiao_registry_libraries(r.reg, guatiao::Alloc::rust().as_raw(), &mut out) };
    r.from_release.lock().unwrap().push(listed);
}

/// A check calling its own registry during a load, and a `release` calling
/// it while the setting is replaced, are answered `GUATIAO_ERR_BUSY`: the
/// call holding the registry is never aliased.
#[test]
fn a_check_or_release_calling_its_own_registry_is_answered_busy() {
    let reg = c_registry();
    let r = Box::leak(Box::new(Reentry {
        reg,
        from_check: Mutex::new(Vec::new()),
        from_release: Mutex::new(Vec::new()),
    }));
    let (placement_held, dir_held) = c_held("c-reentry-copies");
    let settings = VerifySettings {
        struct_size: size_of::<VerifySettings<'_>>() as u32,
        placement: placement_held,
        allow: 0,
        dir: Str::new(&dir_held),
        ctx: (r as *const Reentry).cast_mut().cast(),
        check: Some(reentering_check),
        release: Some(reentering_release),
        flags: 0,
    };
    // SAFETY: a live registry and readable settings; `r` outlives it.
    assert_eq!(
        unsafe { guatiao_registry_set_verify(reg, &settings) },
        Status::GUATIAO_OK
    );
    if let Some(cc) = compiler() {
        let p = pair(&cc, "c-reentry");
        let answer = c_load(reg, &p.library);
        let report: &Map = TryAsRef::try_as_ref(&answer).expect("a map");
        assert!(report.get("loaded").is_some(), "the check accepted it");
        assert_eq!(
            *r.from_check.lock().unwrap(),
            [Status::GUATIAO_ERR_BUSY, Status::GUATIAO_ERR_BUSY],
            "the check reached a registry that was loading"
        );
    }
    // SAFETY: a live registry.
    assert_eq!(
        unsafe { guatiao_registry_set_verify(reg, core::ptr::null()) },
        Status::GUATIAO_OK
    );
    assert_eq!(
        *r.from_release.lock().unwrap(),
        [Status::GUATIAO_ERR_BUSY],
        "the release reached a registry still being set"
    );
    // SAFETY: live and used nowhere else.
    unsafe { guatiao_registry_free(reg) };
}

/// A file that is not a regular one (a device, a FIFO) is refused before
/// it is read, never read to an end that may not come nor shown empty.
#[test]
fn a_file_that_is_not_a_regular_one_is_refused_unread() {
    let dir = scratch("not-regular");
    let mut registry = Registry::new("verified-host", "1.0");
    let host = registry.host();
    let shown = Arc::new(Mutex::new(0usize));
    let counted = Arc::clone(&shown);
    registry
        .set_verify(Some(Verify::new(
            Placement::Copy(dir.join("copies")),
            move |_| {
                *counted.lock().unwrap() += 1;
                Ok(())
            },
        )))
        .unwrap();
    #[cfg(windows)]
    let special = PathBuf::from(r"\\.\NUL");
    #[cfg(unix)]
    let special = {
        let fifo = dir.join("fifo");
        let made = std::process::Command::new("mkfifo").arg(&fifo).status();
        assert!(made.is_ok_and(|s| s.success()), "mkfifo makes the FIFO");
        fifo
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let at = special.clone();
    std::thread::spawn(move || {
        let _ = tx.send(host.read_file(&at).map(|b| b.to_vec()));
    });
    let answer = rx
        .recv_timeout(core::time::Duration::from_secs(20))
        .expect("answered rather than waiting on the file");
    let refused = answer.expect_err("not a regular file");
    assert_eq!(refused.status, Status::GUATIAO_ERR_NOT_FOUND);
    assert_eq!(*shown.lock().unwrap(), 0, "nothing was shown to the check");
    match registry.load_file(&special) {
        Err(LoadError::Unverifiable { .. } | LoadError::Open { .. }) => {}
        Err(other) => panic!("a load names why it cannot read it, got {other}"),
        Ok(other) => panic!("not a library, got {other:?}"),
    }
    assert_eq!(*shown.lock().unwrap(), 0);
}

/// A relative path is shown to the check made absolute, and a copy
/// directory named relative to the current directory is kept absolute.
#[test]
fn relative_paths_are_made_absolute_before_they_are_shown_or_kept() {
    let dir = scratch("relative");
    let file = dir.join("lib.script");
    std::fs::write(&file, b"script").unwrap();
    let here = std::env::current_dir().unwrap();
    let relative = pathdiff(&file, &here);
    assert!(relative.is_relative());
    let mut registry = Registry::new("verified-host", "1.0");
    let host = registry.host();
    let seen: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
    let saw = Arc::clone(&seen);
    let copies = pathdiff(&dir.join("copies"), &here);
    registry
        .set_verify(Some(Verify::new(Placement::Copy(copies), move |c| {
            saw.lock().unwrap().push(c.path.to_path_buf());
            Ok(())
        })))
        .unwrap();
    assert_eq!(&host.read_file(&relative).expect("read")[..], b"script");
    let shown = seen.lock().unwrap()[0].clone();
    assert!(shown.is_absolute(), "{}", shown.display());
    assert_eq!(
        std::fs::canonicalize(&shown).unwrap(),
        std::fs::canonicalize(&file).unwrap()
    );
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "relative-copy");
    let loaded = registry.load_file(&p.library).unwrap().loaded().unwrap();
    let copy = loaded.verified().unwrap().copy.clone().expect("a copy");
    assert!(copy.is_absolute(), "{}", copy.display());
}

/// `path` relative to `base`, through `..` where needed.
fn pathdiff(path: &Path, base: &Path) -> PathBuf {
    let path: Vec<_> = path.components().collect();
    let base: Vec<_> = base.components().collect();
    let common = path.iter().zip(&base).take_while(|(a, b)| a == b).count();
    assert!(common > 0, "on one volume");
    let mut out = PathBuf::new();
    for _ in common..base.len() {
        out.push("..");
    }
    for part in &path[common..] {
        out.push(part);
    }
    out
}

// --- the copy directory: links, junctions, owners and leftovers ---------

/// Makes `link` a link to the directory `target`: a junction on Windows
/// (no privilege needed), a symbolic link elsewhere.
fn link_dir(target: &Path, link: &Path) {
    #[cfg(windows)]
    {
        // cmd reads a `/segment` of a forward-slash path as a switch.
        let back = |p: &Path| p.to_string_lossy().replace('/', "\\");
        let made = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(back(link))
            .arg(back(target))
            .output()
            .expect("cmd runs");
        assert!(
            made.status.success(),
            "mklink /J: {}",
            String::from_utf8_lossy(&made.stderr)
        );
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("a symbolic link");
}

/// A `<hex>` that is a link or a junction is never listed, never removed
/// through, and never placed into, whatever the host allows.
#[test]
fn copies_never_follow_a_link_or_a_junction_at_a_digest() {
    let dir = scratch("copy-links");
    let copies = dir.join("copies");
    std::fs::create_dir_all(&copies).unwrap();
    let elsewhere = dir.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let victim = elsewhere.join("victim.txt");
    std::fs::write(&victim, b"not a copy").unwrap();
    link_dir(&elsewhere, &copies.join(hex_of(b"anything")));

    assert!(
        guatiao::library::verified::copies(&copies)
            .unwrap()
            .is_empty()
    );
    let removal = guatiao::library::verified::remove_copies(&copies, |_| false).unwrap();
    assert!(removal.removed.is_empty(), "{:?}", removal.removed);
    assert!(victim.exists(), "nothing was removed through the link");

    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "copy-linked-digest");
    let bytes = std::fs::read(&p.library).unwrap();
    let held = p.dir.join("held");
    std::fs::create_dir_all(&held).unwrap();
    std::fs::write(held.join(library_name("library")), &bytes).unwrap();
    let copies = p.dir.join("copies");
    std::fs::create_dir_all(&copies).unwrap();
    link_dir(&held, &copies.join(hex_of(&bytes)));
    for shared in [false, true] {
        let mut verify = Verify::new(Placement::Copy(copies.clone()), |_| Ok(()));
        if shared {
            verify = verify.allow(Allowance::SharedCopyDir);
        }
        let mut registry = Registry::new("verified-load-links", "1.0");
        registry.set_verify(Some(verify)).unwrap();
        match registry.load_file(&p.library) {
            Err(LoadError::Unverifiable { reason, .. }) => {
                assert!(reason.contains("link or a junction"), "{reason}");
            }
            other => panic!("shared {shared}: expected unverifiable, got {other:?}"),
        }
    }
    assert!(ran(&p.marker).is_empty(), "nothing ran");
}

/// Windows: a copy directory whose access list lets another account add to
/// it, or that is a junction, is refused naming `shared-copy-dir`; allowed,
/// the copy loads reporting it.
#[cfg(windows)]
#[test]
fn a_windows_copy_directory_others_may_write_is_unverifiable_unless_allowed() {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "copy-acl");
    let dir = p.dir.join("copies");
    std::fs::create_dir_all(&dir).unwrap();
    // `Users` may add files and directories, inherited below.
    let granted = std::process::Command::new("icacls")
        .arg(&dir)
        .args(["/grant", "*S-1-5-32-545:(OI)(CI)(W)"])
        .output()
        .expect("icacls runs");
    assert!(
        granted.status.success(),
        "{}",
        String::from_utf8_lossy(&granted.stdout)
    );

    let mut strict = verifying_as(Placement::Copy(dir.clone()), |_| Ok(()));
    match strict.load_file(&p.library) {
        Err(LoadError::Unverifiable { reason, .. }) => {
            assert!(reason.contains("`shared-copy-dir`"), "{reason}");
            assert!(
                reason.contains("S-1-5-32-545"),
                "names the account: {reason}"
            );
        }
        other => panic!("expected unverifiable, got {other:?}"),
    }
    assert!(ran(&p.marker).is_empty());

    let mut registry = Registry::new("verified-load-acl", "1.0");
    registry
        .set_verify(Some(
            Verify::new(Placement::Copy(dir), |_| Ok(())).allow(Allowance::SharedCopyDir),
        ))
        .unwrap();
    let loaded = registry.load_file(&p.library).unwrap().loaded().unwrap();
    let mut want = vec![Allowance::SharedCopyDir];
    want.extend(strict_allowances());
    assert_eq!(loaded.verified().unwrap().allowances, want);
    assert_eq!(ran(&p.marker), ["verified_checked"]);
    drop(registry);

    // A directory the placement makes inherits nothing from a shared parent.
    let r = pair(&cc, "copy-fresh");
    let open = r.dir.join("open");
    std::fs::create_dir_all(&open).unwrap();
    let granted = std::process::Command::new("icacls")
        .arg(&open)
        .args(["/grant", "*S-1-5-32-545:(OI)(CI)(W)"])
        .output()
        .expect("icacls runs");
    assert!(granted.status.success());
    let mut fresh = verifying_as(Placement::Copy(open.join("copies")), |_| Ok(()));
    let loaded = fresh.load_file(&r.library).unwrap().loaded().unwrap();
    assert!(
        loaded.verified().unwrap().allowances.is_empty(),
        "a directory it made is its own"
    );
    drop(fresh);

    // A junction as the copy directory itself.
    let q = pair(&cc, "copy-junction");
    let real = q.dir.join("real-copies");
    std::fs::create_dir_all(&real).unwrap();
    let junction = q.dir.join("copies");
    link_dir(&real, &junction);
    let mut strict = verifying_as(Placement::Copy(junction), |_| Ok(()));
    match strict.load_file(&q.library) {
        Err(LoadError::Unverifiable { reason, .. }) => {
            assert!(reason.contains("junction"), "{reason}");
            assert!(reason.contains("`shared-copy-dir`"), "{reason}");
        }
        other => panic!("expected unverifiable, got {other:?}"),
    }
    assert!(ran(&q.marker).is_empty());
}

/// Windows: a copy directory whose parent another account may delete
/// children of (so it could swap the directory) is refused naming the
/// parent and `shared-copy-dir`; allowed, it loads reporting it. A parent
/// others may only add to is no swap, and passes.
#[cfg(windows)]
#[test]
fn a_windows_copy_directory_is_judged_with_every_directory_above_it() {
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "copy-above");
    let above = p.dir.join("above");
    let dir = above.join("copies");
    std::fs::create_dir_all(&dir).unwrap();
    let grant = |what: &str| {
        let granted = std::process::Command::new("icacls")
            .arg(&above)
            .args(["/grant", what])
            .output()
            .expect("icacls runs");
        assert!(
            granted.status.success(),
            "{}",
            String::from_utf8_lossy(&granted.stdout)
        );
    };

    // OWNER RIGHTS is the parent's owner, which is this account; and adding
    // to the parent replaces nothing.
    grant("*S-1-3-4:(OI)(CI)F");
    grant("*S-1-5-32-545:(W)");
    let mut adding = verifying_as(Placement::Copy(dir.clone()), |_| Ok(()));
    let loaded = adding.load_file(&p.library).unwrap().loaded().unwrap();
    assert!(loaded.verified().unwrap().allowances.is_empty());
    drop(adding);
    std::fs::remove_file(&p.marker).unwrap();

    grant("*S-1-5-32-545:(DC)");
    let mut strict = verifying_as(Placement::Copy(dir.clone()), |_| Ok(()));
    match strict.load_file(&p.library) {
        Err(LoadError::Unverifiable { reason, .. }) => {
            assert!(reason.contains("lies under"), "{reason}");
            assert!(reason.contains("above"), "{reason}");
            assert!(reason.contains("`shared-copy-dir`"), "{reason}");
        }
        other => panic!("expected unverifiable, got {other:?}"),
    }
    assert!(ran(&p.marker).is_empty());

    let mut registry = Registry::new("verified-load-above", "1.0");
    registry
        .set_verify(Some(
            Verify::new(Placement::Copy(dir), |_| Ok(())).allow(Allowance::SharedCopyDir),
        ))
        .unwrap();
    let loaded = registry.load_file(&p.library).unwrap().loaded().unwrap();
    assert_eq!(
        loaded.verified().unwrap().allowances,
        [Allowance::SharedCopyDir]
    );
}

/// Unix: a copy directory under a directory another account may write
/// (and that is not sticky) is refused; under a sticky one (as `/tmp`) it
/// is not. A reused copy another account may write is replaced.
#[cfg(unix)]
#[test]
fn a_unix_copy_directory_is_judged_with_every_directory_above_it() {
    use std::os::unix::fs::PermissionsExt as _;
    let Some(cc) = compiler() else { return };
    let p = pair(&cc, "copy-above");
    let open = p.dir.join("open");
    std::fs::create_dir_all(&open).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).unwrap();
    let dir = open.join("copies");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut strict = verifying_as(Placement::Copy(dir.clone()), |_| Ok(()));
    match strict.load_file(&p.library) {
        Err(LoadError::Unverifiable { reason, .. }) => {
            assert!(reason.contains("lies under"), "{reason}");
            assert!(reason.contains("`shared-copy-dir`"), "{reason}");
        }
        other => panic!("expected unverifiable, got {other:?}"),
    }
    assert!(ran(&p.marker).is_empty());

    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o1777)).unwrap();
    let mut sticky = verifying_as(Placement::Copy(dir.clone()), |_| Ok(()));
    let loaded = sticky.load_file(&p.library).unwrap().loaded().unwrap();
    assert_eq!(
        loaded.verified().unwrap().allowances,
        strict_allowances(),
        "sticky is safe"
    );
    let copy = loaded.verified().unwrap().copy.clone().unwrap();
    drop(sticky);

    // The copy made writable by others since: replaced, not reused.
    std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o666)).unwrap();
    let mut again = verifying_as(Placement::Copy(dir), |_| Ok(()));
    let loaded = again.load_file(&p.library).unwrap().loaded().unwrap();
    assert!(
        !loaded.verified().unwrap().reused,
        "a loose copy is replaced"
    );
    let mode = std::fs::metadata(&copy).unwrap().permissions().mode() & 0o777;
    assert_eq!(
        mode & 0o022,
        0,
        "written afresh for its owner alone ({mode:o})"
    );
}

/// A writer that died leaves its half-written copy; `remove_unfinished`
/// removes those older than asked, and nothing else.
#[test]
fn unfinished_copies_are_removed_once_old_enough() {
    let dir = scratch("unfinished").join("copies");
    let kept = plant_copy(&dir, "a.dll", b"library a");
    let inner = kept.parent().unwrap().to_path_buf();
    let old = inner.join(".a.dll.1-2-0.tmp");
    let fresh = inner.join(".a.dll.3-4-0.tmp");
    std::fs::write(&old, b"half").unwrap();
    std::fs::write(&fresh, b"half").unwrap();
    let an_hour_ago = std::time::SystemTime::now() - core::time::Duration::from_secs(3600);
    std::fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(an_hour_ago)
        .unwrap();
    let lonely = dir.join(hex_of(b"nothing else"));
    std::fs::create_dir_all(&lonely).unwrap();
    let lonely_temp = lonely.join(".b.dll.5-6-0.tmp");
    std::fs::write(&lonely_temp, b"half").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&lonely_temp)
        .unwrap()
        .set_modified(an_hour_ago)
        .unwrap();

    let removal =
        guatiao::library::verified::remove_unfinished(&dir, core::time::Duration::from_secs(600))
            .unwrap();
    let mut removed = removal.removed.clone();
    removed.sort();
    let mut expected = vec![old.clone(), lonely_temp.clone()];
    expected.sort();
    assert_eq!(removed, expected);
    assert!(
        kept.exists() && fresh.exists(),
        "the copy and a fresh write stay"
    );
    assert!(!lonely.exists(), "a digest left empty goes");
    assert_eq!(guatiao::library::verified::copies(&dir).unwrap().len(), 1);

    use guatiao::exports::library::guatiao_verified_remove_unfinished;
    let dir_text = dir.to_string_lossy().into_owned();
    let mut out = Value::absent();
    // SAFETY: a readable name, the crate's allocator, a writable answer.
    let status = unsafe {
        guatiao_verified_remove_unfinished(
            Str::new(&dir_text),
            0,
            guatiao::Alloc::rust().as_raw(),
            &mut out,
        )
    };
    assert_eq!(status, Status::GUATIAO_OK);
    let report: &Map = TryAsRef::try_as_ref(&out).expect("a map");
    let removed: &List = report
        .get("removed")
        .and_then(|v| TryAsRef::try_as_ref(v))
        .expect("removed");
    assert_eq!(removed.len(), 1, "the fresh one, at an age of zero");
    assert!(kept.exists());
    // SAFETY: as above, an empty name.
    let status = unsafe {
        guatiao_verified_remove_unfinished(
            Str::new(""),
            0,
            guatiao::Alloc::rust().as_raw(),
            &mut out,
        )
    };
    assert_eq!(status, Status::GUATIAO_ERR_BAD_VALUE);
}
