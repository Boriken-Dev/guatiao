// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A kind that grew, served from Rhai: the source builds the table from
//! the description it is given, filling every generation's word and
//! leaving null the slots the script does not write; Rust hosts built at
//! either generation read it, and the script reads the basket each hands
//! over under the same rules, a slot the basket lacks refused as
//! unsupported.

extern crate alloc;

use alloc::sync::Arc;
use std::path::Path;
use std::sync::Mutex;

use guatiao::library::{Candidate, Host, LocalLibrary, ProviderError, Registry, Source};
use guatiao::{List, Map};
use guatiao_bridge::BridgeSource;
use guatiao_libffi::Libffi;
use guatiao_source_rhai::RhaiEngine;

type Told = Arc<Mutex<Vec<String>>>;

struct Held(Arc<BridgeSource<RhaiEngine>>);

impl Source for Held {
    fn list(&self, host: Host) -> Result<Vec<Candidate>, ProviderError> {
        self.0.list(host)
    }
    fn open(&self, host: Host, id: &str) -> Result<LocalLibrary<'static>, ProviderError> {
        self.0.open(host, id)
    }
    fn close(&self, id: &str, stamp: &str) {
        self.0.close(id, stamp);
    }
}

/// A shelf packing through `put_many` where the basket offers it, else
/// one item at a time, first putting `seen <generations> <has put_many>`
/// (with `many` off, written for the kind as it was born: `put` alone);
/// `capacity` written only when `capacity` is.
fn script(capacity: bool, many: bool) -> String {
    let capacity = if capacity { "capacity: || 12," } else { "" };
    let (seen, put) = if many {
        (
            r#"basket.put(`seen ${basket.generations} ${basket.has("put_many")}`);"#,
            r#"if basket.has("put_many") {
                basket.put_many(item, 2);
            } else {
                try {
                    basket.put_many(item, 2);
                    throw "a slot the basket lacks is refused";
                } catch (e) {
                    if e.status != "unsupported" { throw e; }
                }
                basket.put(item);
                basket.put(item);
            }"#,
        )
    } else {
        ("", "basket.put(item); basket.put(item);")
    };
    format!(
        r#"
const VERSION = "1.0.0";
let pantry = #{{
    kinds: ["shelf"],
    count: || 3,
    pack: |basket| {{
        {seen}
        for item in ["apple", "pear", "fig"] {{
            {put}
        }}
        6
    }},
    {capacity}
}};
#{{ providers: #{{ pantry: pantry }} }}
"#
    )
}

/// A registry over one Rhai shelf in `dir`, the source given `kinds`
/// (the shelf's and the basket's descriptions).
fn registry(dir: &Path, kinds: [String; 2], capacity: bool, many: bool) -> Registry {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).expect("a scratch directory");
    let document = dir.join("shelf.kinds.json");
    std::fs::write(
        &document,
        format!("{{\"kinds\":[{},{}]}}", kinds[0], kinds[1]),
    )
    .expect("written");
    std::fs::write(dir.join("rhai_shelf.rhai"), script(capacity, many)).expect("written");
    std::fs::write(
        dir.join("rhai_shelf.guatiao"),
        "type = \"rhai\"\nmodule = \"rhai_shelf\"\nkinds = [\"shelf\"]\n",
    )
    .expect("written");
    let texts = |items: &[&Path]| {
        let mut list = List::new();
        for item in items {
            list.push(item.display().to_string().as_str());
        }
        list
    };
    let mut config = Map::new();
    config.set("dirs", texts(&[dir]));
    config.set("kinds", texts(&[&document]));
    let mut registry = Registry::new("rhai-generations-host", "1.0");
    let source = Arc::new(
        BridgeSource::<RhaiEngine>::pinned(
            registry.host(),
            guatiao_bridge::BridgeSettings::from_map(&config)
                .expect("settings the source declares"),
            "rhai-generations",
        )
        .expect("Rhai starts")
        .with_mechanism(Arc::new(Libffi)),
    );
    registry.add_source("rhai", Held(source)).expect("added");
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    registry
}

fn scratch(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "guatiao-rhai-generations-{name}-{}",
        std::process::id()
    ))
}

fn grown_kinds() -> [String; 2] {
    [
        shelf_kind::ShelfVtable::description(),
        shelf_kind::BasketVtable::description(),
    ]
}

fn born_kinds() -> [String; 2] {
    [
        shelf_kind_born::ShelfVtable::description(),
        shelf_kind_born::BasketVtable::description(),
    ]
}

const KEY: &str = "rhai_shelf_pantry";
const TWICE: [&str; 6] = ["apple", "apple", "pear", "pear", "fig", "fig"];

mod grown {
    use super::*;
    use shelf_kind::{Basket, Shelf, ShelfSlot};

    pub(super) struct Recording(pub(super) Told);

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
    pub(super) fn read(registry: &Registry) -> (usize, Option<u64>, Vec<String>) {
        let offer = registry
            .offer::<dyn Shelf>(KEY)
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
    pub(super) fn read(registry: &Registry) -> (usize, Vec<String>) {
        let offer = registry
            .offer::<dyn Shelf>(KEY)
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
fn a_script_serving_a_kind_that_grew_is_read_by_hosts_at_both_generations() {
    let dir = scratch("both");
    let registry = registry(&dir, grown_kinds(), true, true);
    let (generations, capacity, told) = grown::read(&registry);
    assert_eq!((generations, capacity), (2, Some(12)));
    assert_eq!(
        told,
        ["seen 2 true", "apple*2", "pear*2", "fig*2"],
        "the basket offers put_many"
    );
    // The host built before the kind grew hands over a basket without
    // `put_many`: the script is told so and puts one at a time.
    let mut twice = vec![String::from("seen 1 false")];
    twice.extend(TWICE.map(String::from));
    assert_eq!(born::read(&registry), (1, twice));
    drop(registry);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_slot_the_script_does_not_write_is_null_and_its_generation_offered() {
    let dir = scratch("unwritten");
    let registry = registry(&dir, grown_kinds(), false, true);
    let (generations, capacity, _) = grown::read(&registry);
    assert_eq!(
        (generations, capacity),
        (2, None),
        "the word is filled, the slot null"
    );
    drop(registry);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_source_given_the_kind_as_it_was_born_serves_that_generation() {
    let dir = scratch("born");
    let registry = registry(&dir, born_kinds(), true, false);
    let (generations, capacity, told) = grown::read(&registry);
    assert_eq!(
        (generations, capacity),
        (1, None),
        "`capacity` is past the table"
    );
    assert_eq!(told, TWICE);
    drop(registry);
    let _ = std::fs::remove_dir_all(&dir);
}
