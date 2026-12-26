// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A kind that grew, across a link: a shelf served at either generation,
//! called by a host built at either, a basket handed over each time. A
//! slot the far side's table lacks is absent here, so the kind's default
//! body runs, and each side counts the generations the other declares.

extern crate alloc;

mod common;

use alloc::sync::Arc;
use std::path::Path;
use std::sync::Mutex;

use common::Memory;
use guatiao::library::{ProviderError, Registry};
use guatiao_source_remote::{Kinds, LinkOptions, RemoteSource, Server, Trust};

/// What a basket was told, in order.
type Told = Arc<Mutex<Vec<String>>>;

/// A shelf after the kind grew: it packs through `put_many`.
mod grown_library {
    use guatiao::library::{Object, ProviderError};
    use shelf_kind::{Basket, Shelf, ShelfOffers};

    #[derive(Default, guatiao::Provider)]
    #[provider(Shelf)]
    pub struct Pantry;

    impl ShelfOffers for Pantry {}

    impl Shelf for Pantry {
        fn count(&self) -> u64 {
            3
        }

        fn pack(&self, mut basket: Object<dyn Basket>) -> Result<u64, ProviderError> {
            for item in ["apple", "pear", "fig"] {
                basket.put_many(item, 2)?;
            }
            Ok(6)
        }

        fn capacity(&self) -> u64 {
            12
        }
    }

    guatiao::local_providers!(id = "grown", version = "1.0.0", providers = [Pantry]);
}

/// A shelf as the kind was born: it puts each item twice.
mod born_library {
    use guatiao::library::{Object, ProviderError};
    use shelf_kind_born::{Basket, Shelf};

    #[derive(Default, guatiao::Provider)]
    #[provider(Shelf)]
    pub struct BornPantry;

    impl Shelf for BornPantry {
        fn count(&self) -> u64 {
            3
        }

        fn pack(&self, mut basket: Object<dyn Basket>) -> Result<u64, ProviderError> {
            for item in ["apple", "pear", "fig"] {
                basket.put(item)?;
                basket.put(item)?;
            }
            Ok(6)
        }
    }

    guatiao::local_providers!(id = "born", version = "1.0.0", providers = [BornPantry]);
}

/// What a host found calling one shelf.
#[derive(Debug, PartialEq, Eq)]
struct Found {
    generations: usize,
    capacity: Option<u64>,
    told: Vec<String>,
}

fn one_at_a_time() -> Vec<String> {
    ["apple", "apple", "pear", "pear", "fig", "fig"]
        .map(String::from)
        .to_vec()
}

fn at_once() -> Vec<String> {
    ["apple*2", "pear*2", "fig*2"].map(String::from).to_vec()
}

/// A host built after the kind grew: its basket offers `put_many`.
mod grown_host {
    use super::*;
    use shelf_kind::{Basket, BasketOffers, Shelf, ShelfSlot};

    struct Recording(Told);

    impl BasketOffers for Recording {}

    impl Basket for Recording {
        fn put(&mut self, item: &str) -> Result<(), ProviderError> {
            self.0.lock().unwrap().push(item.to_string());
            Ok(())
        }

        fn put_many(&mut self, item: &str, times: u64) -> Result<(), ProviderError> {
            self.0.lock().unwrap().push(format!("{item}*{times}"));
            Ok(())
        }
    }

    pub(super) fn every_shelf(registry: &Registry) -> Vec<Found> {
        registry
            .offers::<dyn Shelf>()
            .map(|offer| {
                let generations = offer.generations();
                let shelf = offer.shared().expect("a default instance");
                assert_eq!(shelf.count(), 3);
                let told = Told::default();
                let packed = shelf
                    .pack(Recording(Arc::clone(&told)).into_object())
                    .expect("packed");
                assert_eq!(packed, 6);
                let capacity = shelf
                    .has_slot(ShelfSlot::Capacity)
                    .then(|| shelf.capacity());
                if capacity.is_none() {
                    assert_eq!(shelf.capacity(), 0, "the slot's default body");
                }
                let told = told.lock().unwrap().clone();
                Found {
                    generations,
                    capacity,
                    told,
                }
            })
            .collect()
    }
}

/// A host built as the kind was born: its basket knows `put` alone.
mod born_host {
    use super::*;
    use shelf_kind_born::{Basket, Shelf};

    struct Recording(Told);

    impl Basket for Recording {
        fn put(&mut self, item: &str) -> Result<(), ProviderError> {
            self.0.lock().unwrap().push(item.to_string());
            Ok(())
        }
    }

