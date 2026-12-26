// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A kind that grew, served from Python: a module declares its kinds with
//! `@since`, as `python -m guatiao.kinds` writes them
//! (`tests/python/shelf_kind.py`, and `shelf_kind_born.py` as the kind was
//! born); the binding fills every generation's word and leaves null the
//! slots a class does not write; Rust hosts built at either generation read
//! it, and the provider asks the basket each hands over whether it offers
//! `put_many`.
//!
//! The bridge is this crate's cdylib, which `cargo test` does not build:
//! `cargo build` first, or these state a skip.

extern crate alloc;

use alloc::sync::Arc;
use std::path::PathBuf;
use std::sync::Mutex;

use guatiao::library::{ProviderError, Registry};
use guatiao::{List, Map};

#[path = "../../../testing/artifacts.rs"]
mod artifacts;

type Told = Arc<Mutex<Vec<String>>>;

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

/// A registry over the bridge serving the Python modules `modules`, each
/// from `tests/python` by a manifest of its own; `None` when the bridge is
/// not built.
fn registry(name: &str, modules: &[&str]) -> Option<Registry> {
    let bridge = artifacts::library("guatiao_source_py")?;
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("generations-{name}"));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let python = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/python");
    let manifests: Vec<PathBuf> = modules
        .iter()
        .map(|module| {
            let manifest = dir.join(format!("{module}.guatiao"));
            std::fs::write(
                &manifest,
                format!(
                    "type = \"python\"\nmodule = \"{module}\"\nversion = \"1.0.0\"\nkinds = [\"shelf\"]\npaths = [{:?}]\n",
                    python.display().to_string()
                ),
            )
            .expect("written");
            manifest
        })
        .collect();
    let mut config = Map::new();
    config.set("manifests", text_list(&manifests));
    config.set(
        "paths",
        text_list(&[repo().join("bindings/python/guatiao/src")]),
    );
    if cfg!(windows) {
        let home =
            python_home().expect("a Python installation on PATH, as the bridge built against");
        config.set("import_dirs", text_list(&[home]));
    }
    let mut registry = Registry::new("py-generations-host", "1.0");
    registry
        .add_source_file(&bridge, &config)
        .unwrap_or_else(|e| panic!("the bridge was refused: {e}"));
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    Some(registry)
}

const TWICE: [&str; 6] = ["apple", "apple", "pear", "pear", "fig", "fig"];

mod grown {
    use super::*;
    use shelf_kind::{Basket, BasketOffers, Shelf, ShelfSlot};

    pub(super) struct Recording(pub(super) Told);

    impl BasketOffers for Recording {}

    impl Basket for Recording {
        fn put(&mut self, item: &str) -> Result<(), ProviderError> {
            self.0.lock().unwrap().push(item.into());
            Ok(())
        }
        fn put_many(&mut self, item: &str, times: u64) -> Result<(), ProviderError> {
            self.0.lock().unwrap().push(format!("{item}*{times}"));
            Ok(())
        }
    }

    /// What a host after the kind grew reads: the generations the table
    /// declares, `capacity` when offered, and what its basket was told.
    pub(super) fn read(registry: &Registry, key: &str) -> (usize, Option<u64>, Vec<String>) {
        let offer = registry
            .offer::<dyn Shelf>(key)
            .expect("served")
            .expect("as the trait");
        let generations = offer.generations();
        let shelf = offer.shared().expect("an instance");
        assert_eq!(shelf.count(), 3);
        let capacity = shelf
            .has_slot(ShelfSlot::Capacity)
            .then(|| shelf.capacity());
        let told = Told::default();
        assert_eq!(
            shelf
                .pack(Recording(Arc::clone(&told)).into_object())
                .expect("packed"),
            6
        );
        let told = told.lock().unwrap().clone();
        (generations, capacity, told)
    }
}

mod born {
    use super::*;
    use shelf_kind_born::{Basket, Shelf};

    pub(super) struct Recording(pub(super) Told);

    impl Basket for Recording {
        fn put(&mut self, item: &str) -> Result<(), ProviderError> {
            self.0.lock().unwrap().push(item.into());
            Ok(())
        }
    }

    /// What a host before the kind grew reads: the generations the table
    /// declares as far as it knows, and what its basket was told.
    pub(super) fn read(registry: &Registry, key: &str) -> (usize, Vec<String>) {
        let offer = registry
            .offer::<dyn Shelf>(key)
            .expect("served")
            .expect("as the trait");
        let generations = offer.generations();
        let shelf = offer.shared().expect("an instance");
        assert_eq!(shelf.count(), 3);
        let told = Told::default();
        assert_eq!(
            shelf
                .pack(Recording(Arc::clone(&told)).into_object())
                .expect("packed"),
            6
        );
        let told = told.lock().unwrap().clone();
        (generations, told)
    }
}

#[test]
fn a_python_shelf_after_the_kind_grew_is_read_by_hosts_at_both_generations() {
    let Some(registry) = registry("grown", &["py_shelf"]) else {
        println!("skipped: the bridge is not built beside this test; `cargo build` first");
        return;
    };
    let (generations, capacity, told) = grown::read(&registry, "py_shelf_pantry");
    assert_eq!((generations, capacity), (2, Some(12)));
    assert_eq!(
        told,
        ["apple*2", "pear*2", "fig*2"],
        "the basket offers put_many"
    );
    // The host built before the kind grew hands over a basket without
    // `put_many`: the provider asks and puts one at a time.
    assert_eq!(
        born::read(&registry, "py_shelf_pantry"),
        (1, TWICE.map(String::from).to_vec())
    );
    // A class leaving `capacity` unwritten: the word filled, the slot null.
    let (generations, capacity, _) = grown::read(&registry, "py_shelf_plain");
    assert_eq!((generations, capacity), (2, None));
}

#[test]
fn a_python_shelf_written_as_the_kind_was_born_serves_that_generation() {
    let Some(registry) = registry("born", &["py_shelf_born"]) else {
        println!("skipped: the bridge is not built beside this test; `cargo build` first");
        return;
    };
    let (generations, capacity, told) = grown::read(&registry, "py_shelf_born_pantry");
    assert_eq!(
        (generations, capacity),
        (1, None),
        "`capacity` is past the table"
    );
    assert_eq!(told, TWICE);
    assert_eq!(
        born::read(&registry, "py_shelf_born_pantry"),
        (1, TWICE.map(String::from).to_vec())
    );
}
