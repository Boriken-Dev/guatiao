// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Two copies of the bridge file in one process share one interpreter, so
//! they share what its libraries change: a `sys.path` entry two libraries
//! use stays while either is open.
//!
//! Each copy is the bridge under a name of its own, added to a registry of
//! its own. The bridge is this crate's cdylib, which `cargo test` does not
//! build: `cargo build` first, or this states a skip.

use std::path::{Path, PathBuf};

use guatiao::library::Registry;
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

/// A library whose one call imports `shared_late` afresh from the
/// directory both libraries are in, and answers its value, plus 1000 while
/// that directory is on `sys.path`.
fn library(dir: &Path, module: &str) -> PathBuf {
    std::fs::write(
        dir.join(format!("{module}.py")),
        "import os\nimport sys\n\
         from greeter_kind import Counter\n\
         from guatiao import provide\n\n\
         __version__ = \"0.1.0\"\n\
         __all__ = [\"Probe\"]\n\n\n\
         class Probe(provide.Provider, Counter):\n    \
             def count(self) -> int:\n        \
                 sys.modules.pop(\"shared_late\", None)\n        \
                 import shared_late\n        \
                 here = os.path.normcase(os.path.dirname(os.path.abspath(__file__)))\n        \
                 on_path = any(os.path.normcase(os.path.abspath(p)) == here for p in sys.path)\n        \
                 return shared_late.VALUE + (1000 if on_path else 0)\n",
    )
    .unwrap();
    let manifest = dir.join(format!("{module}.guatiao"));
    std::fs::write(
        &manifest,
        format!(
            "type = \"python\"\nmodule = \"{module}\"\nversion = \"0.1.0\"\nkinds = [\"counter\"]\npaths = [\".\"]\n"
        ),
    )
    .unwrap();
    manifest
}

fn config(manifest: &Path) -> Map {
    let mut config = Map::new();
    config.set("manifests", text_list(&[manifest.to_path_buf()]));
    config.set(
        "paths",
        text_list(&[
            repo().join("bindings/python/guatiao/src"),
            repo().join("examples/greeter_kind/python"),
        ]),
    );
    if cfg!(windows) {
        let home =
            python_home().expect("a Python installation on PATH, as the bridge built against");
        config.set("import_dirs", text_list(&[home]));
    }
    config
}

/// A registry holding the one library `manifest` names, and its key.
fn open(bridge: &Path, name: &str, manifest: &Path) -> (Registry, String) {
    let mut registry = Registry::new(name, "1.0");
    registry
        .add_source_file(bridge, &config(manifest))
        .unwrap_or_else(|e| panic!("the bridge copy {name} was refused: {e}"));
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{name}: {changed:?}");
    assert_eq!(changed.loaded.len(), 1, "{name}: {changed:?}");
    let key = changed.loaded[0].key.to_string();
    (registry, key)
}

fn count(registry: &Registry, id: &str) -> i64 {
    registry
        .offer::<dyn greeter_kind::Counter>(id)
        .expect("served")
        .expect("as the trait")
        .shared()
        .expect("an instance")
        .count()
}

#[test]
fn one_copy_closing_leaves_the_other_its_path() {
    let Some(bridge) = artifacts::library("guatiao_source_py") else {
        println!("skipped: the bridge is not built beside this test; `cargo build` first");
        return;
    };
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("shared_bookkeeping");
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("libs");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("shared_late.py"), "VALUE = 7\n").unwrap();
    let (first, second) = (library(&dir, "shared_a"), library(&dir, "shared_b"));
    let suffix = std::env::consts::DLL_SUFFIX;
    let copies: Vec<PathBuf> = ["a", "b"]
        .iter()
        .map(|name| {
            let at = root.join(format!("copy_{name}{suffix}"));
            std::fs::copy(&bridge, &at).unwrap();
            at
        })
        .collect();

    let (mut a, key) = open(&copies[0], "copy-a", &first);
    let (b, _) = open(&copies[1], "copy-b", &second);
    let before = count(&b, "shared_b_probe");
    assert_eq!(before, 1007, "the shared directory is on sys.path");
    assert_eq!(count(&a, "shared_a_probe"), before);

    // The first copy's library goes: its use of the shared path goes with
    // it, and the second's stays.
    a.retire(&key).expect("retired");
    assert_eq!(a.collect(), [key], "the library was closed");
    assert_eq!(
        count(&b, "shared_b_probe"),
        before,
        "the second copy's library lost its place on sys.path"
    );
    drop(b);
    let _ = std::fs::remove_dir_all(&root);
}
