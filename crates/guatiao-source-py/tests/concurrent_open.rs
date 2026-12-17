// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Libraries opened and closed at once through sources of one interpreter.
//!
//! Each thread owns a registry holding its own source over the one
//! interpreter, and refreshes it so its library opens while the others do:
//! the opens share `sys.path`, `sys.modules`, `sys.meta_path` and the import
//! caches, and must not break one another. The bridge is this crate's
//! cdylib, which `cargo test` does not build: `cargo build` first, or this
//! states a skip.

use std::path::{Path, PathBuf};
use std::sync::Barrier;

use guatiao::library::Registry;
use guatiao::{List, Map};

#[path = "../../../testing/artifacts.rs"]
mod artifacts;

const THREADS: usize = 4;
const ROUNDS: usize = 10;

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

/// A library of its own: a module in a directory of its own, so the opens
/// share no module and no path, only the interpreter.
fn library(root: &Path, index: usize) -> PathBuf {
    let dir = root.join(format!("lib{index}"));
    std::fs::create_dir_all(&dir).unwrap();
    let module = format!("concurrent_probe_{index}");
    std::fs::write(
        dir.join(format!("{module}.py")),
        "from greeter_kind import Counter\n\
         from guatiao import provide\n\n\
         __version__ = \"0.1.0\"\n\
         __all__ = [\"Probe\"]\n\n\n\
         class Probe(provide.Provider, Counter):\n    \
             def count(self) -> int:\n        return 1\n",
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

#[test]
fn libraries_open_and_close_at_once() {
    let Some(bridge) = artifacts::library("guatiao_source_py") else {
        println!("skipped: the bridge is not built beside this test; `cargo build` first");
        return;
    };
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("concurrent_open");
    let _ = std::fs::remove_dir_all(&root);
    let manifests: Vec<PathBuf> = (0..THREADS).map(|i| library(&root, i)).collect();
    // The interpreter starts here, once, before the opens race.
    let mut first = Registry::new("first", "1.0");
    first
        .add_source_file(&bridge, &config(&manifests[0]))
        .unwrap_or_else(|e| panic!("the bridge was refused: {e}"));
    for round in 0..ROUNDS {
        let barrier = Barrier::new(THREADS);
        let failures: Vec<String> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..THREADS)
                .map(|index| {
                    let (bridge, manifest, barrier) = (&bridge, &manifests[index], &barrier);
                    scope.spawn(move || {
                        let mut registry = Registry::new(&format!("host-{index}"), "1.0");
                        registry
                            .add_source_file(bridge, &config(manifest))
                            .unwrap_or_else(|e| panic!("the bridge was refused: {e}"));
                        barrier.wait();
                        let changed = registry.refresh();
                        let failed = (!changed.refused.is_empty() || changed.loaded.len() != 1)
                            .then(|| format!("thread {index}: {changed:?}"));
                        barrier.wait();
                        // The registry drops here, and the libraries close at once.
                        failed
                    })
                })
                .collect();
            handles
                .into_iter()
                .filter_map(|h| h.join().expect("a thread that did not panic"))
                .collect()
        });
        assert!(failures.is_empty(), "round {round}: {failures:#?}");
    }
    drop(first);
}
