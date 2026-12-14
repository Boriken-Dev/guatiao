// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Verified loading: the modules of a library written in Python are read
//! through its host, so the host's check is shown the bytes that run, and
//! a refusal runs nothing.
//!
//! The bridge is this crate's cdylib, which `cargo test` does not build:
//! `cargo build` first, or these state a skip.

extern crate alloc;

use alloc::sync::Arc;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use greeter_kind::Greeter;
use guatiao::library::{Checked, Placement, Registry, Verify};
use guatiao::value::convert::TryAsRef;
use guatiao::{List, Map};

#[path = "../../../testing/artifacts.rs"]
mod artifacts;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn text_list(items: &[PathBuf]) -> List {
    let mut list = List::new();
    for item in items {
        list.push(item.to_string_lossy().as_ref());
    }
    list
}

/// On Windows, the Python installation the bridge's `python3.dll` is
/// mapped from: the first directory on `PATH` holding it beside a `Lib`.
fn python_home() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .find(|dir| dir.join("python3.dll").is_file() && dir.join("Lib").is_dir())
}

/// The interpreter is the process's: the cases take turns.
static TURN: Mutex<()> = Mutex::new(());

fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("verified-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A library `id` in `dir`: the module `id`, which imports `id_words`, each
/// writing a marker file beside the library when it runs.
fn put(dir: &Path, id: &str, version_in_manifest: bool) {
    let marker = |name: &str| {
        format!(
            "{:?}",
            dir.join(format!("{id}.{name}.ran")).display().to_string()
        )
    };
    std::fs::write(
        dir.join(format!("{id}_words.py")),
        format!("open({}, 'w').close()\nWORD = 'checked'\n", marker("words")),
    )
    .unwrap();
    std::fs::write(
        dir.join(format!("{id}.py")),
        format!(
            "open({}, 'w').close()\n\
             from greeter_kind import Greeter\n\
             from guatiao import provide\n\
             import {id}_words\n\
             __version__ = '1.0.0'\n\
             __all__ = ['Checked']\n\
             class Checked(provide.Provider, Greeter):\n\
             \x20   def greet(self, name):\n\
             \x20       return {{'greeting': {id}_words.WORD + ' ' + name}}\n",
            marker("main")
        ),
    )
    .unwrap();
    let version = if version_in_manifest {
        "version = \"1.0.0\"\n"
    } else {
        ""
    };
    std::fs::write(
        dir.join(format!("{id}.guatiao")),
        format!(
            "type = \"python\"\nmodule = \"{id}\"\n{version}kinds = [\"greeter\"]\npaths = [\".\"]\n"
        ),
    )
    .unwrap();
}

/// No `__pycache__` or `.pyc` where the library lives: importing it writes nothing there.
fn no_bytecode(dir: &Path) {
    assert!(
        !dir.join("__pycache__").exists(),
        "bytecode was cached beside the library"
    );
    let pyc = std::fs::read_dir(dir).unwrap().filter_map(Result::ok);
    assert!(
        pyc.filter(|e| e.path().extension().is_some_and(|x| x == "pyc"))
            .count()
            == 0
    );
}

fn ran(dir: &Path, id: &str, which: &str) -> bool {
    dir.join(format!("{id}.{which}.ran")).exists()
}

/// A registry with the bridge added, checking when `check` is given.
fn host(dir: &Path, id: &str, check: Option<Check>) -> Option<Registry> {
    let bridge = artifacts::library("guatiao_source_py")?;
    let mut registry = Registry::new("verified-py", "1.0");
    if let Some(check) = check {
        registry
            .set_verify(Some(Verify::new(
                Placement::Copy(dir.join("copies")),
                check,
            )))
            .expect("a copy is offered everywhere");
    }
    let mut config = Map::new();
    config.set("manifests", text_list(&[dir.join(format!("{id}.guatiao"))]));
    config.set(
        "paths",
        text_list(&[
            repo().join("bindings/python/guatiao/src"),
            repo().join("examples/greeter_kind/python"),
        ]),
    );
    if cfg!(windows) {
        let home = python_home().expect("a Python installation on PATH, as the bridge built on");
        config.set("import_dirs", text_list(&[home]));
    }
    registry
        .add_source_file(&bridge, &config)
        .unwrap_or_else(|e| panic!("the bridge was refused: {e}"));
    Some(registry)
}

type Check = Box<dyn Fn(&Checked<'_>) -> Result<(), String> + Send + Sync>;

type Seen = Arc<Mutex<Vec<String>>>;

/// A check that records `role:file` for each file shown, replaces the file
/// named `swap` with text that is not Python from inside itself, and
/// refuses the one named `refuse`.
fn checking(swap: &'static str, refuse: &'static str) -> (Check, Seen) {
    let seen: Seen = Arc::default();
    let shown = Arc::clone(&seen);
    let check = move |c: &Checked<'_>| {
        let name = c.path.file_name().unwrap().to_string_lossy().into_owned();
        shown
            .lock()
            .unwrap()
            .push(format!("{:?}:{name}", c.role).to_lowercase());
        if name == swap {
            std::fs::write(c.path, b"this is not ( python").unwrap();
        }
        if name == refuse {
            return Err(format!("{name} is not pinned"));
        }
        Ok(())
    };
    (Box::new(check), seen)
}

fn greeting(registry: &Registry, key: &str) -> String {
    let greeter = registry
        .offer::<dyn Greeter>(key)
        .expect("served")
        .expect("as the trait")
        .shared()
        .expect("an instance");
    let answer = greeter.greet("ana").expect("greeted");
    answer
        .get("greeting")
        .and_then(TryAsRef::<str>::try_as_ref)
        .expect("a greeting")
        .to_string()
}

/// A module the library imports is replaced inside the check, and the
/// module that runs is the one the check was shown.
#[test]
fn a_module_runs_the_bytes_its_check_was_shown() {
    let _turn = turn();
    let dir = scratch("swap");
    let id = "vl_swap";
    put(&dir, id, true);
    let (check, seen) = checking("vl_swap_words.py", "");
    let Some(mut registry) = host(&dir, id, Some(check)) else {
        println!("skipped: the bridge is not built beside this test; `cargo build` first");
        return;
    };
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    assert_eq!(greeting(&registry, "vl_swap_checked"), "checked ana");
    assert_eq!(
        std::fs::read(dir.join("vl_swap_words.py")).unwrap(),
        b"this is not ( python",
        "the module was replaced inside the check"
    );
    let seen = seen.lock().unwrap();
    for file in [
        "file:vl_swap.guatiao",
        "file:vl_swap.py",
        "file:vl_swap_words.py",
    ] {
        assert!(seen.iter().any(|s| s == file), "{file}: {seen:?}");
    }
    drop(seen);
    assert!(ran(&dir, id, "main") && ran(&dir, id, "words"));
    no_bytecode(&dir);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A module the check refuses is never executed, whether the library's own
/// or one it imports, and a version read from the source at listing is
/// shown to the check as well.
#[test]
fn a_module_the_check_refuses_never_runs() {
    let _turn = turn();
    for (case, refused, manifest_version) in [
        ("words", "vl_refused_words.py", true),
        ("main", "vl_refused.py", true),
        ("listing", "vl_refused.py", false),
    ] {
        let dir = scratch(&format!("refused-{case}"));
        let id = "vl_refused";
        put(&dir, id, manifest_version);
        let (check, _) = checking("", refused);
        let Some(mut registry) = host(&dir, id, Some(check)) else {
            println!("skipped: the bridge is not built beside this test; `cargo build` first");
            return;
        };
        let changed = registry.refresh();
        assert!(changed.loaded.is_empty(), "{case}: {changed:?}");
        let words = format!("{refused} is not pinned");
        assert!(
            changed.refused.iter().any(|r| r.reason.contains(&words)),
            "{case}: {changed:?}"
        );
        // Nothing the refused file holds ran; what ran before it may have.
        assert!(
            !ran(
                &dir,
                id,
                if refused.ends_with("_words.py") {
                    "words"
                } else {
                    "main"
                }
            ),
            "{case}: the refused module ran"
        );
        if case == "listing" {
            assert!(!ran(&dir, id, "words"), "{case}: nothing ran");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A compiled extension module planted beside a checked module, which the
/// interpreter would take first, is refused while a check is set: it runs
/// by its path, never as the bytes a check is shown.
#[test]
fn a_compiled_module_under_the_library_is_refused_while_checking() {
    let _turn = turn();
    let dir = scratch("extension");
    let id = "vl_ext";
    put(&dir, id, true);
    let suffix = if cfg!(windows) { "pyd" } else { "so" };
    let planted = format!("{id}_words.{suffix}");
    std::fs::write(dir.join(&planted), b"not a real extension").unwrap();
    let (check, seen) = checking("", "");
    let Some(mut registry) = host(&dir, id, Some(check)) else {
        println!("skipped: the bridge is not built beside this test; `cargo build` first");
        return;
    };
    let changed = registry.refresh();
    assert!(changed.loaded.is_empty(), "{changed:?}");
    assert!(
        changed.refused.iter().any(|r| r.reason.contains(&planted)
            && r.reason
                .contains("refused while the host checks the files it reads")),
        "{changed:?}"
    );
    assert!(
        !ran(&dir, id, "words"),
        "the checked module was not imported either"
    );
    assert!(
        !seen.lock().unwrap().iter().any(|s| s.ends_with(&planted)),
        "a file that cannot be served from its bytes is not shown as if it could"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A sourceless `.pyc` under the library is read through the host: the
/// check is shown it and the bytes it accepts are the ones that run; one it
/// refuses never runs.
#[test]
fn a_sourceless_module_is_shown_to_the_check() {
    let _turn = turn();
    let Some(python) = python_program() else {
        println!("skipped: no Python program to compile the bytecode with");
        return;
    };
    for refuse in [false, true] {
        let dir = scratch(&format!("pyc-{refuse}"));
        let id = if refuse { "vl_pycr" } else { "vl_pyc" };
        put(&dir, id, true);
        let source = dir.join(format!("{id}_words.py"));
        let compiled = dir.join(format!("{id}_words.pyc"));
        let made = std::process::Command::new(&python)
            .args(["-I", "-c", "import py_compile, sys; py_compile.compile(sys.argv[1], cfile=sys.argv[2], doraise=True)"])
            .arg(&source)
            .arg(&compiled)
            .status()
            .expect("Python runs");
        assert!(made.success(), "py_compile");
        std::fs::remove_file(&source).unwrap();
        let words = format!("{id}_words.pyc");
        let refused: &'static str = if refuse {
            Box::leak(words.clone().into_boxed_str())
        } else {
            ""
        };
        let (check, seen) = checking("", refused);
        let Some(mut registry) = host(&dir, id, Some(check)) else {
            println!("skipped: the bridge is not built beside this test; `cargo build` first");
            return;
        };
        let changed = registry.refresh();
        assert!(
            seen.lock()
                .unwrap()
                .iter()
                .any(|s| *s == format!("file:{words}")),
            "refuse {refuse}: {:?}",
            seen.lock().unwrap()
        );
        if refuse {
            assert!(changed.loaded.is_empty(), "{changed:?}");
            assert!(
                changed
                    .refused
                    .iter()
                    .any(|r| r.reason.contains(&format!("{words} is not pinned"))),
                "{changed:?}"
            );
            assert!(!ran(&dir, id, "words"), "the refused bytecode ran");
        } else {
            assert!(changed.refused.is_empty(), "{changed:?}");
            assert_eq!(greeting(&registry, "vl_pyc_checked"), "checked ana");
            assert!(ran(&dir, id, "words"));
        }
        drop(registry);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A module under the library that is a link to a file elsewhere is the
/// library's: read through the host and shown to the check, never imported
/// past it.
#[test]
fn a_linked_module_is_shown_to_the_check() {
    let _turn = turn();
    let dir = scratch("linked");
    let id = "vl_link";
    put(&dir, id, true);
    let outside = scratch("linked-outside");
    let words = format!("{id}_words.py");
    std::fs::rename(dir.join(&words), outside.join(&words)).unwrap();
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(outside.join(&words), dir.join(&words));
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_file(outside.join(&words), dir.join(&words));
    if let Err(e) = linked {
        println!("skipped: this account cannot make a symbolic link here ({e})");
        return;
    }
    let (check, seen) = checking("", "vl_link_words.py");
    let Some(mut registry) = host(&dir, id, Some(check)) else {
        println!("skipped: the bridge is not built beside this test; `cargo build` first");
        return;
    };
    let changed = registry.refresh();
    assert!(changed.loaded.is_empty(), "{changed:?}");
    assert!(
        changed
            .refused
            .iter()
            .any(|r| r.reason.contains("vl_link_words.py is not pinned")),
        "{changed:?}"
    );
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .any(|s| s == "file:vl_link_words.py")
    );
    assert!(!ran(&dir, id, "words"), "the linked module ran unchecked");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}

/// The Python program of the installation the bridge runs: beside
/// `python3.dll` on Windows, `PYO3_PYTHON` or `python3` elsewhere.
fn python_program() -> Option<PathBuf> {
    if cfg!(windows) {
        return python_home().map(|home| home.join("python.exe"));
    }
    Some(
        std::env::var_os("PYO3_PYTHON")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("python3")),
    )
}

/// With no check set the library loads and runs as it always did.
#[test]
fn without_a_check_the_library_imports_as_ever() {
    let _turn = turn();
    let dir = scratch("unset");
    let id = "vl_unset";
    put(&dir, id, true);
    let Some(mut registry) = host(&dir, id, None) else {
        println!("skipped: the bridge is not built beside this test; `cargo build` first");
        return;
    };
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    assert_eq!(greeting(&registry, "vl_unset_checked"), "checked ana");
    assert!(ran(&dir, id, "main") && ran(&dir, id, "words"));
    no_bytecode(&dir);
    let _ = std::fs::remove_dir_all(&dir);
}