    pub(super) fn every_shelf(registry: &Registry) -> Vec<Found> {
        registry
            .offers::<dyn Shelf>()
            .map(|offer| {
                let generations = offer.generations();
                let shelf = offer.shared().expect("a default instance");
                assert_eq!(shelf.count(), 3);
                let told = Told::default();
                shelf
                    .pack(Recording(Arc::clone(&told)).into_object())
                    .expect("packed");
                let told = told.lock().unwrap().clone();
                Found {
                    generations,
                    capacity: None,
                    told,
                }
            })
            .collect()
    }
}

/// A server of the libraries named, `grown` and `born`, given `kinds`.
fn server(libraries: &[&str], kinds: Kinds) -> Server {
    let mut registry = Registry::new("server", "1.0");
    for &id in libraries {
        let library = match id {
            "grown" => grown_library::library,
            _ => born_library::library,
        };
        registry
            .register_local(id, library)
            .expect("registers")
            .loaded()
            .expect("loaded");
    }
    Server::new(registry, kinds, LinkOptions::new(Trust::Local))
}

fn host(server: &Server) -> Registry {
    let source = RemoteSource::new(
        Box::new(Memory(server.clone())),
        LinkOptions::new(Trust::Local),
    );
    let mut registry = Registry::new("host", "1.0");
    registry.add_source("remote", source).expect("added");
    let refreshed = registry.refresh();
    assert!(refreshed.refused.is_empty(), "{:?}", refreshed.refused);
    registry
}

fn shelf_kinds(dir: &str) -> Kinds {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/shelf_kind")
        .join(dir)
        .join("include/shelf_kind.kinds.json");
    let mut kinds = Kinds::new();
    kinds.load(&path, None).expect("the shelf's kinds");
    kinds
}

#[test]
fn a_shelf_of_generation_1_across_a_link() {
    let server = server(&["grown"], Kinds::new());
    // Both sides at generation 1: the shelf calls the basket's own
    // `put_many` over the link, and offers `capacity`.
    let registry = host(&server);
    assert_eq!(
        grown_host::every_shelf(&registry),
        [Found {
            generations: 2,
            capacity: Some(12),
            told: at_once(),
        }]
    );
    // A host as the kind was born: its basket crosses as generation 0, so
    // the shelf's proxy of it lacks `put_many` and runs its default body.
    let registry = host(&server);
    assert_eq!(
        born_host::every_shelf(&registry),
        [Found {
            generations: 1,
            capacity: None,
            told: one_at_a_time(),
        }]
    );
}

#[test]
fn a_shelf_of_generation_0_across_a_link() {
    let server = server(&["born"], Kinds::new());
    // The catalog says the table is of generation 0: `capacity` is absent
    // here, and its default body answers.
    for found in [
        grown_host::every_shelf(&host(&server)),
        born_host::every_shelf(&host(&server)),
    ] {
        assert_eq!(
            found,
            [Found {
                generations: 1,
                capacity: None,
                told: one_at_a_time(),
            }]
        );
    }
}

#[test]
fn one_server_serves_each_shelf_at_its_own_generation() {
    // Given the kind as it grew, the server reads either table at its own.
    let grown_given = server(&["grown", "born"], shelf_kinds(""));
    let mut found = grown_host::every_shelf(&host(&grown_given));
    found.sort_by_key(|f| f.generations);
    assert_eq!(
        found,
        [
            Found {
                generations: 1,
                capacity: None,
                told: one_at_a_time(),
            },
            Found {
                generations: 2,
                capacity: Some(12),
                told: at_once(),
            },
        ]
    );

    // Given the kind as it was born, the server serves both as born.
    let born_given = server(&["grown", "born"], shelf_kinds("born"));
    let found = grown_host::every_shelf(&host(&born_given));
    assert_eq!(found.len(), 2);
    for f in found {
        assert_eq!(f.generations, 1);
        assert_eq!(f.capacity, None);
        assert_eq!(f.told, one_at_a_time());
    }
}

#[test]
fn a_description_called_otherwise_leaves_its_provider_out() {
    // The kind given with another generation 1: the grown provider's own
    // description disagrees, so it is left out and the born one served.
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/shelf_kind/include/shelf_kind.kinds.json");
    let mut document: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for kind in document["kinds"].as_array_mut().unwrap() {
        if kind["name"] == "shelf" {
            kind["generations"][0] = 7.into();
        }
    }
    let mut kinds = Kinds::new();
    kinds.add_json(&document.to_string()).expect("read");
    let server = server(&["grown", "born"], kinds);
    let found = born_host::every_shelf(&host(&server));
    assert_eq!(
        found,
        [Found {
            generations: 1,
            capacity: None,
            told: one_at_a_time(),
        }]
    );
}
